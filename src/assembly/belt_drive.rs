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
use super::relation::{Constraint, ConstraintKind};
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
    /// The tensioner arms: (member index, arm's occurrence, its joint or
    /// axis Mate at the pivot).
    pub arms: Vec<(usize, u32, u32)>,
    /// Existing parts standing for members: (member index, their top
    /// occurrence, the Mate their turn is read by).
    pub existing: Vec<(usize, u32, u32)>,
}

/// What stands for one member of a drive at OK (`belt_layout::Source`).
#[derive(Clone, Debug)]
pub enum MemberPart {
    /// A new part, placed and seated.
    Part(Box<PartDocument>),
    /// A part already in the assembly: the pick (its cylindrical face or
    /// circular edge) gives its axis; nothing is made for it, its turn is
    /// linked like a placed pulley's.
    Existing(GeomRef),
    /// Calculation only: nothing in the assembly.
    Virtual,
}

impl From<Option<PartDocument>> for MemberPart {
    fn from(p: Option<PartDocument>) -> Self {
        match p {
            Some(p) => MemberPart::Part(Box::new(p)),
            None => MemberPart::Virtual,
        }
    }
}

/// The ratios of the Rotation links of a drive whose members `linked` have
/// a turn in the assembly: the first such member drives, every other turns
/// `ratio(i) / ratio(driver)` times it (`None`: fewer than two).
pub fn link_ratios(drive: &Drive, linked: &[bool]) -> Option<(usize, Vec<(usize, f64)>)> {
    let first = linked.iter().position(|x| *x)?;
    let base = drive.ratio(first);
    if base.abs() < 1e-12 {
        return None;
    }
    let rest: Vec<(usize, f64)> = linked
        .iter()
        .enumerate()
        .skip(first + 1)
        .filter(|(_, x)| **x)
        .map(|(i, _)| (i, drive.ratio(i) / base))
        .collect();
    (!rest.is_empty()).then_some((first, rest))
}

/// A tensioner arm for a Rotation Driven member (spec 6.2-design-calculators
/// §3.8): its part (`belt_model::arm_part`), the ids of its `Pivot` and
/// `End` coordinate systems, how far they stand above its body (`drop`),
/// the pivot in the drive's plane and, when picked, the shaft and plane it
/// turns on (else a coordinate system of the assembly at the pivot and a
/// Rotational joint).
#[derive(Clone, Debug)]
pub struct Arm {
    /// The arm's part.
    pub part: PartDocument,
    /// Its `Pivot` coordinate system's id.
    pub pivot_ucs: String,
    /// Its `End` coordinate system's id.
    pub end_ucs: String,
    /// The coordinate systems' height above the part's origin, mm.
    pub drop: f64,
    /// The pivot in the drive's plane, mm.
    pub pivot: [f64; 2],
    /// A picked pivot: the shaft's axis and the plane.
    pub seat: Seat,
}

/// The numbers a belt stores (`Element::extra`) to follow its pulleys after
/// OK (`drifts`, `follow`): the member count, its length, each member's
/// centre / pitch radius / side / teeth in the members' order, the band's
/// section (inner, outer, width) and the belt's pitch (synchronous belts
/// and chains; 0 for V-belts).
pub fn belt_extra(drive: &Drive, length: f64) -> std::collections::BTreeMap<String, f64> {
    use crate::design::belt_model::DriveKind;
    let mut extra = std::collections::BTreeMap::new();
    let n = drive.members.len();
    extra.insert("n".to_owned(), n as f64);
    extra.insert("length".to_owned(), length);
    let teeth = drive.teeth();
    for (i, p) in drive.pulleys().iter().enumerate() {
        extra.insert(format!("x{i}"), p.center[0]);
        extra.insert(format!("y{i}"), p.center[1]);
        extra.insert(format!("r{i}"), p.radius);
        extra.insert(format!("b{i}"), f64::from(u8::from(p.back)));
        extra.insert(format!("t{i}"), f64::from(teeth[i]));
    }
    let (inner, outer, width) = drive.band_size();
    extra.insert("inner".to_owned(), inner);
    extra.insert("outer".to_owned(), outer);
    extra.insert("width".to_owned(), width);
    let pitch = match drive.kind {
        DriveKind::VBelt { .. } => 0.0,
        DriveKind::Sync { profile, .. } => profile.pitch,
        DriveKind::Chain { size, .. } => size.pitch,
    };
    extra.insert("pitch".to_owned(), pitch);
    extra.insert(
        "chain".to_owned(),
        f64::from(u8::from(matches!(drive.kind, DriveKind::Chain { .. }))),
    );
    extra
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
    let arms = vec![None; drive.members.len()];
    place_with(
        project, asm_id, frame, drive, parts, belt, names, seats, arms,
    )
}

/// [`place_on`] with tensioner arms: member `i` with `arms[i]` rides on its
/// arm's `End` (axis Mate + plane), and the arm turns about its pivot — on
/// the picked shaft (axis Mate + plane), else on a Rotational joint to a
/// coordinate system of the assembly at the pivot — so dragging the arm
/// swings the pulley along its circle (spec 6.2-design-calculators §3.8).
#[allow(clippy::too_many_arguments)]
pub fn place_with(
    project: &mut Project,
    asm_id: DocumentId,
    frame: &Transform3,
    drive: &Drive,
    parts: Vec<Option<PartDocument>>,
    belt: Option<PartDocument>,
    names: (&str, &str),
    seats: &[Seat],
    arms: Vec<Option<Arm>>,
) -> Result<Placed, String> {
    let members = parts.into_iter().map(MemberPart::from).collect();
    place_members(
        project, asm_id, frame, drive, members, belt, names, seats, arms,
    )
}

/// [`place_with`] with each member's source: a new part, an existing part
/// of the assembly (linked where it stands, nothing made) or nothing
/// (Virtual). The links run from the first member that turns in the
/// assembly ([`link_ratios`]).
#[allow(clippy::too_many_arguments)]
pub fn place_members(
    project: &mut Project,
    asm_id: DocumentId,
    frame: &Transform3,
    drive: &Drive,
    parts: Vec<MemberPart>,
    belt: Option<PartDocument>,
    names: (&str, &str),
    seats: &[Seat],
    mut arms: Vec<Option<Arm>>,
) -> Result<Placed, String> {
    if parts.len() != drive.members.len() {
        return Err("one part per pulley".into());
    }
    arms.resize(parts.len(), None);
    let mut out = Placed {
        pulleys: Vec::new(),
        mates: Vec::new(),
        belt: None,
        links: Vec::new(),
        arms: Vec::new(),
        existing: Vec::new(),
    };
    let mut mate_of = vec![None; parts.len()];
    for (i, part) in parts.into_iter().enumerate() {
        let c = drive.members[i].center;
        let at = frame * Transform3::new(Vector3::new(c[0], c[1], 0.0), Vector3::zeros());
        let part = match part {
            MemberPart::Virtual => continue,
            MemberPart::Existing(pick) => {
                // The part stands where it is: its own axis Mate (or one
                // made to a coordinate system on its axis) carries its turn.
                let (m, _) = elements::existing_axis(project, asm_id, &pick, &at)?;
                out.existing.push((i, pick.occurrence(), m));
                mate_of[i] = Some(m);
                continue;
            }
            MemberPart::Part(p) => *p,
        };
        let arm_seat = match arms[i].take() {
            Some(arm) => Some(place_arm(
                project,
                asm_id,
                frame,
                (&drive.pulleys(), i),
                arm,
                &mut out,
            )?),
            None => None,
        };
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
        let (pa, ps) = arm_seat.unwrap_or_else(|| seats.get(i).cloned().unwrap_or((None, None)));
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
    let turns: Vec<bool> = mate_of.iter().map(Option::is_some).collect();
    if let Some((d, rest)) = link_ratios(drive, &turns)
        && let Some(m0) = mate_of[d]
    {
        for (i, ratio) in rest {
            let Some(m) = mate_of[i] else { continue };
            let q = project.clone();
            let id = rotation_link(&q, asm_mut(project, asm_id)?, m0, m, ratio)?;
            out.links.push(id);
        }
    }
    Ok(out)
}

/// Places `arm` for pulley `member` of `pulleys` (drive coordinates): the
/// arm's part with its X axis from the pivot to the member, turning about the
/// pivot; returns the member's seat on the arm's `End`. A Rotational joint
/// gets turn limits that keep the idler on the belt ([`set_arm_limits`]).
fn place_arm(
    project: &mut Project,
    asm_id: DocumentId,
    frame: &Transform3,
    (pulleys, member): (&[crate::design::belt::Pulley], usize),
    arm: Arm,
    out: &mut Placed,
) -> Result<Seat, String> {
    let c = pulleys.get(member).ok_or("no such pulley")?.center;
    let p = arm.pivot;
    let turn = (c[1] - p[1]).atan2(c[0] - p[0]);
    let hinge = frame * Transform3::new(Vector3::new(p[0], p[1], 0.0), Vector3::z() * turn);
    let at = hinge * Transform3::new(Vector3::new(0.0, 0.0, -arm.drop), Vector3::zeros());
    let name = project.free_name("Tensioner Arm");
    let doc = project.add_document(name.clone(), DocumentData::Part(arm.part));
    let occ = asm_mut(project, asm_id)?.place(DocRef::local(doc), &name, at, false);
    let ucs = |id: &str, s: &str| GeomRef::Work {
        occurrence: occ,
        sub: Vec::new(),
        id: format!("{id}:{s}"),
    };
    let joint = match arm.seat {
        (Some(axis), Some(plane)) => {
            // On the picked shaft: its axis Mate leaves the turn free.
            let q = project.clone();
            seat(&q, asm_mut(project, asm_id)?, occ, axis, plane)?.axis
        }
        _ => {
            let (_, xy) = ucs_seat(project, asm_id, &hinge)?;
            let mut j = Constraint::new(ConstraintKind::Rotational, xy, ucs(&arm.pivot_ucs, "XY"));
            // The arm's origin keeps the seat's z (both stand up the same way).
            j.aligned = true;
            let joint = asm_mut(project, asm_id)?.add_constraint(j);
            set_arm_limits(project, asm_id, joint, pulleys, member, p)?;
            joint
        }
    };
    out.arms.push((member, occ, joint));
    Ok((Some(ucs(&arm.end_ucs, "Z")), Some(ucs(&arm.end_ucs, "XY"))))
}

/// Turn limits on a tensioner arm's Rotational joint `joint`: from where the
/// arm stands, as far either way as pulley `member` of `pulleys` (drive
/// coordinates, the arm turning about `pivot`) still carries the belt
/// (`belt::arm_range`), so a drag cannot swing the idler off the belt. A
/// joint of another kind (the arm on a picked shaft's axis Mate) is left
/// alone.
pub fn set_arm_limits(
    project: &mut Project,
    asm_id: DocumentId,
    joint: u32,
    pulleys: &[crate::design::belt::Pulley],
    member: usize,
    pivot: [f64; 2],
) -> Result<(), String> {
    use crate::design::belt;
    let (lo, hi) = belt::arm_range(pulleys, member, pivot, belt::ARM_MIN_WRAP)?;
    let now = {
        let Some(DocumentData::Assembly(a)) = project.document(asm_id).map(|x| &x.data) else {
            return Err("no assembly is open".into());
        };
        let Some(c) = a
            .constraint(joint)
            .filter(|c| c.kind == ConstraintKind::Rotational)
        else {
            return Ok(());
        };
        elements::value(project, a, c).ok_or("the arm's turn cannot be read")?
    };
    if let Some(c) = asm_mut(project, asm_id)?.constraint_mut(joint) {
        c.min = Some(now + lo);
        c.max = Some(now + hi);
    }
    Ok(())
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
    /// The tensioner arms: (member index, occurrence, document).
    pub arms: Vec<(usize, u32, DocumentId)>,
    /// Existing parts the drive links (Source Existing): (occurrence, the
    /// Mate their turn is read by). They stay when the drive is replaced.
    pub existing: Vec<(u32, u32)>,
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
/// Features tools part, a carrier or a tensioner arm).
fn on_seat_part(project: &Project, asm: &AssemblyDocument, g: &GeomRef) -> bool {
    let o = g.occurrence();
    asm.features.as_ref().map(|f| f.occurrence) == Some(o)
        || elements::is_carrier(project, asm, o)
        || arm_of(project, asm, o).is_some()
}

/// The member index a tensioner arm's occurrence `occ` carries (`None`: no
/// arm).
pub fn arm_of(project: &Project, asm: &AssemblyDocument, occ: u32) -> Option<usize> {
    let (_, e) = element_of(project, asm, occ)?;
    e.extra.get(ARM).map(|m| *m as usize)
}

/// The key of `Element::extra` marking a tensioner arm (its member index).
pub const ARM: &str = "arm";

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
    let mut arms = Vec::new();
    let mut existing = Vec::new();
    let mut seats = vec![(None, None); members.max(1)];
    // The linked Mates read so far (a pulley's seat or an existing part's).
    let mut seen = Vec::new();
    for o in &asm.occurrences {
        let Some(om) = elements::axis_mate(asm, o.id) else {
            continue;
        };
        if !mates.contains(&om) {
            continue;
        }
        let Some((doc, e)) = element_of(project, asm, o.id) else {
            // A part of the assembly standing for a member (Existing).
            existing.push((o.id, om));
            seen.push(om);
            continue;
        };
        seen.push(om);
        if e.command != command {
            continue;
        }
        pulleys.push((e.index, o.id, doc));
        let axis = asm.constraint(om).map(|c| c.b.clone());
        if let Some(a) = &axis
            && arm_of(project, asm, a.occurrence()).is_some()
            && let Some(ao) = asm.find(a.occurrence())
        {
            arms.push((e.index, ao.id, ao.component.base().document));
        }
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
    // An existing part held by a Mate of its round face (not of its own Z
    // axis, `elements::existing_axis`): the linked Mate left over, the part
    // its first selection.
    for &m in &mates {
        if seen.contains(&m) {
            continue;
        }
        if let Some(c) = asm.constraint(m)
            && c.kind == ConstraintKind::Mate
            && c.a.occurrence() != super::relation::ASSEMBLY
            && element_of(project, asm, c.a.occurrence()).is_none()
        {
            existing.push((c.a.occurrence(), m));
        }
    }
    pulleys.sort_by_key(|p| p.0);
    let lead = pulleys
        .first()
        .map(|p| p.1)
        .or_else(|| existing.first().map(|e| e.0))?;
    let first = asm.find(lead)?.transform;
    let at0 = first * crate::kernel::Point3::origin();
    let belt = asm
        .occurrences
        .iter()
        .filter(|o| {
            element_of(project, asm, o.id)
                .is_some_and(|(_, e)| e.command == command && e.index == members)
        })
        .chain(asm.occurrences.iter().filter(|o| {
            // A belt saved before the band stored its element, by name (an
            // empty name asks for none: the Assembly Features part is
            // grounded and has no element either).
            !belt_name.is_empty()
                && o.grounded
                && o.name.starts_with(belt_name)
                && element_of(project, asm, o.id).is_none()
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
    arms.sort_by_key(|a| a.0);
    Some(OldDrive {
        pulleys,
        belt,
        frame,
        seats,
        arms,
        existing,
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
    let arms = vec![None; drive.members.len()];
    replace_with(project, asm_id, old, drive, parts, belt, names, seats, arms)
}

/// [`replace`] with tensioner arms (as [`place_with`]); the old drive's arms
/// and their pivots' coordinate systems go.
#[allow(clippy::too_many_arguments)]
pub fn replace_with(
    project: &mut Project,
    asm_id: DocumentId,
    old: &OldDrive,
    drive: &Drive,
    parts: Vec<Option<PartDocument>>,
    belt: Option<PartDocument>,
    names: (&str, &str),
    seats: &[Seat],
    arms: Vec<Option<Arm>>,
) -> Result<Placed, String> {
    let members = parts.into_iter().map(MemberPart::from).collect();
    replace_members(
        project, asm_id, old, drive, members, belt, names, seats, arms,
    )
}

/// [`replace_with`] with each member's source ([`place_members`]). Existing
/// parts the old drive used stay; only the links to them go and are made
/// again.
#[allow(clippy::too_many_arguments)]
pub fn replace_members(
    project: &mut Project,
    asm_id: DocumentId,
    old: &OldDrive,
    drive: &Drive,
    parts: Vec<MemberPart>,
    belt: Option<PartDocument>,
    names: (&str, &str),
    seats: &[Seat],
    arms: Vec<Option<Arm>>,
) -> Result<Placed, String> {
    let gone: Vec<(u32, DocumentId)> = old
        .pulleys
        .iter()
        .map(|p| (p.1, p.2))
        .chain(old.belt)
        .chain(old.arms.iter().map(|a| (a.1, a.2)))
        .collect();
    let seats_before = match project.document(asm_id).map(|d| &d.data) {
        Some(DocumentData::Assembly(a)) => {
            let occs: Vec<u32> = gone.iter().map(|g| g.0).collect();
            let mut v = super::elements::seats_of(project, a, &occs);
            for u in arm_seats(a, &old.arms) {
                if !v.contains(&u) {
                    v.push(u);
                }
            }
            v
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
    // Links left between existing parts (their Mates stay) go: the new
    // drive links them again.
    {
        let asm = asm_mut(project, asm_id)?;
        let mates: Vec<u32> = old.existing.iter().map(|e| e.1).collect();
        asm.motion
            .links
            .retain(|l| !(mates.contains(&l.driver) && mates.contains(&l.driven)));
    }
    let placed = place_members(
        project, asm_id, &old.frame, drive, parts, belt, names, seats, arms,
    )?;
    // The old pulleys' coordinate systems go with them.
    super::elements::drop_unused_seats(project, asm_id, &seats_before)?;
    Ok(placed)
}

/// The coordinate systems of the Assembly Features part the tensioner arms
/// `arms` turn on (their pivots' joints).
fn arm_seats(a: &AssemblyDocument, arms: &[(usize, u32, DocumentId)]) -> Vec<String> {
    let tools = a.features.as_ref().map(|f| f.occurrence);
    let mut v: Vec<String> = Vec::new();
    for c in &a.constraints {
        if !arms.iter().any(|x| c.uses(x.1)) {
            continue;
        }
        for g in [&c.a, &c.b] {
            if let GeomRef::Work { occurrence, id, .. } = g
                && Some(*occurrence) == tools
                && let Some(u) = id.split(':').next()
                && !v.iter().any(|x| x == u)
            {
                v.push(u.to_owned());
            }
        }
    }
    v
}

/// Every belt or chain drive of `asm` with the coordinate systems of the
/// Assembly Features part its pulleys and arms stand on (the browser lists
/// them under the drive's belt, not among the assembly's own work
/// features): (belt occurrence, UCS ids).
pub fn drive_seats(project: &Project, asm: &AssemblyDocument) -> Vec<(u32, Vec<String>)> {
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
        if e.index != n {
            continue;
        }
        let c0 = [
            e.extra.get("x0").copied().unwrap_or(0.0),
            e.extra.get("y0").copied().unwrap_or(0.0),
        ];
        let Some(old) = old_drive(project, asm, o.id, &e.command, n, "", c0) else {
            continue;
        };
        let occs: Vec<u32> = old.pulleys.iter().map(|p| p.1).collect();
        let mut ids = elements::seats_of(project, asm, &occs);
        for u in arm_seats(asm, &old.arms) {
            if !ids.contains(&u) {
                ids.push(u);
            }
        }
        if !ids.is_empty() {
            out.push((o.id, ids));
        }
    }
    out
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
    /// The belt made again round its pulleys where they stand (after the
    /// moving member met the length): `None` when it moves as a whole
    /// (`place`) or stays (`change` says why).
    pub rebuild: Option<Rebuild>,
}

/// How [`follow`] makes a belt again after its pulleys moved apart.
#[derive(Clone, Debug, PartialEq)]
pub struct Rebuild {
    /// The belt's document.
    pub doc: DocumentId,
    /// Every member's centre in the belt's plane once the move is done.
    pub centres: Vec<[f64; 2]>,
    /// The member moved to keep the length (a sliding pulley or a
    /// tensioner).
    pub moved: Option<Moved>,
    /// The belt's new length (pitch line), mm.
    pub length: f64,
    /// The length was kept by the moving member.
    pub kept: bool,
    /// What the user should know (a length no belt has).
    pub note: Option<String>,
}

/// The member [`follow`] moves to keep a belt's length.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    /// Its index in the drive.
    pub member: usize,
    /// Its occurrence.
    pub occ: u32,
    /// Where it stands now and where it goes (the belt's plane).
    pub from: [f64; 2],
    /// Where it goes.
    pub to: [f64; 2],
    /// Its tensioner arm's occurrence and the arm's pivot (the belt's
    /// plane): the arm turns; without one the member's coordinate system
    /// moves.
    pub arm: Option<(u32, [f64; 2])>,
}

/// A note when `length` is no length the belt is sold in: the R40 series
/// for V-belts, whole teeth for synchronous belts, whole links for chains
/// (from what the belt stores, `belt_extra`). `path` runs at that length.
fn standard_note(
    extra: &std::collections::BTreeMap<String, f64>,
    path: &crate::design::belt::Path,
) -> Option<String> {
    use crate::design::belt;
    let l = path.length();
    let pitch = extra.get("pitch").copied().unwrap_or(0.0);
    if pitch <= 0.0 {
        let n = belt::nearest(&belt::r40(400.0, 12500.0), l)?;
        return ((n - l).abs() > 0.5)
            .then(|| format!("the belt is now {l:.1} mm, no standard length (nearest {n} mm)"));
    }
    if extra.get("chain").is_some_and(|c| *c > 0.5) {
        let spans: f64 = path.spans.iter().map(|s| s.length()).sum();
        let arcs: f64 = (0..path.pulleys.len())
            .map(|i| {
                extra.get(&format!("t{i}")).copied().unwrap_or(0.0) * path.wrap(i)
                    / (2.0 * std::f64::consts::PI)
            })
            .sum();
        let links = spans / pitch + arcs;
        return ((links - links.round()).abs() > 0.02)
            .then(|| format!("the chain now needs {links:.2} links, no whole number"));
    }
    let z = l / pitch;
    ((z - z.round()).abs() > 0.02)
        .then(|| format!("the belt now needs {z:.2} teeth, no whole number"))
}

/// Every belt or chain of `asm` whose pulleys moved since it was made (spec
/// 6.2-design-calculators §4a): read from what the belt stores (its pulleys'
/// centres, radii and sides in its own plane, its length) against where its
/// pulleys stand now.
pub fn drifts(project: &Project, asm: &AssemblyDocument) -> Vec<Drift> {
    use crate::design::belt::Pulley;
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
        if old.belt.map(|b| b.0) != Some(o.id) {
            continue;
        }
        let inv = o.transform.inverse();
        let Some(now) = member_centres(project, asm, &old, &stored, &e.values, &inv) else {
            continue;
        };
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
                rebuild: None,
            });
            continue;
        }
        let length = match crate::design::belt::path(&stored) {
            Ok(p) => e.extra.get("length").copied().unwrap_or_else(|| p.length()),
            Err(_) => continue,
        };
        let centres: Vec<[f64; 2]> = now.iter().map(|c| [c.x, c.y]).collect();
        let doc = o.component.base().document;
        let (change, rebuild) =
            rebuild_plan(asm, &old, e, &stored, &centres, length, tol, doc, &inv);
        out.push(Drift {
            belt: o.id,
            name,
            command: e.command.clone(),
            place: None,
            change,
            rebuild,
        });
    }
    out
}

/// Where each of the `stored.len()` members of drive `old` stands now, in
/// the belt's plane (`inv`: assembly → belt): a placed pulley at its
/// occurrence's origin, an existing part where its linked axis (the round
/// face or edge it was picked by) crosses the plane, a Virtual member where
/// the belt stored it (nothing in the assembly moves it). Existing parts are
/// matched to the members the panel's rows say are Existing (all the
/// unplaced ones for a drive saved without rows), nearest stored centre
/// first. `None` when a member cannot be read.
fn member_centres(
    project: &Project,
    asm: &AssemblyDocument,
    old: &OldDrive,
    stored: &[crate::design::belt::Pulley],
    values: &[crate::design::ElementValue],
    inv: &Transform3,
) -> Option<Vec<crate::kernel::Point3>> {
    use crate::design::belt_layout::{self as layout, Source};
    use crate::kernel::Point3;
    let n = stored.len();
    let mut now: Vec<Option<Point3>> = vec![None; n];
    for (i, occ, _) in &old.pulleys {
        let t = asm.find(*occ)?.transform;
        *now.get_mut(*i)? = Some(inv * (t * Point3::origin()));
    }
    let placed_z = {
        let zs: Vec<f64> = now.iter().flatten().map(|p| p.z).collect();
        if zs.is_empty() {
            0.0
        } else {
            zs.iter().sum::<f64>() / zs.len() as f64
        }
    };
    // The existing parts' axes where they cross the belt's plane.
    let mut axes: Vec<Point3> = old
        .existing
        .iter()
        .filter_map(|(_, m)| {
            let c = asm.constraint(*m)?;
            let (p, d) = elements::world(project, asm, &c.a).ok()?.line()?;
            let (p, d) = (inv * p, inv * d);
            (d.z.abs() > 1e-6).then(|| {
                let q = p - d * (p.z / d.z);
                Point3::new(q.x, q.y, placed_z)
            })
        })
        .collect();
    let rows = layout::rows_from_values(values).filter(|r| r.len() == n);
    for i in 0..n {
        if now[i].is_some() {
            continue;
        }
        let source = rows.as_ref().map(|r| r[i].source);
        if source != Some(Source::Virtual) && !axes.is_empty() {
            let c = stored[i].center;
            let k = (0..axes.len()).min_by(|&a, &b| {
                let d = |p: &Point3| (p.x - c[0]).hypot(p.y - c[1]);
                d(&axes[a]).total_cmp(&d(&axes[b]))
            })?;
            now[i] = Some(axes.swap_remove(k));
        } else if source == Some(Source::Virtual) {
            now[i] = Some(Point3::new(
                stored[i].center[0],
                stored[i].center[1],
                placed_z,
            ));
        }
    }
    now.into_iter().collect()
}

/// What a belt whose pulleys moved apart does (`drifts`): with a sliding or
/// turning member (the list's last), that member moves to keep the length
/// — unless it is the only one that moved and the length is not locked:
/// then the belt takes the new length (the user moved the tensioner); with
/// none, an unlocked belt takes the length the pulleys give and a locked
/// one stays (the change says the length it would need).
#[allow(clippy::too_many_arguments)]
fn rebuild_plan(
    asm: &AssemblyDocument,
    old: &OldDrive,
    e: &crate::design::Element,
    stored: &[crate::design::belt::Pulley],
    centres: &[[f64; 2]],
    length: f64,
    tol: f64,
    doc: DocumentId,
    inv: &Transform3,
) -> (Result<f64, String>, Option<Rebuild>) {
    use crate::design::belt::{self, Pulley};
    use crate::design::belt_layout::{self as layout, Place};
    let n = stored.len();
    let lock = layout::locked(&e.values);
    let rows = layout::rows_from_values(&e.values).filter(|r| r.len() == n);
    let mover = rows.as_ref().and_then(|r| layout::mover(r));
    let now: Vec<Pulley> = stored
        .iter()
        .zip(centres)
        .map(|(p, c)| Pulley { center: *c, ..*p })
        .collect();
    let moved = |i: usize| {
        (centres[i][0] - stored[i].center[0]).abs() >= tol
            || (centres[i][1] - stored[i].center[1]).abs() >= tol
    };
    let only_mover = mover.is_some_and(|m| moved(m) && (0..n).all(|i| i == m || !moved(i)));
    let made = |centres: Vec<[f64; 2]>, moved: Option<Moved>, kept: bool| {
        let ps: Vec<Pulley> = now
            .iter()
            .zip(&centres)
            .map(|(p, c)| Pulley { center: *c, ..*p })
            .collect();
        let path = belt::path(&ps)?;
        Ok::<_, String>(Rebuild {
            doc,
            length: path.length(),
            note: if kept {
                None
            } else {
                standard_note(&e.extra, &path)
            },
            centres,
            moved,
            kept,
        })
    };
    if let (Some(m), Some(rows)) = (mover, rows.as_ref())
        && (lock || !only_mover)
    {
        let r = rows[m];
        let occ = old.pulleys.iter().find(|p| p.0 == m).map(|p| p.1);
        let arm = old.arms.iter().find(|a| a.0 == m).and_then(|a| {
            let t = asm.find(a.1)?.transform;
            let q = inv * (t * crate::kernel::Point3::origin());
            Some((a.1, [q.x, q.y]))
        });
        let to = match r.place {
            Place::Rotation => {
                let pivot = arm.map_or(r.pivot, |a| a.1);
                belt::turn_to_length(&now, m, pivot, length).map(|t| {
                    let c = centres[m];
                    let v = [c[0] - pivot[0], c[1] - pivot[1]];
                    let (sn, cs) = t.sin_cos();
                    [
                        pivot[0] + cs * v[0] - sn * v[1],
                        pivot[1] + sn * v[0] + cs * v[1],
                    ]
                })
            }
            _ => {
                let dir = if r.place == Place::ControlledSliding {
                    let a = r.angle.to_radians();
                    [a.cos(), a.sin()]
                } else {
                    let from = centres[usize::from(m == 0)];
                    let d = [centres[m][0] - from[0], centres[m][1] - from[1]];
                    let l = d[0].hypot(d[1]).max(1e-12);
                    [d[0] / l, d[1] / l]
                };
                belt::slide_to_length(&now, m, dir, length)
                    .map(|s| [centres[m][0] + dir[0] * s, centres[m][1] + dir[1] * s])
            }
        };
        match (to, occ) {
            (Ok(to), Some(occ)) => {
                let mut c = centres.to_vec();
                c[m] = to;
                let mv = Moved {
                    member: m,
                    occ,
                    from: centres[m],
                    to,
                    arm,
                };
                return match made(c, Some(mv), true) {
                    Ok(rb) => (Ok(0.0), Some(rb)),
                    Err(e) => (Err(e), None),
                };
            }
            (Err(err), _) if lock => {
                return (
                    Err(format!("{err}; Lock Belt Length keeps the belt as it is")),
                    None,
                );
            }
            _ => {}
        }
    }
    if lock {
        // Nothing keeps the length: the belt stays, the length needed said.
        return (belt::path(&now).map(|p| p.length() - length), None);
    }
    match made(centres.to_vec(), None, false) {
        Ok(rb) => (Ok(rb.length - length), Some(rb)),
        Err(e) => (Err(e), None),
    }
}

/// Makes the belt of drift `d` follow its pulleys (`drifts`): moved as
/// one, the belt is placed with them; moved apart, the member that keeps
/// the length moves (its seat's coordinate system slides, or its tensioner
/// arm turns) and the band is made again round the pulleys where they now
/// stand, keeping its material and appearance. The caller solves after it.
/// [`band_for`] then [`follow_with`]: the band can be made on a worker.
pub fn follow(project: &mut Project, asm_id: DocumentId, d: &Drift) -> Result<(), String> {
    let band = match &d.rebuild {
        Some(rb) => {
            let e = match project.document(rb.doc).map(|x| &x.data) {
                Some(DocumentData::Part(p)) => p.element.clone(),
                _ => return Err("the belt's part is gone".into()),
            };
            Some(band_for(
                &e.ok_or("the belt was not made by a generator")?,
                rb,
            )?)
        }
        None => None,
    };
    follow_with(project, asm_id, d, band)
}

/// The band of a belt rebuilt by `rb` round its pulleys' new centres, from
/// what the belt part's generator element `e` stores (radii, sides,
/// section); its element carries the new centres and length. The costly
/// part of [`follow`] (a sketch and an Extrude), free of the project.
pub fn band_for(
    e: &crate::design::Element,
    rb: &Rebuild,
) -> Result<crate::part::PartDocument, String> {
    let mut e = e.clone();
    let get = |k: String| e.extra.get(&k).copied();
    let mut pulleys = Vec::with_capacity(rb.centres.len());
    for (i, c) in rb.centres.iter().enumerate() {
        let r = get(format!("r{i}")).ok_or("the belt stores no pulleys")?;
        pulleys.push(crate::design::belt::Pulley {
            center: *c,
            radius: r,
            back: get(format!("b{i}")).unwrap_or(0.0) > 0.5,
        });
    }
    let (Some(inner), Some(outer), Some(width)) = (
        get("inner".into()),
        get("outer".into()),
        get("width".into()),
    ) else {
        return Err(
            "the belt was made before it stored its section: Edit the drive to rebuild it".into(),
        );
    };
    let path = crate::design::belt::path(&pulleys)?;
    let mut part = crate::design::belt_model::band(&path, inner, outer, width)?;
    for (i, c) in rb.centres.iter().enumerate() {
        e.extra.insert(format!("x{i}"), c[0]);
        e.extra.insert(format!("y{i}"), c[1]);
    }
    e.extra.insert("length".into(), path.length());
    part.element = Some(e);
    part.regenerate().map_err(|e| e.to_string())?;
    if !part.feature_health.is_empty() {
        return Err("the belt could not be made round its pulleys".into());
    }
    Ok(part)
}

/// [`follow`] with the band already made by [`band_for`] (`None` for a
/// drift that only places the belt).
pub fn follow_with(
    project: &mut Project,
    asm_id: DocumentId,
    d: &Drift,
    band: Option<crate::part::PartDocument>,
) -> Result<(), String> {
    let Some(rb) = &d.rebuild else {
        if let Some(t) = d.place
            && let Some(o) = asm_mut(project, asm_id)?.find_mut(d.belt)
        {
            o.transform = t;
        }
        return Ok(());
    };
    let mut part = band.ok_or("the belt's band was not made")?;
    let belt_t = asm_mut(project, asm_id)?
        .find(d.belt)
        .ok_or("the belt is gone")?
        .transform;
    if let Some(m) = &rb.moved {
        match m.arm {
            Some((arm, pivot)) => {
                let a = (m.from[1] - pivot[1]).atan2(m.from[0] - pivot[0]);
                let b = (m.to[1] - pivot[1]).atan2(m.to[0] - pivot[0]);
                let about = belt_t
                    * Transform3::new(Vector3::new(pivot[0], pivot[1], 0.0), Vector3::zeros());
                let turn = about
                    * Transform3::new(Vector3::zeros(), Vector3::z() * (b - a))
                    * about.inverse();
                let o = asm_mut(project, asm_id)?
                    .find_mut(arm)
                    .ok_or("the tensioner arm is gone")?;
                o.transform = turn * o.transform;
            }
            None => {
                let ((socc, ucs), frame) = {
                    let Some(DocumentData::Assembly(a)) = project.document(asm_id).map(|x| &x.data)
                    else {
                        return Err("no assembly is open".into());
                    };
                    let mate = elements::axis_mate(a, m.occ).ok_or("the pulley has no seat")?;
                    let seat = elements::seat_ucs(project, a, mate)
                        .ok_or("the pulley stands on no coordinate system of its own")?;
                    let frame = elements::seat_frame(project, a, mate)
                        .ok_or("the pulley's coordinate system is gone")?;
                    (seat, frame)
                };
                let v = belt_t * Vector3::new(m.to[0] - m.from[0], m.to[1] - m.from[1], 0.0);
                let at = Transform3::new(v, Vector3::zeros()) * frame;
                elements::move_seat_ucs(project, asm_id, socc, &ucs, &at)?;
            }
        }
    }
    // The arm turned with the other pulleys moved: its limits from where
    // it now stands, round the pulleys where they now stand.
    if let Some(Moved {
        member,
        arm: Some((arm, pivot)),
        ..
    }) = &rb.moved
        && let Some(e) = &part.element
    {
        let pulleys: Vec<crate::design::belt::Pulley> = rb
            .centres
            .iter()
            .enumerate()
            .map(|(i, c)| crate::design::belt::Pulley {
                center: *c,
                radius: e.extra.get(&format!("r{i}")).copied().unwrap_or(0.0),
                back: e.extra.get(&format!("b{i}")).is_some_and(|b| *b > 0.5),
            })
            .collect();
        let joint = match project.document(asm_id).map(|x| &x.data) {
            Some(DocumentData::Assembly(a)) => a
                .constraints
                .iter()
                .find(|c| c.kind == ConstraintKind::Rotational && c.b.occurrence() == *arm)
                .map(|c| c.id),
            _ => None,
        };
        if let Some(j) = joint {
            // Best effort: an idler that no longer carries the belt keeps
            // the limits it had.
            let _ = set_arm_limits(project, asm_id, j, &pulleys, *member, *pivot);
        }
    }
    let keep = match project.document(rb.doc).map(|x| &x.data) {
        Some(DocumentData::Part(p)) => (p.material.clone(), p.appearance.clone(), p.looks.clone()),
        _ => return Err("the belt's part is gone".into()),
    };
    (part.material, part.appearance, part.looks) = keep;
    if let Some(x) = project.document_mut(rb.doc) {
        x.data = DocumentData::Part(part);
    }
    Ok(())
}

#[cfg(test)]
mod tests {

    /// The links run from the first member that turns in the assembly; the
    /// others turn by their ratio to it (a virtual driver hands the drive
    /// on).
    #[test]
    fn links_start_at_the_first_member_that_turns() {
        use crate::design::belt_model::{DriveKind, Member};
        let m = |c: [f64; 2], size: f64| Member {
            center: c,
            size,
            flat: false,
            back: false,
            bore: 10.0,
        };
        let drive = Drive {
            kind: DriveKind::VBelt {
                section: crate::design::belt::v_section("SPZ").unwrap_or_else(|| panic!("SPZ")),
                belts: 1,
            },
            members: vec![
                m([0.0, 0.0], 100.0),
                m([300.0, 0.0], 200.0),
                m([150.0, 200.0], 50.0),
            ],
        };
        let (d, rest) = link_ratios(&drive, &[true, true, true]).unwrap_or_else(|| panic!("links"));
        assert_eq!(d, 0);
        assert_eq!(rest.len(), 2);
        assert!((rest[0].1 - drive.ratio(1)).abs() < 1e-12);
        let (d, rest) =
            link_ratios(&drive, &[false, true, true]).unwrap_or_else(|| panic!("links"));
        assert_eq!((d, rest.len()), (1, 1));
        assert!((rest[0].1 - drive.ratio(2) / drive.ratio(1)).abs() < 1e-12);
        assert!(link_ratios(&drive, &[false, true, false]).is_none());
    }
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
        let extra = belt_extra(&drive, path.length());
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

    fn asm_of(p: &Project, a: DocumentId) -> AssemblyDocument {
        match p.document(a).map(|d| &d.data) {
            Some(DocumentData::Assembly(x)) => x.clone(),
            _ => panic!("no assembly"),
        }
    }

    /// Solves assembly `a` and moves its components.
    fn solve_in(p: &mut Project, a: DocumentId) {
        let mut asm = asm_of(p, a);
        let s = elements::solve(p, &asm);
        assert!(s.converged, "residual {}", s.residual);
        crate::assembly::flexible::apply(&s, &mut asm);
        if let Some(d) = p.document_mut(a) {
            d.data = DocumentData::Assembly(asm);
        }
    }

    fn origin_of(p: &Project, a: DocumentId, occ: u32) -> Point3 {
        asm_of(p, a).find(occ).unwrap().transform * Point3::origin()
    }

    /// A drive laid out from `rows` and placed as the generator does: the
    /// rows and Lock Belt Length stored with every part, the belt with its
    /// numbers, a tensioner arm under each Rotation Driven row.
    fn placed_rows(
        rows: &[crate::design::belt_layout::Row],
        lock: bool,
    ) -> (Project, DocumentId, Placed, Drive) {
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
        let mut values = layout::rows_to_values(rows);
        values.push(crate::design::ElementValue {
            tab: 0,
            label: layout::LOCK.into(),
            num: None,
            index: None,
            check: Some(lock),
        });
        let stamp = |index: usize, extra| crate::design::Element {
            command: "design.v_belts".into(),
            index,
            values: values.clone(),
            extra,
        };
        let mut parts = Vec::new();
        for i in 0..n {
            let mut q = drive.member_part(i).unwrap();
            q.element = Some(stamp(i, Default::default()));
            q.regenerate().unwrap();
            parts.push(Some(q));
        }
        let mut belt = drive.belt_part().unwrap();
        belt.element = Some(stamp(n, belt_extra(&drive, path.length())));
        belt.regenerate().unwrap();
        let mut arms = vec![None; n];
        for (i, r) in rows.iter().enumerate() {
            if r.place != layout::Place::Rotation {
                continue;
            }
            let c = drive.members[i].center;
            let len = (c[0] - r.pivot[0]).hypot(c[1] - r.pivot[1]);
            let (mut part, pivot_ucs, end_ucs) =
                crate::design::belt_model::arm_part(len, 30.0, 8.0, 10.0, 12.0, 20.0).unwrap();
            let mut ex = std::collections::BTreeMap::new();
            ex.insert(ARM.to_owned(), i as f64);
            part.element = Some(crate::design::Element {
                command: "design.v_belts".into(),
                index: n + 1,
                values: Vec::new(),
                extra: ex,
            });
            part.regenerate().unwrap();
            assert!(part.feature_health.is_empty(), "{:?}", part.feature_health);
            arms[i] = Some(Arm {
                part,
                pivot_ucs,
                end_ucs,
                drop: 20.0,
                pivot: r.pivot,
                seat: (None, None),
            });
        }
        let mut p = Project::new("Test");
        let a = p.add_document("Drive", DocumentData::Assembly(AssemblyDocument::default()));
        let placed = place_with(
            &mut p,
            a,
            &Transform3::new(Vector3::new(5.0, -7.0, 12.0), Vector3::z() * 0.4),
            &drive,
            parts,
            Some(belt),
            ("V-Belt Pulley", "V-Belt"),
            &[],
            arms,
        )
        .unwrap();
        (p, a, placed, drive)
    }

    /// Two pulleys and an idler on a tensioner arm (Rotation Driven).
    fn tensioner_rows() -> (Vec<crate::design::belt_layout::Row>, usize) {
        use crate::design::belt_layout as layout;
        let kind = DriveKind::VBelt {
            section: v_section("SPZ").unwrap(),
            belts: 1,
        };
        let mut rows = layout::default_rows(300.0);
        rows[1].place = layout::Place::Coordinates;
        let (k, mut t) = layout::new_idler(kind, &rows);
        t.place = layout::Place::Rotation;
        rows.insert(k, t);
        (rows, k)
    }

    /// The belt's stored length.
    fn belt_length(p: &Project, placed: &Placed) -> f64 {
        let a = p
            .documents()
            .iter()
            .find_map(|d| match &d.data {
                DocumentData::Assembly(x) => Some(x),
                _ => None,
            })
            .unwrap();
        let doc = a.find(placed.belt.unwrap()).unwrap().component.document;
        match p.document(doc).map(|d| &d.data) {
            Some(DocumentData::Part(q)) => q.element.as_ref().unwrap().extra["length"],
            _ => panic!("no belt"),
        }
    }

    /// The tensioner's arm turns on a Rotational joint about its centre:
    /// placed, nothing moves; turned by hand, the idler goes round with it
    /// on the arm's circle and — the length not locked — the belt is made
    /// again round it at the length it now needs; then nothing drifts.
    #[test]
    fn a_tensioner_arm_turns_on_its_joint() {
        let (rows, k) = tensioner_rows();
        let (mut p, a, placed, drive) = placed_rows(&rows, false);
        assert_eq!(placed.arms.len(), 1);
        let (_, arm, joint) = placed.arms[0];
        let asm = asm_of(&p, a);
        assert_eq!(
            asm.constraint(joint).map(|c| c.kind),
            Some(ConstraintKind::Rotational)
        );
        let idler = placed.pulleys[k];
        let before = origin_of(&p, a, idler);
        solve_in(&mut p, a);
        assert!(
            (origin_of(&p, a, idler) - before).norm() < 1e-6,
            "the first solve moved it"
        );
        assert!(drifts(&p, &asm_of(&p, a)).is_empty());
        // Free: one turn left (the arm), the idler's own spin aside.
        let pivot = origin_of(&p, a, arm);
        let r0 = (before - pivot).xy().norm();
        {
            let mut asm = asm_of(&p, a);
            let frame = asm.find(placed.belt.unwrap()).unwrap().transform;
            let about = Transform3::new(pivot.coords, Vector3::zeros());
            let turn = about
                * Transform3::new(Vector3::zeros(), frame * Vector3::z() * 0.12)
                * about.inverse();
            let o = asm.find_mut(arm).unwrap();
            o.transform = turn * o.transform;
            p.document_mut(a).unwrap().data = DocumentData::Assembly(asm);
        }
        solve_in(&mut p, a);
        let after = origin_of(&p, a, idler);
        assert!((after - before).norm() > 1.0, "the idler stayed");
        assert!(
            ((after - pivot).xy().norm() - r0).abs() < 1e-6,
            "off its arm"
        );
        let l0 = belt_length(&p, &placed);
        let d = drifts(&p, &asm_of(&p, a));
        assert_eq!(d.len(), 1, "{d:?}");
        let rb = d[0].rebuild.clone().unwrap();
        assert!(rb.moved.is_none() && !rb.kept, "{rb:?}");
        assert!((rb.length - l0).abs() > 0.5, "{} vs {l0}", rb.length);
        follow(&mut p, a, &d[0]).unwrap();
        solve_in(&mut p, a);
        assert!(drifts(&p, &asm_of(&p, a)).is_empty());
        assert!((belt_length(&p, &placed) - rb.length).abs() < 1e-9);
        let _ = drive;
    }

    /// The tensioner's Rotational joint carries turn limits from the arm's
    /// geometry: the arm stands between them, a turn past one is held at it
    /// by the solve, and there the idler still carries the belt.
    #[test]
    fn a_tensioner_arm_stops_at_its_limits() {
        let (rows, k) = tensioner_rows();
        let (mut p, a, placed, drive) = placed_rows(&rows, false);
        let (_, arm, joint) = placed.arms[0];
        let asm = asm_of(&p, a);
        let c = asm.constraint(joint).unwrap().clone();
        let (lo, hi) = (c.min.unwrap(), c.max.unwrap());
        let v0 = elements::value(&p, &asm, &c).unwrap();
        assert!(lo < v0 - 0.05 && v0 + 0.05 < hi, "{lo} {v0} {hi}");
        // The limits are the belt's: the same as the drive's own range.
        let pivot = rows[k].pivot;
        let (rlo, rhi) = crate::design::belt::arm_range(
            &drive.pulleys(),
            k,
            pivot,
            crate::design::belt::ARM_MIN_WRAP,
        )
        .unwrap();
        assert!((lo - v0 - rlo).abs() < 1e-6 && (hi - v0 - rhi).abs() < 1e-6);
        // A turn of the arm by t moves the joint's value by t (both count
        // counter-clockwise about the belt's plane).
        let frame = asm.find(placed.belt.unwrap()).unwrap().transform;
        let piv = origin_of(&p, a, arm);
        let turn_by = |p: &mut Project, t: f64| {
            let mut asm = asm_of(p, a);
            let about = Transform3::new(piv.coords, Vector3::zeros());
            let turn = about
                * Transform3::new(Vector3::zeros(), frame * Vector3::z() * t)
                * about.inverse();
            let o = asm.find_mut(arm).unwrap();
            o.transform = turn * o.transform;
            p.document_mut(a).unwrap().data = DocumentData::Assembly(asm);
        };
        let mut q = p.clone();
        turn_by(&mut q, 0.05);
        let v = elements::value(&q, &asm_of(&q, a), &c).unwrap();
        assert!((v - v0 - 0.05).abs() < 1e-6, "{v} {v0}");
        // Past the upper limit: held there.
        turn_by(&mut p, hi - v0 + 0.3);
        solve_in(&mut p, a);
        let asm = asm_of(&p, a);
        let v = elements::value(&p, &asm, asm.constraint(joint).unwrap()).unwrap();
        assert!((v - hi).abs() < 1e-4, "{v} vs {hi}");
        let idler = origin_of(&p, a, placed.pulleys[k]);
        let local = frame.inverse() * idler;
        let mut ps = drive.pulleys();
        ps[k].center = [local.x, local.y];
        let wrap = crate::design::belt::path(&ps)
            .map(|q| q.wrap(k))
            .unwrap_or(0.0);
        assert!(wrap >= 0.9 * crate::design::belt::ARM_MIN_WRAP, "{wrap}");
    }

    /// Lock Belt Length: the tensioner turned by hand goes back to keep the
    /// belt's length (its arm turns back), and the belt keeps its length.
    #[test]
    fn a_locked_belt_turns_the_tensioner_back() {
        let (rows, k) = tensioner_rows();
        let (mut p, a, placed, _) = placed_rows(&rows, true);
        let (_, arm, _) = placed.arms[0];
        let idler = placed.pulleys[k];
        let before = origin_of(&p, a, idler);
        let l0 = belt_length(&p, &placed);
        {
            let mut asm = asm_of(&p, a);
            let pivot = asm.find(arm).unwrap().transform * Point3::origin();
            let frame = asm.find(placed.belt.unwrap()).unwrap().transform;
            let about = Transform3::new(pivot.coords, Vector3::zeros());
            let turn = about
                * Transform3::new(Vector3::zeros(), frame * Vector3::z() * -0.1)
                * about.inverse();
            let o = asm.find_mut(arm).unwrap();
            o.transform = turn * o.transform;
            p.document_mut(a).unwrap().data = DocumentData::Assembly(asm);
        }
        solve_in(&mut p, a);
        let d = drifts(&p, &asm_of(&p, a));
        assert_eq!(d.len(), 1);
        let rb = d[0].rebuild.clone().unwrap();
        assert!(
            rb.kept && rb.moved.as_ref().is_some_and(|m| m.arm.is_some()),
            "{rb:?}"
        );
        follow(&mut p, a, &d[0]).unwrap();
        solve_in(&mut p, a);
        assert!((origin_of(&p, a, idler) - before).norm() < 1e-4, "not back");
        assert!(drifts(&p, &asm_of(&p, a)).is_empty());
        assert!((belt_length(&p, &placed) - l0).abs() < 1e-6);
    }

    /// A shaft moved: the free-sliding pulley slides to keep the belt's
    /// length, the belt is made again round the pulleys where they stand,
    /// all in well under the interaction budget (rule 20).
    #[test]
    fn a_moved_driver_is_followed_by_the_sliding_pulley() {
        use crate::design::belt_layout as layout;
        let rows = layout::default_rows(300.0);
        let (mut p, a, placed, _) = placed_rows(&rows, false);
        let l0 = belt_length(&p, &placed);
        let c2_before = origin_of(&p, a, placed.pulleys[1]);
        // Pulley 1's seat 30 mm along the drive's Y.
        {
            let asm = asm_of(&p, a);
            let mate = elements::axis_mate(&asm, placed.pulleys[0]).unwrap();
            let (socc, ucs) = elements::seat_ucs(&p, &asm, mate).unwrap();
            let f = elements::seat_frame(&p, &asm, mate).unwrap();
            let at = Transform3::new(f * Vector3::new(0.0, 30.0, 0.0), Vector3::zeros()) * f;
            elements::move_seat_ucs(&mut p, a, socc, &ucs, &at).unwrap();
        }
        solve_in(&mut p, a);
        let d = drifts(&p, &asm_of(&p, a));
        assert_eq!(d.len(), 1);
        let rb = d[0].rebuild.clone().unwrap();
        assert!(
            rb.kept && rb.moved.as_ref().is_some_and(|m| m.member == 1),
            "{rb:?}"
        );
        // The band is made on a worker in the app; the rest is on the main
        // thread and must stay quick (rule 20).
        let e = match p.document(rb.doc).map(|x| &x.data) {
            Some(DocumentData::Part(q)) => q.element.clone().unwrap(),
            _ => panic!("no belt"),
        };
        let band = band_for(&e, &rb).unwrap();
        let t = std::time::Instant::now();
        follow_with(&mut p, a, &d[0], Some(band)).unwrap();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        solve_in(&mut p, a);
        assert!(drifts(&p, &asm_of(&p, a)).is_empty());
        assert!((belt_length(&p, &placed) - l0).abs() < 1e-6);
        // Pulley 2 slid (towards pulley 1: its way leaned with the move).
        assert!((origin_of(&p, a, placed.pulleys[1]) - c2_before).norm() > 0.5);
        assert!(
            ms < 100.0 || std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some(),
            "the seat took {ms:.0} ms to follow"
        );
    }

    /// Edit of a drive with a tensioner: its arm, joint and the arm's
    /// coordinate system go with the old drive; the drive's seats are listed
    /// for the browser's folder under the belt.
    #[test]
    fn a_drive_with_an_arm_is_replaced_whole() {
        let (rows, _) = tensioner_rows();
        let (mut p, a, placed, drive) = placed_rows(&rows, false);
        let asm = asm_of(&p, a);
        let seats = drive_seats(&p, &asm);
        assert_eq!(seats.len(), 1);
        assert_eq!(seats[0].0, placed.belt.unwrap());
        // Three pulleys on coordinate systems... two: the idler rides on
        // its arm; and the arm's pivot.
        assert_eq!(seats[0].1.len(), 3, "{:?}", seats[0].1);
        let old = old_drive(
            &p,
            &asm,
            placed.pulleys[0],
            "design.v_belts",
            3,
            "V-Belt",
            [0.0, 0.0],
        )
        .unwrap();
        assert_eq!(old.arms.len(), 1);
        assert!(
            old.seats.iter().all(|s| s.0.is_none()),
            "an arm is no shaft"
        );
        let occs = asm.occurrences.len();
        let mut parts = Vec::new();
        for i in 0..3 {
            let mut q = drive.member_part(i).unwrap();
            q.regenerate().unwrap();
            parts.push(Some(q));
        }
        let mut belt = drive.belt_part().unwrap();
        belt.regenerate().unwrap();
        replace(
            &mut p,
            a,
            &old,
            &drive,
            parts,
            Some(belt),
            ("V-Belt Pulley", "V-Belt"),
            &[],
        )
        .unwrap();
        let asm = asm_of(&p, a);
        // The arm is gone (no arm given this time).
        assert_eq!(asm.occurrences.len(), occs - 1);
        assert!(
            !asm.constraints
                .iter()
                .any(|c| c.kind == ConstraintKind::Rotational)
        );
    }

    /// A drive whose second member is an Existing part of the assembly
    /// (picked by a round face, so it is held by a Mate of that face) and
    /// whose third is Virtual: placed, nothing has drifted; the existing part
    /// moved, the band follows it round the new centre while the virtual
    /// member stays where the belt stored it.
    #[test]
    fn an_existing_member_is_followed_and_a_virtual_one_stays() {
        use crate::design::belt_layout as layout;
        let kind = DriveKind::VBelt {
            section: v_section("SPZ").unwrap(),
            belts: 1,
        };
        let mut rows = layout::default_rows(300.0);
        let (j, r) = layout::new_pulley(kind, &rows);
        rows.insert(j, r);
        assert_eq!(rows.len(), 3);
        // Nothing slides: the belt takes the length the pulleys give.
        for r in rows.iter_mut() {
            r.place = layout::Place::Coordinates;
        }
        rows[1].source = layout::Source::Existing;
        rows[2].source = layout::Source::Virtual;
        let drive = layout::drive(kind, &rows);
        let path = drive.path().unwrap();
        let mut values = layout::rows_to_values(&rows);
        values.push(crate::design::ElementValue {
            tab: 0,
            label: layout::LOCK.into(),
            num: None,
            index: None,
            check: Some(false),
        });
        let stamp = |index: usize, extra| crate::design::Element {
            command: "design.v_belts".into(),
            index,
            values: values.clone(),
            extra,
        };
        let mut p = Project::new("Test");
        let a = p.add_document("Drive", DocumentData::Assembly(AssemblyDocument::default()));
        // The existing part: a pulley of the user's (no generator element)
        // standing at member 1's centre.
        let mut q = drive.member_part(1).unwrap();
        q.regenerate().unwrap();
        let c1 = drive.members[1].center;
        let doc = p.add_document("Mine", DocumentData::Part(q.clone()));
        let occ = asm_mut(&mut p, a).unwrap().place(
            DocRef::local(doc),
            "Mine",
            Transform3::new(Vector3::new(c1[0], c1[1], 0.0), Vector3::zeros()),
            false,
        );
        let pick = q
            .body
            .faces()
            .find_map(|(_, f)| {
                let name = f.name.clone()?;
                let hint = f.mesh.as_ref()?.positions.first().copied()?;
                let g = GeomRef::Face {
                    occurrence: occ,
                    sub: Vec::new(),
                    name,
                    hint: [hint.x, hint.y, hint.z],
                };
                match crate::assembly::relation::resolve_local(&q.body, &g) {
                    Ok(crate::assembly::Geom::Cylinder { p, d, .. })
                        if d.normalize().cross(&Vector3::z()).norm() < 1e-9
                            && p.x.hypot(p.y) < 1e-6 =>
                    {
                        Some(g)
                    }
                    _ => None,
                }
            })
            .expect("a round face on the pulley's axis");
        let mut first = drive.member_part(0).unwrap();
        first.element = Some(stamp(0, Default::default()));
        first.regenerate().unwrap();
        let mut belt = drive.belt_part().unwrap();
        belt.element = Some(stamp(3, belt_extra(&drive, path.length())));
        belt.regenerate().unwrap();
        let placed = place_members(
            &mut p,
            a,
            &Transform3::identity(),
            &drive,
            vec![
                MemberPart::Part(Box::new(first)),
                MemberPart::Existing(pick),
                MemberPart::Virtual,
            ],
            Some(belt),
            ("V-Belt Pulley", "V-Belt"),
            &[],
            Vec::new(),
        )
        .unwrap();
        assert_eq!(placed.existing.len(), 1);
        let asm = asm_of(&p, a);
        // The existing part is found by its Mate of the round face.
        let old = old_drive(
            &p,
            &asm,
            placed.belt.unwrap(),
            "design.v_belts",
            3,
            "",
            [0.0; 2],
        )
        .unwrap();
        assert_eq!(old.existing.len(), 1);
        assert_eq!(old.existing[0].0, occ);
        assert!(drifts(&p, &asm).is_empty());
        // The existing part 30 mm along X: the band follows it.
        let mut moved = asm.clone();
        let t = moved.find(occ).unwrap().transform;
        moved.find_mut(occ).unwrap().transform =
            Transform3::new(Vector3::new(30.0, 0.0, 0.0), Vector3::zeros()) * t;
        let d = drifts(&p, &moved);
        assert_eq!(d.len(), 1);
        assert!(d[0].place.is_none());
        let rb = d[0].rebuild.clone().expect("the band is made again");
        assert!(
            (rb.centres[1][0] - (c1[0] + 30.0)).abs() < 1e-6,
            "{:?}",
            rb.centres
        );
        assert!((rb.centres[1][1] - c1[1]).abs() < 1e-6);
        for i in [0, 2] {
            let c = drive.members[i].center;
            assert!((rb.centres[i][0] - c[0]).abs() < 1e-6, "member {i}");
            assert!((rb.centres[i][1] - c[1]).abs() < 1e-6, "member {i}");
        }
        assert!(
            d[0].change.as_ref().is_ok_and(|c| c.abs() > 0.1),
            "{:?}",
            d[0].change
        );
        if let Some(x) = p.document_mut(a) {
            x.data = DocumentData::Assembly(moved);
        }
        follow(&mut p, a, &d[0]).unwrap();
        // The band now stores the new centre: nothing has drifted any more.
        assert!(drifts(&p, &asm_of(&p, a)).is_empty());
    }
}
