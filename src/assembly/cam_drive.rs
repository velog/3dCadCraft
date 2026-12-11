//! Placing a cam and its follower in an assembly (spec
//! 6.2-design-calculators §3.9, §4a), GUI-free. A disc or cylindrical cam is
//! seated on its shaft (an axis Mate, its turn free — the value that drives
//! the cam — and its XY plane on the start plane; without picks on a
//! coordinate system of the assembly made where it stands); a linear cam is
//! held by three planes of a coordinate system so it can only slide along
//! its X (its YZ plane's offset is the slide). The follower is held the same
//! way so it can only slide along its own Y (its XZ plane's offset), and a
//! Transitional motion link keeps it on the cam whatever moves the cam.
//! Everything is created where the parts already stand: the first solve
//! moves nothing.

use super::GeomRef;
use super::elements::{hold, origin, seat, ucs_seat};
use super::motion::{LinkKind, MotionLink};
use super::relation::OriginItem;
use crate::document::{AssemblyDocument, DocRef, DocumentData, DocumentId, Project};
use crate::kernel::Transform3;
use crate::part::PartDocument;

/// Where things go.
#[derive(Clone, Debug)]
pub struct Setup {
    /// The cam's place in the assembly (its Z the axis for a turning cam).
    pub frame: Transform3,
    /// The follower's place in the cam's coordinates.
    pub follower_at: Transform3,
    /// The cam turns (disc, cylindrical); else it slides along its X.
    pub turns: bool,
    /// The picked shaft (a turning cam).
    pub axis: Option<GeomRef>,
    /// The picked start plane.
    pub start: Option<GeomRef>,
}

/// What [`place`] made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// The cam's occurrence.
    pub cam: u32,
    /// The follower's occurrence.
    pub follower: u32,
    /// The relationship that drives the cam (its axis Mate, or its slide).
    pub drive: u32,
    /// The relationship measuring the follower's slide.
    pub slide: u32,
    /// The Transitional link.
    pub link: u32,
}

fn asm_mut(p: &mut Project, id: DocumentId) -> Result<&mut AssemblyDocument, String> {
    match p.document_mut(id).map(|d| &mut d.data) {
        Some(DocumentData::Assembly(a)) => Ok(a),
        _ => Err("no assembly is open".into()),
    }
}

/// Holds occurrence `occ` standing at `at` by three planes of a coordinate
/// system of the assembly made there: two of them Flush, the third
/// (`slide`: the plane square to the motion) at its offset — the value a
/// motion link writes. Returns that relationship's id.
pub fn hold_sliding(
    project: &mut Project,
    asm_id: DocumentId,
    occ: u32,
    at: &Transform3,
    slide: OriginItem,
) -> Result<u32, String> {
    let (_, xy) = ucs_seat(project, asm_id, at)?;
    let GeomRef::Work { occurrence, id, .. } = &xy else {
        return Err("the coordinate system is missing".into());
    };
    let ucs = id.strip_suffix(":XY").unwrap_or(id).to_owned();
    let w = |s: &str| GeomRef::Work {
        occurrence: *occurrence,
        sub: Vec::new(),
        id: format!("{ucs}:{s}"),
    };
    let q = project.clone();
    let a = asm_mut(project, asm_id)?;
    let mut id = None;
    for (item, plane) in [
        (OriginItem::XyPlane, "XY"),
        (OriginItem::XzPlane, "XZ"),
        (OriginItem::YzPlane, "YZ"),
    ] {
        let c = hold(&q, a, origin(occ, item), w(plane))?;
        if item == slide {
            id = Some(c);
        }
    }
    if let Some(o) = a.find_mut(occ) {
        o.grounded = false;
    }
    id.ok_or_else(|| "the slide's plane is missing".to_owned())
}

/// Places the cam and its follower (parts already built) in assembly
/// `asm_id`; `names` are the base names (cam, follower). On an error the
/// project may be half changed: call it on a copy (rule 5).
pub fn place(
    project: &mut Project,
    asm_id: DocumentId,
    setup: Setup,
    cam: PartDocument,
    follower: PartDocument,
    names: (&str, &str),
) -> Result<Placed, String> {
    let name = project.free_name(names.0);
    let bore = crate::design::fit_note::bore_of(&cam);
    let doc = project.add_document(name.clone(), DocumentData::Part(cam));
    // The bore is nominal; its fit is a note in the Properties.
    if let Some(b) = bore {
        crate::design::fit_note::write(project, doc, b);
    }
    let cam_occ = asm_mut(project, asm_id)?.place(DocRef::local(doc), &name, setup.frame, false);
    let drive = if setup.turns {
        let (ax, st) = match (setup.axis.clone(), setup.start.clone()) {
            (Some(a), Some(s)) => (a, s),
            (a, s) => {
                let (ua, us) = ucs_seat(project, asm_id, &setup.frame)?;
                (a.unwrap_or(ua), s.unwrap_or(us))
            }
        };
        let q = project.clone();
        seat(&q, asm_mut(project, asm_id)?, cam_occ, ax, st)?.axis
    } else {
        hold_sliding(project, asm_id, cam_occ, &setup.frame, OriginItem::YzPlane)?
    };
    let at = setup.frame * setup.follower_at;
    let name = project.free_name(names.1);
    let doc = project.add_document(name.clone(), DocumentData::Part(follower));
    let f_occ = asm_mut(project, asm_id)?.place(DocRef::local(doc), &name, at, false);
    let slide = hold_sliding(project, asm_id, f_occ, &at, OriginItem::XzPlane)?;
    let a = asm_mut(project, asm_id)?;
    let link = a.motion.next_id();
    a.motion.links.push(MotionLink {
        id: link,
        driver: 0,
        driven: slide,
        kind: LinkKind::Transitional,
        ratio: 0.0,
        offset: 0.0,
        cam: Some(cam_occ),
        suppressed: false,
        last: None,
        spec: None,
    });
    Ok(Placed {
        cam: cam_occ,
        follower: f_occ,
        drive,
        slide,
        link,
    })
}

/// Places a generated part (a pin) at `frame`: seated on the picked axis
/// and start plane (an axis Mate and the plane), else held by a coordinate
/// system of the assembly made where it stands. Returns its occurrence.
pub fn place_seated(
    project: &mut Project,
    asm_id: DocumentId,
    part: PartDocument,
    name: &str,
    frame: Transform3,
    axis: Option<GeomRef>,
    start: Option<GeomRef>,
) -> Result<u32, String> {
    let name = project.free_name(name);
    let doc = project.add_document(name.clone(), DocumentData::Part(part));
    let occ = asm_mut(project, asm_id)?.place(DocRef::local(doc), &name, frame, false);
    let (ax, st) = match (axis, start) {
        (Some(a), Some(s)) => (a, s),
        (a, s) => {
            let (ua, us) = ucs_seat(project, asm_id, &frame)?;
            (a.unwrap_or(ua), s.unwrap_or(us))
        }
    };
    let q = project.clone();
    seat(&q, asm_mut(project, asm_id)?, occ, ax, st)?;
    Ok(occ)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::elements;
    use crate::design::cam::{DiscCam, Follower, Law, Motion, Segment};
    use crate::design::cam_model::{FollowerShape, disc_cam_part, follower_part};
    use crate::kernel::{Point3, Vector3};

    /// A disc cam without picks: the cam on the assembly's origin turning
    /// about Z, the follower above it on its slide; the first solve moves
    /// nothing and the link is Transitional on the cam.
    #[test]
    fn a_disc_cam_is_seated_and_linked() {
        let seg = |law, deg: f64, lift| Segment {
            law,
            span: deg.to_radians(),
            lift,
        };
        let c = DiscCam {
            base: 30.0,
            offset: 0.0,
            follower: Follower::Roller { r: 8.0 },
            motion: Motion {
                segments: vec![
                    seg(Law::Cycloidal, 180.0, 15.0),
                    seg(Law::Cycloidal, 180.0, -15.0),
                ],
            },
        };
        let mut cam = disc_cam_part(&c, 10.0, 12.0).unwrap();
        cam.regenerate().unwrap();
        let mut f = follower_part(&FollowerShape {
            follower: c.follower,
            width: 10.0,
            face: 0.0,
            stem: 30.0,
        })
        .unwrap();
        f.regenerate().unwrap();
        let mut p = Project::new("Test");
        let a = p.add_document("Cams", DocumentData::Assembly(AssemblyDocument::default()));
        let pitch = c.point(0.0).pitch;
        let placed = place(
            &mut p,
            a,
            Setup {
                frame: Transform3::identity(),
                follower_at: Transform3::new(
                    Vector3::new(pitch[0], pitch[1], 0.0),
                    Vector3::zeros(),
                ),
                turns: true,
                axis: None,
                start: None,
            },
            cam,
            f,
            ("Disc Cam", "Cam Follower"),
        )
        .unwrap();
        let asm = match p.document(a).map(|d| &d.data) {
            Some(DocumentData::Assembly(a)) => a.clone(),
            _ => panic!("no assembly"),
        };
        assert_eq!(asm.motion.links.len(), 1);
        assert_eq!(asm.motion.links[0].kind, LinkKind::Transitional);
        assert_eq!(asm.motion.links[0].cam, Some(placed.cam));
        let s = elements::solve(&p, &asm);
        assert!(s.converged, "residual {}", s.residual);
        let mut asm2 = asm.clone();
        crate::assembly::flexible::apply(&s, &mut asm2);
        let at = asm2.find(placed.follower).unwrap().transform * Point3::origin();
        assert!((at.y - 38.0).abs() < 1e-6 && at.x.abs() < 1e-6, "{at:?}");
        // The follower's slide reads where it stands and moves it along Y.
        let v = elements::value(&p, &asm, asm.constraint(placed.slide).unwrap());
        assert!(v.is_some());
        // Turning the cam lifts the follower by the motion law (as a drag of
        // the cam does): the law is symmetric here, so either way round the
        // lift is s(|θ|); within the display meshes' sag.
        let mut moved = asm2.clone();
        let before = moved.find(placed.cam).unwrap().transform;
        elements::turn_and_follow(&p, &mut moved, placed.drive, 0.3).unwrap();
        let turn = elements::turned_about(
            &before,
            &moved.find(placed.cam).unwrap().transform,
            &Vector3::z(),
        );
        assert!((turn.abs() - 0.3).abs() < 1e-6, "the cam turned {turn}");
        let at = moved.find(placed.follower).unwrap().transform * Point3::origin();
        let want = 38.0 + c.motion.at(turn.abs(), true).s;
        assert!(at.x.abs() < 1e-6, "{at:?}");
        assert!(
            (at.y - want).abs() < 0.15,
            "follower at {}, want {want}",
            at.y
        );
    }
}
