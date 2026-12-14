//! Audit of the Design tab's generators on different parts (spec
//! `docs/spec/6.2-design-calculators.md` §4a, `6.2-bolted-connection.md`):
//! every generator that places a component is placed, GUI-free and through
//! the same functions the app calls (`elements::axis_frame`, `seat`,
//! `hold_key`, `rack_seat`, `belt_drive::place_on`, `cam_drive::place`,
//! `cam_drive::place_seated`), onto a set of varied target parts — shafts of
//! several diameters (one in no table, Ø23.5), a shaft on an inclined axis, a
//! shaft in a linked file, one inside a subassembly, a plate with bores of
//! mixed sizes and an imported STEP plate. For each pair it checks that the
//! element lands coaxial with the picked axis, its XY plane on the start
//! plane, that the first solve converges and moves nothing, that nothing is
//! sick, the degrees of freedom left (a turn about the axis for a seated
//! element, none for a key), and that it follows when the target moves.
//!
//! The run prints the table (`cargo test --test element_audit -- --nocapture`).

use std::rc::Rc;

use cadcraft3d::assembly::relation::{self, ASSEMBLY, Geom, GeomRef, OriginItem};
use cadcraft3d::assembly::tree::Linked;
use cadcraft3d::assembly::{belt_drive, cam_drive, elements, flexible};
use cadcraft3d::design::belt_model::{Drive, DriveKind, Member};
use cadcraft3d::design::cam::{CylindricalCam, DiscCam, Follower, Law, Motion, Segment};
use cadcraft3d::design::gear::GearPair;
use cadcraft3d::design::pin::{PinJoint, PinKind};
use cadcraft3d::design::shaft::{self, Section, ShaftDesign};
use cadcraft3d::design::spring_model::{End, SpringModel};
use cadcraft3d::design::{belt, cam_model, chain, fit_note, gear_model, key, spring_model};
use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentData, DocumentId, Project};
use cadcraft3d::kernel::{Point3, Real, Transform3, Vector3};
use cadcraft3d::part::PartDocument;

/// Positions agree to this (mm).
const TOL: Real = 1e-5;

/// What an element sits on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// A shaft: hubs go over it.
    Shaft,
    /// A bore: shafts and pins go into it.
    Bore,
}

/// A target part in its assembly, with the picks a generator gets.
#[derive(Clone)]
struct Target {
    name: String,
    kind: Kind,
    project: Project,
    asm: DocumentId,
    linked: Rc<Linked>,
    /// The top occurrence holding the part.
    top: u32,
    /// Cylindrical face (shaft or bore wall).
    axis: GeomRef,
    /// Planar face square to the axis.
    start: GeomRef,
    /// The picked cylinder's diameter.
    d: Real,
    /// Another place of the top occurrence, to see the elements follow.
    moved: Transform3,
}

fn asm_of(p: &Project, id: DocumentId) -> &AssemblyDocument {
    match p.document(id).map(|d| &d.data) {
        Some(DocumentData::Assembly(a)) => a,
        _ => panic!("no assembly"),
    }
}

fn asm_mut(p: &mut Project, id: DocumentId) -> &mut AssemblyDocument {
    match p.document_mut(id).map(|d| &mut d.data) {
        Some(DocumentData::Assembly(a)) => a,
        _ => panic!("no assembly"),
    }
}

fn built(mut p: PartDocument) -> PartDocument {
    p.regenerate().expect("regenerate");
    p
}

/// A face of `part` (occurrence `top`, path `sub`) whose geometry `want`
/// takes (part coordinates).
fn face_where(
    part: &PartDocument,
    top: u32,
    sub: &[u32],
    want: impl Fn(&Geom) -> bool,
) -> Option<GeomRef> {
    part.body.faces().find_map(|(_, f)| {
        let name = f.name.clone()?;
        let g = GeomRef::Face {
            occurrence: top,
            sub: sub.to_vec(),
            name,
            hint: [0.0; 3],
        };
        relation::resolve_in(part, &g)
            .ok()
            .filter(|x| want(x))
            .map(|_| g)
    })
}

/// The round face of diameter `d` and the planar face square to Z through
/// `z0` (part coordinates; the shafts and plates here stand along Z).
fn picks(part: &PartDocument, top: u32, sub: &[u32], d: Real, z0: Real) -> (GeomRef, GeomRef) {
    let axis = face_where(part, top, sub, |g| {
        matches!(g, Geom::Cylinder { r, d: dir, .. } if (r * 2.0 - d).abs() < 1e-6 && dir.z.abs() > 1.0 - 1e-9)
    })
    .unwrap_or_else(|| panic!("no Ø{d} round face"));
    let start = face_where(
        part,
        top,
        sub,
        |g| matches!(g, Geom::Plane { p, n } if n.z.abs() > 1.0 - 1e-9 && (p.z - z0).abs() < 1e-6),
    )
    .unwrap_or_else(|| panic!("no plane at z = {z0}"));
    (axis, start)
}

/// A shaft Ø`d` × 60 with a Ø`d + 10` collar of 20 on its end: the elements
/// sit on the Ø`d`, their start the collar's shoulder (z = 60).
fn shaft_part(d: Real) -> PartDocument {
    let design = ShaftDesign {
        sections: vec![
            Section::cylinder(d, 60.0),
            Section::cylinder(d + 10.0, 20.0),
        ],
        ..ShaftDesign::default()
    };
    built(shaft::part(&design).expect("shaft"))
}

/// A 120 × 80 × 15 plate with through bores Ø20, Ø12 and Ø6.6 (a Hole
/// feature each, as Bolted Connection writes them).
fn plate_part() -> PartDocument {
    use cadcraft3d::assembly::bolted::{Drill, clearance_spec, drill};
    let mut p = built(PartDocument::with_box("Box1", [120.0, 80.0, 15.0]).expect("box"));
    for (x, y, d) in [(30.0, 40.0, 20.0), (70.0, 40.0, 12.0), (100.0, 20.0, 6.6)] {
        drill(
            &mut p,
            &Drill {
                component: DocRef::local(DocumentId::new_random()),
                face: "Box1:Top".into(),
                centers: vec![Point3::new(x, y, 15.0)],
                spec: clearance_spec(d),
            },
        )
        .expect("drill");
    }
    p
}

/// The imported plate of `tests/data/plate_hole.stp` (40 × 30 × 10, Ø10).
fn imported_plate() -> PartDocument {
    use cadcraft3d::part::import::ImportOp;
    use cadcraft3d::part::{BodyOp, BodyOpFeature};
    let file = "tests/data/plate_hole.stp";
    let text = std::fs::read_to_string(format!("{}/{file}", env!("CARGO_MANIFEST_DIR")))
        .expect("plate_hole.stp");
    let mut p = PartDocument::default();
    p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        file,
        text.as_str(),
    ))))
    .expect("import");
    built(p)
}

fn turn(rv: [Real; 3], at: [Real; 3]) -> Transform3 {
    Transform3::new(
        Vector3::new(at[0], at[1], at[2]),
        Vector3::new(rv[0], rv[1], rv[2]),
    )
}

/// A target with `part` placed (grounded) at `at` in a new assembly.
fn placed(name: &str, kind: Kind, part: PartDocument, at: Transform3, d: Real, z0: Real) -> Target {
    let mut project = Project::new("Audit");
    let asm = project.add_document("Asm", DocumentData::Assembly(AssemblyDocument::default()));
    let (axis, start) = picks(&part, 0, &[], d, z0);
    let doc = project.add_document("Target", DocumentData::Part(part));
    let top = asm_mut(&mut project, asm).place(DocRef::local(doc), "Target", at, true);
    let fix = |g: GeomRef| match g {
        GeomRef::Face { name, hint, .. } => GeomRef::Face {
            occurrence: top,
            sub: Vec::new(),
            name,
            hint,
        },
        g => g,
    };
    Target {
        name: name.into(),
        kind,
        project,
        asm,
        linked: Rc::new(Linked::new()),
        top,
        axis: fix(axis),
        start: fix(start),
        d,
        moved: at * turn([0.2, -0.1, 0.35], [12.0, -7.0, 5.0]),
    }
}

/// The shaft in a linked file (a part of another project).
fn linked_target(d: Real, at: Transform3) -> Target {
    let mut lib = Project::new("ShaftFile");
    let part = shaft_part(d);
    let (axis, start) = picks(&part, 0, &[], d, 60.0);
    let doc = lib.add_document("Shaft", DocumentData::Part(part));
    let lib_id = cadcraft3d::document::LibraryId::new_random();
    let mut linked = Linked::new();
    linked.insert(lib_id, Rc::new(lib));
    let mut project = Project::new("Audit");
    let asm = project.add_document("Asm", DocumentData::Assembly(AssemblyDocument::default()));
    let r = DocRef {
        library: Some(lib_id),
        document: doc,
        variant: None,
    };
    let top = asm_mut(&mut project, asm).place(r, "Linked Shaft", at, true);
    let fix = |g: GeomRef| match g {
        GeomRef::Face { name, hint, .. } => GeomRef::Face {
            occurrence: top,
            sub: Vec::new(),
            name,
            hint,
        },
        g => g,
    };
    Target {
        name: format!("Ø{d} shaft, linked file"),
        kind: Kind::Shaft,
        project,
        asm,
        linked: Rc::new(linked),
        top,
        axis: fix(axis),
        start: fix(start),
        d,
        moved: at * turn([-0.3, 0.2, 0.1], [4.0, 9.0, -6.0]),
    }
}

/// The shaft inside a subassembly (turned in it), the subassembly turned in
/// the top assembly: the picks carry the path down to the shaft.
fn nested_target(d: Real) -> Target {
    let mut project = Project::new("Audit");
    let part = shaft_part(d);
    let doc = project.add_document("Shaft", DocumentData::Part(part.clone()));
    let mut sub = AssemblyDocument::default();
    let inner = sub.place(
        DocRef::local(doc),
        "Shaft",
        turn([0.0, 0.5, 0.0], [10.0, 0.0, 5.0]),
        true,
    );
    let sub_doc = project.add_document("Sub", DocumentData::Assembly(sub));
    let asm = project.add_document("Asm", DocumentData::Assembly(AssemblyDocument::default()));
    let at = turn([0.1, 0.0, 0.6], [-20.0, 15.0, 3.0]);
    let top = asm_mut(&mut project, asm).place(DocRef::local(sub_doc), "Sub", at, true);
    let (axis, start) = picks(&part, top, &[inner], d, 60.0);
    Target {
        name: format!("Ø{d} shaft in a subassembly"),
        kind: Kind::Shaft,
        project,
        asm,
        linked: Rc::new(Linked::new()),
        top,
        axis,
        start,
        d,
        moved: at * turn([0.0, -0.25, 0.4], [8.0, 2.0, -9.0]),
    }
}

fn targets() -> Vec<Target> {
    let inclined = turn([0.4, -0.7, 0.3], [15.0, -8.0, 22.0]);
    let mut out = vec![
        placed(
            "Ø20 shaft along Z",
            Kind::Shaft,
            shaft_part(20.0),
            Transform3::identity(),
            20.0,
            60.0,
        ),
        placed(
            "Ø23.5 shaft, inclined axis",
            Kind::Shaft,
            shaft_part(23.5),
            inclined,
            23.5,
            60.0,
        ),
        placed(
            "Ø40 shaft, inclined axis",
            Kind::Shaft,
            shaft_part(40.0),
            turn([-0.9, 0.2, 1.1], [0.0, 30.0, -10.0]),
            40.0,
            60.0,
        ),
        linked_target(20.0, inclined),
        nested_target(30.0),
    ];
    let plate = plate_part();
    for d in [20.0, 12.0] {
        out.push(placed(
            &format!("plate, Ø{d} bore (bores Ø20 / Ø12 / Ø6.6)"),
            Kind::Bore,
            plate.clone(),
            inclined,
            d,
            15.0,
        ));
    }
    out.push(placed(
        "imported STEP plate, Ø10 bore",
        Kind::Bore,
        imported_plate(),
        inclined,
        10.0,
        10.0,
    ));
    out
}

// ---- checks ------------------------------------------------------------------

/// Geometry of `r` in assembly coordinates.
fn world(t: &Target, r: &GeomRef) -> Result<Geom, String> {
    elements::with_linked(t.linked.clone(), || {
        elements::world(&t.project, asm_of(&t.project, t.asm), r)
    })
}

/// A line or plane: a point and a direction.
type Ray = (Point3, Vector3);

/// The picked axis (point, direction) and start plane (point, normal), in
/// assembly coordinates.
fn axis_and_plane(t: &Target) -> Result<(Ray, Ray), String> {
    let a = match world(t, &t.axis)? {
        Geom::Cylinder { p, d, .. } => (p, d),
        g => return Err(format!("the axis pick is {g:?}")),
    };
    let s = match world(t, &t.start)? {
        Geom::Plane { p, n } => (p, n),
        g => return Err(format!("the start pick is {g:?}")),
    };
    Ok((a, s))
}

/// The generators' placement from the picks (`elements::axis_frame`).
fn frame(t: &Target) -> Result<(Transform3, Option<Real>), String> {
    elements::axis_frame(Some(world(t, &t.axis)?), Some(world(t, &t.start)?), false)
}

/// Solves and applies; refuses a solve that does not converge or has sick
/// relationships.
fn solve(t: &mut Target) -> Result<cadcraft3d::assembly::solve::Solved, String> {
    let s = elements::with_linked(t.linked.clone(), || {
        elements::solve(&t.project, asm_of(&t.project, t.asm))
    });
    if !s.converged {
        return Err(format!(
            "the solve did not converge (residual {:.2e})",
            s.residual
        ));
    }
    if !s.sick.is_empty() {
        return Err(format!("sick: {:?}", s.sick));
    }
    flexible::apply(&s, asm_mut(&mut t.project, t.asm));
    Ok(s)
}

/// Occurrence `occ` stands coaxial with the picked axis (its Z along it, its
/// origin on it) with its XY plane on the start plane; `on_plane` false for
/// a component whose origin is not its seat on the plane.
fn on_axis(t: &Target, occ: u32, on_plane: bool) -> Result<(), String> {
    let ((p, d), (q, n)) = axis_and_plane(t)?;
    let o = asm_of(&t.project, t.asm)
        .find(occ)
        .ok_or("the element is gone")?
        .transform;
    let c = o * Point3::origin();
    let z = o * Vector3::z();
    let off = (c - p) - d * d.dot(&(c - p));
    if off.norm() > TOL {
        return Err(format!("{:.2e} mm off the axis", off.norm()));
    }
    if z.cross(&d).norm() > 1e-6 {
        return Err(format!(
            "its Z is {:.2e} rad off the axis",
            z.cross(&d).norm()
        ));
    }
    if on_plane && n.dot(&(c - q)).abs() > TOL {
        return Err(format!(
            "{:.2e} mm off the start plane",
            n.dot(&(c - q)).abs()
        ));
    }
    Ok(())
}

/// The place of every occurrence.
fn places(t: &Target) -> Vec<(u32, Transform3)> {
    asm_of(&t.project, t.asm)
        .occurrences
        .iter()
        .map(|o| (o.id, o.transform))
        .collect()
}

/// The first solve moves nothing; `occ` keeps `dof` degrees of freedom (a
/// turn about the axis when 1).
fn first_solve(t: &mut Target, occ: u32, dof: usize) -> Result<(), String> {
    let before = places(t);
    let s = solve(t)?;
    for ((id, a), (_, b)) in before.iter().zip(places(t)) {
        let moved = (a * Point3::origin() - b * Point3::origin()).norm()
            + (a * Vector3::x() - b * Vector3::x()).norm();
        if moved > TOL {
            return Err(format!(
                "the first solve moved occurrence {id} by {moved:.2e}"
            ));
        }
    }
    let got = s.dof.get(&occ).copied().unwrap_or(0);
    if got != dof {
        return Err(format!("{got} degrees of freedom left, {dof} expected"));
    }
    if dof == 1 {
        let ((_, d), _) = axis_and_plane(t)?;
        let f = s.free.get(&occ).ok_or("no freedom reported")?;
        if !f.moves.is_empty() || f.turns.len() != 1 || f.turns[0].cross(&d).norm() > 1e-6 {
            return Err(format!(
                "free motions {f:?}, a turn about the axis expected"
            ));
        }
    }
    Ok(())
}

/// The target moves (and turns): after a solve `occ` is still on the axis.
fn follows(t: &mut Target, occ: u32, on_plane: bool) -> Result<(), String> {
    let moved = t.moved;
    asm_mut(&mut t.project, t.asm)
        .find_mut(t.top)
        .ok_or("the target is gone")?
        .transform = moved;
    solve(t)?;
    on_axis(t, occ, on_plane).map_err(|e| format!("after the target moved: {e}"))
}

/// Adds `part` as a document of the target's project placed at `at`.
fn add_part(t: &mut Target, part: PartDocument, name: &str, at: Transform3) -> (DocumentId, u32) {
    let doc = t
        .project
        .add_document(name.to_owned(), DocumentData::Part(part));
    let occ = asm_mut(&mut t.project, t.asm).place(DocRef::local(doc), name, at, false);
    (doc, occ)
}

/// The usual seat of a generated component (Spur Gears, Bearing, Spring,
/// Shaft in a bore): placed at the picks' frame, its axis Mated to the
/// picked cylinder and its XY plane on the start plane.
fn seat_generated(t: &mut Target, part: PartDocument, name: &str) -> Result<u32, String> {
    let (f, _) = frame(t)?;
    let (_, occ) = add_part(t, part, name, f);
    let q = t.project.clone();
    let (axis, start) = (t.axis.clone(), t.start.clone());
    let linked = t.linked.clone();
    let a = asm_mut(&mut t.project, t.asm);
    elements::with_linked(linked, || elements::seat(&q, a, occ, axis, start))?;
    Ok(occ)
}

/// Seated, solved, on the axis, following it.
fn seated_checks(t: &mut Target, occ: u32) -> Result<(), String> {
    on_axis(t, occ, true)?;
    first_solve(t, occ, 1)?;
    follows(t, occ, true)
}

// ---- the generators ----------------------------------------------------------

fn gear_teeth(d: Real) -> u32 {
    // The root circle well outside the bore (module 2).
    ((d + 30.0) / 2.0).ceil().max(20.0) as u32
}

/// Spur Gears: gear 1 on the target, gear 2 on a coordinate system at the
/// centre distance, the Rotation link between them.
fn spur_gears(t: &mut Target) -> Result<(), String> {
    let pair = GearPair {
        module: 2.0,
        teeth: [gear_teeth(t.d), 30],
        face: [12.0, 12.0],
        ..GearPair::default()
    };
    let g = pair.geometry()?;
    let mut gear1 = built(gear_model::gear_part(&pair, &g, 0, t.d)?);
    gear1.element = Some(cadcraft3d::design::Element {
        command: "design.spur_gear".into(),
        extra: [("bore".to_owned(), t.d)].into_iter().collect(),
        ..Default::default()
    });
    let o1 = seat_generated(t, gear1, "Spur Gear 1")?;
    let (f, _) = frame(t)?;
    let place2 = f * Transform3::new(Vector3::new(g.center_distance, 0.0, 0.0), Vector3::zeros());
    let place2 = elements::mesh_turn(&f, &place2, pair.teeth);
    let gear2 = built(gear_model::gear_part(&pair, &g, 1, 15.0)?);
    let (_, o2) = add_part(t, gear2, "Spur Gear 2", place2);
    let (ua, us) = elements::ucs_seat(&mut t.project, t.asm, &place2)?;
    let q = t.project.clone();
    let linked = t.linked.clone();
    let a = asm_mut(&mut t.project, t.asm);
    let s2 = elements::with_linked(linked.clone(), || elements::seat(&q, a, o2, ua, us))?;
    let m1 = elements::axis_mate(asm_of(&t.project, t.asm), o1).ok_or("gear 1 has no Mate")?;
    let q = t.project.clone();
    let a = asm_mut(&mut t.project, t.asm);
    elements::with_linked(linked, || {
        elements::gear_link(&q, a, m1, s2.axis, pair.teeth)
    })?;
    seated_checks(t, o1)
}

/// Bevel Gears: the pinion (a mesh body) seated on the target.
fn bevel_gears(t: &mut Target) -> Result<(), String> {
    let pair = cadcraft3d::design::bevel::BevelPair {
        module: 2.0,
        teeth: [gear_teeth(t.d), 40],
        face: 10.0,
        ..Default::default()
    };
    let g = pair.geometry()?;
    let mut gear = built(cadcraft3d::design::gear_mesh::bevel_part(
        &pair, &g, 0, t.d,
    )?);
    gear.element = Some(cadcraft3d::design::Element {
        command: "design.bevel_gear".into(),
        ..Default::default()
    });
    let o = seat_generated(t, gear, "Bevel Pinion")?;
    seated_checks(t, o)
}

/// Worm Gear: the worm (a mesh body) seated on the target, its root well
/// outside the bore.
fn worm_gear(t: &mut Target) -> Result<(), String> {
    let module = 2.0;
    let pair = cadcraft3d::design::worm::WormPair {
        module,
        diameter_factor: ((t.d + 4.0 * 2.4 * module) / module).ceil() + 2.0,
        ..Default::default()
    };
    let g = pair.geometry()?;
    let mut worm = built(cadcraft3d::design::gear_mesh::worm_part(&pair, &g, t.d)?);
    worm.element = Some(cadcraft3d::design::Element {
        command: "design.worm_gear".into(),
        ..Default::default()
    });
    let o = seat_generated(t, worm, "Worm")?;
    seated_checks(t, o)
}

/// Spur Gears with a rack: the pinion on the target, the rack held to its
/// coordinate system and linked to the pinion's turn.
fn rack(t: &mut Target) -> Result<(), String> {
    use cadcraft3d::design::rack::{RACK_TEETH, RackShape};
    let pair = GearPair {
        module: 2.0,
        teeth: [gear_teeth(t.d), RACK_TEETH],
        face: [12.0, 12.0],
        ..GearPair::default()
    };
    let g = pair.geometry()?;
    let pinion = built(gear_model::gear_part(&pair, &g, 0, t.d)?);
    let o1 = seat_generated(t, pinion, "Pinion")?;
    let shape = RackShape::of(&pair, 150.0, 16.0, 12.0);
    let (f, _) = frame(t)?;
    let at = f * gear_model::rack_in_pinion(&pair, &shape, 0.0);
    let (_, ro) = add_part(t, built(gear_model::rack_part(&shape)?), "Rack", at);
    let slide = elements::rack_seat(&mut t.project, t.asm, ro, &at)?;
    let m1 = elements::axis_mate(asm_of(&t.project, t.asm), o1).ok_or("no Mate")?;
    let q = t.project.clone();
    let linked = t.linked.clone();
    let a = asm_mut(&mut t.project, t.asm);
    elements::with_linked(linked, || {
        elements::rack_link(&q, a, m1, slide, g.pitch[0] / 2.0)
    })?;
    seated_checks(t, o1)
}

/// Parallel Key: DIN 6885 for the target's diameter, its frame along the
/// shaft's X (`align_x`), held in the shaft's frame (`hold_key`).
fn parallel_key(t: &mut Target) -> Result<(), String> {
    let k = key::size_for(t.d)?;
    let part = built(gear_model::key_part(&k, 25.0, key::Ends::Rounded)?);
    let (f, _) = frame(t)?;
    let x_ref = GeomRef::Origin {
        occurrence: t.axis.occurrence(),
        sub: t.axis.sub().to_vec(),
        item: OriginItem::XAxis,
    };
    let place = elements::align_x(&f, world(t, &x_ref)?.direction());
    let floor = Transform3::new(Vector3::new(t.d / 2.0 - k.t1, 0.0, 0.0), Vector3::zeros());
    let (_, occ) = add_part(t, part, "Key", place * floor);
    let q = t.project.clone();
    let linked = t.linked.clone();
    let (axis, start) = (t.axis.clone(), t.start.clone());
    let a = asm_mut(&mut t.project, t.asm);
    let held = elements::with_linked(linked, || elements::hold_key(&q, a, occ, &axis, start))?;
    if held.is_none() {
        return Err("hold_key: the key's planes are not parallel to the shaft's".into());
    }
    // Its floor on the shaft's axis line's side: the key's origin at r − t1
    // from the axis, in the start plane.
    let check = |t: &Target| -> Result<(), String> {
        let ((p, d), (q, n)) = axis_and_plane(t)?;
        let o = asm_of(&t.project, t.asm).find(occ).ok_or("gone")?.transform;
        let c = o * Point3::origin();
        let r = ((c - p) - d * d.dot(&(c - p))).norm();
        if (r - (t.d / 2.0 - k.t1)).abs() > TOL {
            return Err(format!(
                "its floor is {r:.4} from the axis, {} expected",
                t.d / 2.0 - k.t1
            ));
        }
        if n.dot(&(c - q)).abs() > TOL {
            return Err("off the start plane".into());
        }
        Ok(())
    };
    check(t)?;
    first_solve(t, occ, 0)?;
    let moved = t.moved;
    asm_mut(&mut t.project, t.asm)
        .find_mut(t.top)
        .ok_or("gone")?
        .transform = moved;
    solve(t)?;
    check(t).map_err(|e| format!("after the target moved: {e}"))
}

/// Bearing: a deep groove ball bearing of the library whose bore is the
/// target's diameter.
fn bearing(t: &mut Target) -> Result<(), String> {
    use cadcraft3d::components::samples::{self, Kind as SKind};
    let Some(s) = samples::all()
        .into_iter()
        .find(|s| matches!(s.kind, SKind::Bearing(d, ..) if (d - t.d).abs() < 0.01))
    else {
        return Err(format!("n/a: the library has no bearing of bore {}", t.d));
    };
    let part = built(s.part().map_err(|e| e.to_string())?);
    let occ = seat_generated(t, part, "Bearing")?;
    seated_checks(t, occ)
}

/// Compression Spring over the shaft.
fn spring(t: &mut Target) -> Result<(), String> {
    let wire = 2.0;
    let model = SpringModel {
        wire,
        mean_diameter: t.d + wire + 2.0,
        active: 5.0,
        free_length: 40.0,
        ends: [End::default(); 2],
    };
    let part = built(spring_model::spring_part(&model)?);
    let occ = seat_generated(t, part, "Compression Spring")?;
    seated_checks(t, occ)
}

/// A belt / chain drive whose first pulley sits on the target (picked axis
/// and plane), the second on a coordinate system.
fn drive_on(t: &mut Target, kind: DriveKind, sizes: [Real; 2]) -> Result<(), String> {
    let drive = Drive {
        kind,
        members: vec![
            Member {
                center: [0.0, 0.0],
                size: sizes[0],
                flat: false,
                back: false,
                bore: t.d,
            },
            Member {
                center: [260.0, 0.0],
                size: sizes[1],
                flat: false,
                back: false,
                bore: 20.0,
            },
        ],
    };
    drive.path()?;
    let parts = (0..2)
        .map(|i| drive.member_part(i).map(|p| Some(built(p))))
        .collect::<Result<Vec<_>, _>>()?;
    let band = built(drive.belt_part()?);
    let (f, _) = frame(t)?;
    let seats: Vec<belt_drive::Seat> = vec![(Some(t.axis.clone()), Some(t.start.clone()))];
    let linked = t.linked.clone();
    let p = elements::with_linked(linked, || {
        belt_drive::place_on(
            &mut t.project,
            t.asm,
            &f,
            &drive,
            parts,
            Some(band),
            ("Pulley", "Belt"),
            &seats,
        )
    })?;
    let occ = p.pulleys[0];
    let doc = asm_of(&t.project, t.asm)
        .find(occ)
        .ok_or("gone")?
        .component
        .document;
    if fit_note::read(&t.project, doc).is_none() {
        return Err("the pulley's bore has no fit note".into());
    }
    on_axis(t, occ, true)?;
    first_solve(t, occ, 1)?;
    // The belt is grounded where it was made: only the pulley on the target
    // is checked to follow (the drive does not follow a moved shaft).
    follows(t, occ, true)
}

fn v_belts(t: &mut Target) -> Result<(), String> {
    let s = belt::v_section("SPZ").ok_or("no SPZ")?;
    drive_on(
        t,
        DriveKind::VBelt {
            section: s,
            belts: 1,
        },
        [(t.d + 50.0).max(80.0), 160.0],
    )
}

fn sync_belts(t: &mut Target) -> Result<(), String> {
    let p = belt::sync_profile("5M").ok_or("no 5M")?;
    // Teeth: a pitch diameter well outside the bore (5 mm pitch).
    let z = ((t.d + 30.0) * std::f64::consts::PI / 5.0).ceil().max(20.0);
    drive_on(
        t,
        DriveKind::Sync {
            profile: p,
            width: 15.0,
        },
        [z, 40.0],
    )
}

fn roller_chain(t: &mut Target) -> Result<(), String> {
    let c = chain::chain("08B").ok_or("no 08B")?;
    let z = ((t.d + 40.0) * std::f64::consts::PI / c.pitch)
        .ceil()
        .max(17.0);
    drive_on(
        t,
        DriveKind::Chain {
            size: c,
            strands: 1,
        },
        [z, 25.0],
    )
}

fn motion() -> Motion {
    let seg = |law, deg: Real, lift| Segment {
        law,
        span: deg.to_radians(),
        lift,
    };
    Motion {
        segments: vec![
            seg(Law::Cycloidal, 180.0, 12.0),
            seg(Law::Cycloidal, 180.0, -12.0),
        ],
    }
}

fn follower() -> PartDocument {
    built(
        cam_model::follower_part(&cam_model::FollowerShape {
            follower: Follower::Roller { r: 8.0 },
            width: 10.0,
            face: 0.0,
            stem: 30.0,
        })
        .expect("follower"),
    )
}

fn cam_on(t: &mut Target, cam: PartDocument, follower_at: Transform3) -> Result<(), String> {
    let (f, _) = frame(t)?;
    let linked = t.linked.clone();
    let setup = cam_drive::Setup {
        frame: f,
        follower_at,
        turns: true,
        axis: Some(t.axis.clone()),
        start: Some(t.start.clone()),
    };
    let p = elements::with_linked(linked, || {
        cam_drive::place(
            &mut t.project,
            t.asm,
            setup,
            cam,
            follower(),
            ("Cam", "Cam Follower"),
        )
    })?;
    let doc = asm_of(&t.project, t.asm)
        .find(p.cam)
        .ok_or("gone")?
        .component
        .document;
    if fit_note::read(&t.project, doc).is_none() {
        return Err("the cam's bore has no fit note".into());
    }
    on_axis(t, p.cam, true)?;
    first_solve(t, p.cam, 1)?;
    follows(t, p.cam, true)
}

fn cam_element(bore: Real) -> cadcraft3d::design::Element {
    cadcraft3d::design::Element {
        command: "design.cam".into(),
        values: vec![cadcraft3d::design::ElementValue {
            tab: 0,
            label: "Bore".into(),
            num: Some(bore),
            index: None,
            check: None,
        }],
        ..Default::default()
    }
}

fn disc_cam(t: &mut Target) -> Result<(), String> {
    let c = DiscCam {
        base: t.d / 2.0 + 20.0,
        offset: 0.0,
        follower: Follower::Roller { r: 8.0 },
        motion: motion(),
    };
    let mut part = built(cam_model::disc_cam_part(&c, 10.0, t.d)?);
    part.element = Some(cam_element(t.d));
    let pitch = c.point(0.0).pitch;
    cam_on(
        t,
        part,
        Transform3::new(Vector3::new(pitch[0], pitch[1], 0.0), Vector3::zeros()),
    )
}

fn cylindrical_cam(t: &mut Target) -> Result<(), String> {
    let c = CylindricalCam {
        radius: t.d / 2.0 + 25.0,
        depth: 8.0,
        roller: 6.0,
        start: 40.0,
        length: 80.0,
        motion: motion(),
    };
    let mut part = built(cam_model::cylindrical_cam_part(&c, t.d)?);
    part.element = Some(cam_element(t.d));
    cam_on(
        t,
        part,
        Transform3::new(Vector3::new(c.radius, 0.0, c.start), Vector3::zeros()),
    )
}

/// Shaft Generator: a shaft of the bore's diameter in the bore.
fn shaft_in_bore(t: &mut Target) -> Result<(), String> {
    let design = ShaftDesign {
        sections: vec![Section::cylinder(t.d, 40.0)],
        ..ShaftDesign::default()
    };
    let part = built(shaft::part(&design)?);
    let occ = seat_generated(t, part, "Shaft")?;
    seated_checks(t, occ)
}

fn pin(t: &mut Target, kind: PinKind) -> Result<(), String> {
    let j = PinJoint {
        kind,
        d: t.d,
        length: 30.0,
        force: 1000.0,
        rod: 10.0,
        fork: 8.0,
        shaft: 3.0 * t.d,
        hub: 5.0 * t.d,
        depth: 0.5 * t.d,
        torque: 1000.0,
        axial: 0.0,
    };
    let part = built(cadcraft3d::design::pin::pin_part(&j)?);
    // As the panel's By Hole: from the start plane into the material, the
    // holes asked for (the bore is there: nothing to cut).
    let ((p, d), (q, n)) = axis_and_plane(t)?;
    let at = p + d * (n.dot(&(q - p)) / n.dot(&d));
    let m = cadcraft3d::assembly::pin_holes::Making {
        pin: 0,
        at,
        dir: -n,
        length: j.length,
        d: j.d,
        fit: "H7".into(),
        skip: Vec::new(),
    };
    let (occ, _) = cadcraft3d::assembly::pin_holes::place(
        &mut t.project,
        &t.linked,
        t.asm,
        part,
        "Pin",
        &m,
        true,
        Some(t.axis.clone()),
        Some(t.start.clone()),
    )?;
    if cadcraft3d::assembly::pin_holes::of(asm_of(&t.project, t.asm), occ).is_some() {
        return Err("a pin in its bore cut a hole".into());
    }
    seated_checks(t, occ)
}

type Gen = fn(&mut Target) -> Result<(), String>;

fn generators() -> Vec<(&'static str, Kind, Gen)> {
    vec![
        ("Spur Gears", Kind::Shaft, spur_gears),
        ("Spur Gears + rack", Kind::Shaft, rack),
        ("Bevel Gears", Kind::Shaft, bevel_gears),
        ("Worm Gear", Kind::Shaft, worm_gear),
        ("Parallel Key", Kind::Shaft, parallel_key),
        ("Bearing", Kind::Shaft, bearing),
        ("Compression Spring", Kind::Shaft, spring),
        ("V-Belts", Kind::Shaft, v_belts),
        ("Synchronous Belts", Kind::Shaft, sync_belts),
        ("Roller Chains", Kind::Shaft, roller_chain),
        ("Disc Cam", Kind::Shaft, disc_cam),
        ("Cylindrical Cam", Kind::Shaft, cylindrical_cam),
        ("Shaft (in a bore)", Kind::Bore, shaft_in_bore),
        ("Clevis Pin", Kind::Bore, |t| pin(t, PinKind::Clevis)),
        ("Secure Pin", Kind::Bore, |t| pin(t, PinKind::Secure)),
        ("Radial Pin", Kind::Bore, |t| pin(t, PinKind::Radial)),
    ]
}

/// Every generator on every target it applies to. Results the library
/// cannot give (no bearing of that bore) are `n/a`; anything else that fails
/// fails the test.
#[test]
fn every_generator_on_every_target() {
    let targets = targets();
    let mut rows = Vec::new();
    let mut failed = Vec::new();
    for (g, kind, f) in generators() {
        for t in targets.iter().filter(|t| t.kind == kind) {
            let mut t = t.clone();
            let r = f(&mut t);
            let cell = match &r {
                Ok(()) => "pass".to_owned(),
                Err(e) if e.starts_with("n/a") => e.clone(),
                Err(e) => {
                    failed.push(format!("{g} on {}: {e}", t.name));
                    format!("FAIL: {e}")
                }
            };
            rows.push(format!("| {g} | {} | {cell} |", t.name));
        }
    }
    println!("| Component | Target | Result |\n|---|---|---|");
    for r in &rows {
        println!("{r}");
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The picks themselves resolve to what the targets are meant to be: the
/// shafts' and bores' diameters, the start planes square to the axes.
#[test]
fn targets_are_what_they_say() {
    for t in targets() {
        let ((_, d), (_, n)) = axis_and_plane(&t).unwrap_or_else(|e| panic!("{}: {e}", t.name));
        assert!(d.cross(&n).norm() < 1e-9, "{}", t.name);
        let (_, r) = frame(&t).unwrap();
        assert!((r.unwrap() * 2.0 - t.d).abs() < 1e-6, "{}: {r:?}", t.name);
        assert_ne!(t.axis.occurrence(), ASSEMBLY);
    }
}

// ---- pins that cut their holes (spec 6.2-design-calculators §3.10) ---------

/// A plain plate (no holes) `t` thick.
fn blank_plate(t: Real) -> PartDocument {
    built(PartDocument::with_box("Box1", [60.0, 40.0, t]).expect("box"))
}

fn volume(p: &PartDocument) -> Real {
    p.exact_bodies
        .0
        .iter()
        .filter_map(|b| b.volume_at(1e-3))
        .sum()
}

/// The part `r` in the target's project or its linked files.
fn part_in(p: &Project, linked: &Linked, r: DocRef) -> PartDocument {
    cadcraft3d::assembly::tree::part_of(p, linked, r)
        .cloned()
        .expect("the part")
}

/// A pin case: the assembly, its linked files, the parts it should cut (with
/// the hole's length through each), where the pin starts and goes, the
/// start plane pick and the occurrence that moves to see it follow.
struct PinCase {
    name: &'static str,
    project: Project,
    asm: DocumentId,
    linked: Linked,
    /// (part, the length of material the hole removes, blind).
    expect: Vec<(DocRef, Real)>,
    at: Point3,
    dir: Vector3,
    start: GeomRef,
    kind: PinKind,
    d: Real,
    length: Real,
    mover: u32,
}

fn top_plane(part: &PartDocument, top: u32, sub: &[u32], z: Real) -> GeomRef {
    face_where(
        part,
        top,
        sub,
        |g| matches!(g, Geom::Plane { p, n } if n.z > 1.0 - 1e-9 && (p.z - z).abs() < 1e-6),
    )
    .expect("the top face")
}

fn pin_cases() -> Vec<PinCase> {
    let mut out = Vec::new();
    let inclined = turn([0.4, -0.7, 0.3], [15.0, -8.0, 22.0]);
    // 1. A plate on an inclined place, a secure pin straight through.
    {
        let mut project = Project::new("Pins");
        let plate = blank_plate(10.0);
        let doc = project.add_document("Plate", DocumentData::Part(plate.clone()));
        let asm = project.add_document("Asm", DocumentData::Assembly(AssemblyDocument::default()));
        let top = asm_mut(&mut project, asm).place(DocRef::local(doc), "Plate", inclined, true);
        out.push(PinCase {
            name: "plate on an inclined place",
            asm,
            linked: Linked::new(),
            expect: vec![(DocRef::local(doc), 10.0)],
            at: inclined * Point3::new(30.0, 20.0, 10.0),
            dir: inclined * -Vector3::z(),
            start: top_plane(&plate, top, &[], 10.0),
            kind: PinKind::Secure,
            d: 8.0,
            length: 10.0,
            mover: top,
            project,
        });
    }
    // 2. The plate in a linked file.
    {
        let mut lib = Project::new("PlateFile");
        let plate = blank_plate(12.0);
        let doc = lib.add_document("Plate", DocumentData::Part(plate.clone()));
        let lib_id = cadcraft3d::document::LibraryId::new_random();
        let mut linked = Linked::new();
        linked.insert(lib_id, Rc::new(lib));
        let mut project = Project::new("Pins");
        let asm = project.add_document("Asm", DocumentData::Assembly(AssemblyDocument::default()));
        let r = DocRef {
            library: Some(lib_id),
            document: doc,
            variant: None,
        };
        let top = asm_mut(&mut project, asm).place(r, "Linked Plate", inclined, true);
        out.push(PinCase {
            name: "plate in a linked file",
            asm,
            linked,
            expect: vec![(r, 12.0)],
            at: inclined * Point3::new(20.0, 15.0, 12.0),
            dir: inclined * -Vector3::z(),
            start: top_plane(&plate, top, &[], 12.0),
            kind: PinKind::Secure,
            d: 6.0,
            length: 12.0,
            mover: top,
            project,
        });
    }
    // 3. The plate inside a subassembly, turned in it.
    {
        let mut project = Project::new("Pins");
        let plate = blank_plate(10.0);
        let doc = project.add_document("Plate", DocumentData::Part(plate.clone()));
        let mut sub = AssemblyDocument::default();
        let inner_at = turn([0.0, 0.5, 0.0], [10.0, 0.0, 5.0]);
        let inner = sub.place(DocRef::local(doc), "Plate", inner_at, true);
        let sub_doc = project.add_document("Sub", DocumentData::Assembly(sub));
        let asm = project.add_document("Asm", DocumentData::Assembly(AssemblyDocument::default()));
        let at = turn([0.1, 0.0, 0.6], [-20.0, 15.0, 3.0]);
        let top = asm_mut(&mut project, asm).place(DocRef::local(sub_doc), "Sub", at, true);
        let w = at * inner_at;
        out.push(PinCase {
            name: "plate inside a subassembly",
            asm,
            linked: Linked::new(),
            expect: vec![(DocRef::local(doc), 10.0)],
            at: w * Point3::new(40.0, 10.0, 10.0),
            dir: w * -Vector3::z(),
            start: top_plane(&plate, top, &[inner], 10.0),
            kind: PinKind::Secure,
            d: 8.0,
            length: 10.0,
            mover: top,
            project,
        });
    }
    // 4. A clevis: fork plates (one part placed twice) round a rod plate.
    {
        let mut project = Project::new("Pins");
        let fork = blank_plate(8.0);
        let rod = blank_plate(12.0);
        let f = project.add_document("Fork", DocumentData::Part(fork.clone()));
        let r = project.add_document("Rod", DocumentData::Part(rod));
        let asm = project.add_document("Asm", DocumentData::Assembly(AssemblyDocument::default()));
        let up = |z: Real| inclined * Transform3::translation(0.0, 0.0, z);
        let a = asm_mut(&mut project, asm);
        let top = a.place(DocRef::local(f), "Fork:1", up(20.0), true);
        a.place(DocRef::local(r), "Rod", up(8.0), true);
        a.place(DocRef::local(f), "Fork:2", up(0.0), true);
        out.push(PinCase {
            name: "clevis: fork part twice, rod",
            asm,
            linked: Linked::new(),
            expect: vec![(DocRef::local(f), 8.0), (DocRef::local(r), 12.0)],
            at: up(20.0) * Point3::new(30.0, 20.0, 8.0),
            dir: inclined * -Vector3::z(),
            start: top_plane(&fork, top, &[], 8.0),
            kind: PinKind::Clevis,
            d: 10.0,
            length: 28.0,
            mover: top,
            project,
        });
    }
    out
}

/// Each pin case through the same functions the app's OK calls
/// (`pin_holes::place`): the holes land in the parts it passes (one per
/// part, of the pin's diameter, through), nothing is sick, the first solve
/// moves nothing, the pin keeps its turn about its axis and follows the part
/// it is mated to, and removing the pin's holes gives the parts back.
#[test]
fn pins_cut_their_holes() {
    use cadcraft3d::assembly::pin_holes::{self, Making};
    let mut failed = Vec::new();
    for c in pin_cases() {
        let r = (|| -> Result<(), String> {
            let j = PinJoint {
                kind: c.kind,
                d: c.d,
                length: c.length,
                force: 1000.0,
                rod: 12.0,
                fork: 8.0,
                // A secure pin's model wants a hub round a shaft twice the
                // pin's diameter; the holes follow the case's own length.
                shaft: 2.0 * c.d + 1.0,
                hub: 4.0 * c.d + 1.0,
                depth: 0.5 * c.d,
                torque: 1000.0,
                axial: 0.0,
            };
            let part = built(cadcraft3d::design::pin::pin_part(&j)?);
            let before: Vec<Real> = c
                .expect
                .iter()
                .map(|(r, _)| volume(&part_in(&c.project, &c.linked, *r)))
                .collect();
            let mut project = c.project.clone();
            let m = Making {
                pin: 0,
                at: c.at,
                dir: c.dir,
                length: c.length,
                d: c.d,
                fit: "H7".into(),
                skip: Vec::new(),
            };
            let (occ, lk) = pin_holes::place(
                &mut project,
                &c.linked,
                c.asm,
                part,
                "Pin",
                &m,
                true,
                None,
                Some(c.start.clone()),
            )?;
            let rec = pin_holes::of(asm_of(&project, c.asm), occ)
                .cloned()
                .ok_or("no holes recorded")?;
            if rec.holes.len() != c.expect.len() {
                return Err(format!(
                    "{} holes, {} expected",
                    rec.holes.len(),
                    c.expect.len()
                ));
            }
            for ((r, t), v0) in c.expect.iter().zip(&before) {
                let p = part_in(&project, &lk, *r);
                if !p.feature_health.is_empty() {
                    return Err(format!("sick: {:?}", p.feature_health));
                }
                let want = std::f64::consts::PI * c.d * c.d / 4.0 * t;
                let got = v0 - volume(&p);
                if (got - want).abs() > 0.01 * want {
                    return Err(format!("the hole removed {got:.2} mm³, {want:.2} expected"));
                }
            }
            if c.expect.iter().any(|(r, _)| r.library.is_some()) && project.linked_edits.is_empty()
            {
                return Err("the linked part's hole is not in the file's edits".into());
            }
            // Solved as placed, the turn left, following its plate.
            let mut t = Target {
                name: c.name.into(),
                kind: Kind::Bore,
                project,
                asm: c.asm,
                linked: Rc::new(lk.clone()),
                top: c.mover,
                axis: GeomRef::Origin {
                    occurrence: occ,
                    sub: Vec::new(),
                    item: OriginItem::ZAxis,
                },
                start: c.start.clone(),
                d: c.d,
                moved: asm_of(&c.project, c.asm)
                    .find(c.mover)
                    .ok_or("no mover")?
                    .transform
                    * turn([0.2, -0.1, 0.35], [12.0, -7.0, 5.0]),
            };
            let before = places(&t);
            let s = solve(&mut t)?;
            for ((id, a), (_, b)) in before.iter().zip(places(&t)) {
                let moved = (a * Point3::origin() - b * Point3::origin()).norm();
                if moved > TOL {
                    return Err(format!("the first solve moved {id} by {moved:.2e}"));
                }
            }
            if s.dof.get(&occ).copied().unwrap_or(0) != 1 {
                return Err(format!("{:?} degrees of freedom", s.dof.get(&occ)));
            }
            // The pin follows the plate it is mated to: still on the hole's
            // axis (the wall's) after the plate moved.
            let wall = asm_of(&t.project, t.asm)
                .constraints
                .iter()
                .find_map(|k| match &k.b {
                    GeomRef::Face { name, .. } if name.ends_with(":Bore:1") => Some(k.b.clone()),
                    _ => None,
                })
                .ok_or("the pin is not mated to its hole")?;
            let (moved, mover) = (t.moved, t.mover());
            asm_mut(&mut t.project, t.asm)
                .find_mut(mover)
                .ok_or("the mover is gone")?
                .transform = moved;
            solve(&mut t)?;
            let (p, d) = match world(&t, &wall)? {
                Geom::Cylinder { p, d, .. } => (p, d),
                g => return Err(format!("the wall is {g:?}")),
            };
            let o = asm_of(&t.project, t.asm).find(occ).ok_or("gone")?.transform;
            let q = o * Point3::origin();
            let off = (q - p) - d * d.dot(&(q - p));
            if off.norm() > TOL || (o * Vector3::z()).cross(&d).norm() > 1e-6 {
                return Err(format!("after the move {:.2e} mm off its hole", off.norm()));
            }
            // Removing the pin's holes gives the parts back.
            let mut q = t.project.clone();
            let lk2 = pin_holes::remove(&mut q, &lk, c.asm, occ)?;
            for ((r, _), v0) in c.expect.iter().zip(&before_volumes(&c)) {
                let v = volume(&part_in(&q, &lk2, *r));
                if (v - v0).abs() > 1e-6 * v0 {
                    return Err(format!("after removing the holes {v:.2}, {v0:.2} before"));
                }
            }
            Ok(())
        })();
        let cell = match &r {
            Ok(()) => "pass".to_owned(),
            Err(e) => {
                failed.push(format!("{}: {e}", c.name));
                format!("FAIL: {e}")
            }
        };
        println!("| Pin with holes | {} | {cell} |", c.name);
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

fn before_volumes(c: &PinCase) -> Vec<Real> {
    c.expect
        .iter()
        .map(|(r, _)| volume(&part_in(&c.project, &c.linked, *r)))
        .collect()
}

impl Target {
    fn mover(&self) -> u32 {
        self.top
    }
}

// ---- insertion kinds and generator runs (spec 6.2-design-calculators §4e) ----

/// The part the target's pick lies on, as the target's project and linked
/// files hold it now (a linked part through its pending edit).
fn target_part(t: &Target, r: DocRef) -> PartDocument {
    cadcraft3d::assembly::generated::part_copy(&t.project, &t.linked, r).expect("the part")
}

/// Records what turned `before` into the target's project as a run, checks
/// what it lists, deletes it and checks the target's part is back to
/// `volume0` with everything the run made gone.
#[allow(clippy::too_many_arguments)]
fn record_and_delete(
    t: &mut Target,
    before: &Project,
    linked0: &Linked,
    command: &str,
    existing: &[u32],
    component: DocRef,
    volume0: Real,
    made: usize,
) -> Result<(), String> {
    use cadcraft3d::assembly::generated;
    let set = generated::record(before, &t.project, linked0, t.asm, command, existing);
    if set.occurrences.len() != made {
        return Err(format!(
            "{} occurrences recorded, {made} made",
            set.occurrences.len()
        ));
    }
    if set.existing != vec![t.top] {
        return Err(format!(
            "existing {:?}, the target {} expected",
            set.existing, t.top
        ));
    }
    let id = generated::add(&mut t.project, t.asm, set, "Run").ok_or("not added")?;
    let lk = generated::delete(&mut t.project, &t.linked, t.asm, id)?;
    t.linked = Rc::new(lk);
    let a = asm_of(&t.project, t.asm);
    let before_asm = asm_of(before, t.asm);
    if a.occurrences.len()
        != before_asm.occurrences.len()
            + usize::from(a.features.is_some() && before_asm.features.is_none())
    {
        return Err("Delete left occurrences of the run".into());
    }
    if a.constraints.len() != before_asm.constraints.len() || !a.motion.links.is_empty() {
        return Err("Delete left relationships or links of the run".into());
    }
    let v = volume(&target_part(t, component));
    if (v - volume0).abs() > 1e-6 * volume0 {
        return Err(format!("the part is {v} after Delete, {volume0} before"));
    }
    Ok(())
}

/// Parallel Key with Shaft Groove Create New: the groove cut into the picked
/// shaft's part wherever it is (inclined, a linked file, inside a
/// subassembly), its floor where the key sits; the run recorded and deleted
/// whole.
fn key_groove(t: &mut Target) -> Result<(), String> {
    use cadcraft3d::assembly::generated;
    let before = t.project.clone();
    let linked0 = (*t.linked).clone();
    let k = key::size_for(t.d)?;
    let l = 25.0;
    let (f, _) = frame(t)?;
    let x_ref = GeomRef::Origin {
        occurrence: t.axis.occurrence(),
        sub: t.axis.sub().to_vec(),
        item: OriginItem::XAxis,
    };
    let place = elements::align_x(&f, world(t, &x_ref)?.direction());
    let target = generated::cut_target(&t.project, &t.linked, asm_of(&t.project, t.asm), &t.axis)?;
    let v0 = volume(&target.part);
    let mut part = target.part.clone();
    let local = target.world.inverse() * place;
    gear_model::cut_shaft_keyway(
        &mut part,
        &local,
        t.d / 2.0,
        k.b,
        k.t1,
        l,
        key::Ends::Square,
    )?;
    // The strip of the section beyond the floor at r − t1, times the length.
    let r = t.d / 2.0;
    let prim = |y: Real| (y * (r * r - y * y).sqrt() + r * r * (y / r).asin()) / 2.0;
    let want = (prim(k.b / 2.0) - prim(-k.b / 2.0) - k.b * (r - k.t1)) * l;
    let got = v0 - volume(&part);
    if (got - want).abs() > 3e-3 * want {
        return Err(format!(
            "the groove removed {got:.3} mm³, {want:.3} expected"
        ));
    }
    let mut lk = (*t.linked).clone();
    generated::put_part(&mut t.project, &mut lk, target.component, part)?;
    t.linked = Rc::new(lk);
    let key_part = built(gear_model::key_part(&k, l, key::Ends::Square)?);
    let floor = Transform3::new(Vector3::new(t.d / 2.0 - k.t1, 0.0, 0.0), Vector3::zeros());
    let (_, occ) = add_part(t, key_part, "Key", place * floor);
    let q = t.project.clone();
    let linked = t.linked.clone();
    let (axis, start) = (t.axis.clone(), t.start.clone());
    let a = asm_mut(&mut t.project, t.asm);
    elements::with_linked(linked, || elements::hold_key(&q, a, occ, &axis, start))?
        .ok_or("the key is not held")?;
    first_solve(t, occ, 0)?;
    record_and_delete(
        t,
        &before,
        &linked0,
        "design.key",
        &[],
        target.component,
        v0,
        1,
    )
}

/// Spur Gears with Gear 1 = Feature (teeth cut into the picked shaft, a
/// pinion shaft) or Existing (the shaft stands as gear 1): the link from the
/// shaft's own axis Mate (made where it stands) to gear 2 on a coordinate
/// system; turning the shaft turns gear 2 by z1 / z2. The run recorded and
/// deleted whole, the shaft kept.
fn gear_kind(t: &mut Target, feature: bool) -> Result<(), String> {
    use cadcraft3d::assembly::generated;
    let before = t.project.clone();
    let linked0 = (*t.linked).clone();
    let z1 = (t.d.floor() as u32).saturating_sub(2).max(12);
    let pair = GearPair {
        module: 1.0,
        teeth: [z1, 30],
        face: [12.0, 12.0],
        ..GearPair::default()
    };
    let g = pair.geometry()?;
    let (f, _) = frame(t)?;
    let target = generated::cut_target(&t.project, &t.linked, asm_of(&t.project, t.asm), &t.axis)?;
    let v0 = volume(&target.part);
    if feature {
        let mut part = target.part.clone();
        let local = target.world.inverse() * f;
        gear_model::cut_gear_teeth(&mut part, &local, &pair, &g, 0, t.d / 2.0)?;
        if volume(&part) >= v0 - 1.0 {
            return Err("no teeth were cut".into());
        }
        let mut lk = (*t.linked).clone();
        generated::put_part(&mut t.project, &mut lk, target.component, part)?;
        t.linked = Rc::new(lk);
    }
    let linked = t.linked.clone();
    let axis = t.axis.clone();
    let (m1, made) = elements::with_linked(linked.clone(), || {
        elements::existing_axis(&mut t.project, t.asm, &axis, &f)
    })?;
    if !made {
        return Err("the target had no Mate of its axis: one should be made".into());
    }
    let place2 = f * Transform3::new(Vector3::new(g.center_distance, 0.0, 0.0), Vector3::zeros());
    let place2 = elements::mesh_turn(&f, &place2, pair.teeth);
    let gear2 = built(gear_model::gear_part(&pair, &g, 1, 10.0)?);
    let (_, o2) = add_part(t, gear2, "Spur Gear 2", place2);
    let (ua, us) = elements::ucs_seat(&mut t.project, t.asm, &place2)?;
    let q = t.project.clone();
    let a = asm_mut(&mut t.project, t.asm);
    let s2 = elements::with_linked(linked.clone(), || elements::seat(&q, a, o2, ua, us))?;
    let q = t.project.clone();
    let a = asm_mut(&mut t.project, t.asm);
    elements::with_linked(linked.clone(), || {
        elements::gear_link(&q, a, m1, s2.axis, pair.teeth)
    })?;
    first_solve(t, o2, 1)?;
    // The shaft, free to turn on its new Mate, drives gear 2.
    let top = t.top;
    asm_mut(&mut t.project, t.asm)
        .find_mut(top)
        .ok_or("gone")?
        .grounded = false;
    let p2 = asm_of(&t.project, t.asm).find(o2).ok_or("gone")?.transform;
    let q = t.project.clone();
    let a = asm_mut(&mut t.project, t.asm);
    elements::with_linked(linked, || elements::turn_and_follow(&q, a, m1, 0.2))?;
    let p2b = asm_of(&t.project, t.asm).find(o2).ok_or("gone")?.transform;
    let turned = elements::turned_about(&p2, &p2b, &(f * Vector3::z())).abs();
    let want = 0.2 * Real::from(z1) / 30.0;
    if (turned - want).abs() > 1e-4 {
        return Err(format!("gear 2 turned {turned:.5} rad, {want:.5} expected"));
    }
    asm_mut(&mut t.project, t.asm)
        .find_mut(top)
        .ok_or("gone")?
        .grounded = true;
    let command = "design.spur_gear";
    let existing = if feature { Vec::new() } else { vec![t.top] };
    record_and_delete(
        t,
        &before,
        &linked0,
        command,
        &existing,
        target.component,
        v0,
        1,
    )
}

/// V-Belts with pulley 1 = Existing (the target's shaft stands for it),
/// pulley 2 a Component on a coordinate system and pulley 3 Virtual: no
/// part for the existing or the virtual one, the link from the shaft's own
/// axis Mate (made where it stands) to pulley 2 at d1 / d2; turning the
/// shaft turns pulley 2. The run recorded and deleted whole, the shaft kept.
fn existing_pulley(t: &mut Target) -> Result<(), String> {
    use cadcraft3d::assembly::generated;
    let before = t.project.clone();
    let linked0 = (*t.linked).clone();
    let s = belt::v_section("SPZ").ok_or("no SPZ")?;
    let d1 = (t.d + 50.0).max(80.0);
    let member = |center: [Real; 2], size: Real| Member {
        center,
        size,
        flat: false,
        back: false,
        bore: 20.0,
    };
    let drive = Drive {
        kind: DriveKind::VBelt {
            section: s,
            belts: 1,
        },
        members: vec![
            member([0.0, 0.0], d1),
            member([260.0, 0.0], 160.0),
            member([130.0, 220.0], 100.0),
        ],
    };
    drive.path()?;
    let part2 = built(drive.member_part(1)?);
    let band = built(drive.belt_part()?);
    let (f, _) = frame(t)?;
    let target = generated::cut_target(&t.project, &t.linked, asm_of(&t.project, t.asm), &t.axis)?;
    let v0 = volume(&target.part);
    let n0 = asm_of(&t.project, t.asm).occurrences.len();
    let members = vec![
        belt_drive::MemberPart::Existing(t.axis.clone()),
        belt_drive::MemberPart::Part(Box::new(part2)),
        belt_drive::MemberPart::Virtual,
    ];
    let linked = t.linked.clone();
    let p = elements::with_linked(linked.clone(), || {
        belt_drive::place_members(
            &mut t.project,
            t.asm,
            &f,
            &drive,
            members,
            Some(band),
            ("Pulley", "Belt"),
            &[],
            Vec::new(),
        )
    })?;
    if p.pulleys.len() != 1 || p.existing.len() != 1 || p.links.len() != 1 {
        return Err(format!(
            "{} pulleys placed, {} existing, {} links; 1, 1, 1 expected",
            p.pulleys.len(),
            p.existing.len(),
            p.links.len()
        ));
    }
    if p.existing[0].1 != t.top {
        return Err("the existing pulley is not the target".into());
    }
    // The pulley, the belt and the tools part of the seats: nothing for
    // the existing or the virtual member.
    let n1 = asm_of(&t.project, t.asm).occurrences.len();
    if n1 > n0 + 3 {
        return Err(format!("{} occurrences added, at most 3 expected", n1 - n0));
    }
    let o2 = p.pulleys[0];
    first_solve(t, o2, 1)?;
    let m1 = p.existing[0].2;
    let top = t.top;
    asm_mut(&mut t.project, t.asm)
        .find_mut(top)
        .ok_or("gone")?
        .grounded = false;
    let p2 = asm_of(&t.project, t.asm).find(o2).ok_or("gone")?.transform;
    let q = t.project.clone();
    let a = asm_mut(&mut t.project, t.asm);
    elements::with_linked(linked, || elements::turn_and_follow(&q, a, m1, 0.2))?;
    let p2b = asm_of(&t.project, t.asm).find(o2).ok_or("gone")?.transform;
    let turned = elements::turned_about(&p2, &p2b, &(f * Vector3::z())).abs();
    let want = 0.2 * drive.ratio(1).abs() / drive.ratio(0).abs();
    if (turned - want).abs() > 1e-4 {
        return Err(format!(
            "pulley 2 turned {turned:.5} rad, {want:.5} expected"
        ));
    }
    asm_mut(&mut t.project, t.asm)
        .find_mut(top)
        .ok_or("gone")?
        .grounded = true;
    record_and_delete(
        t,
        &before,
        &linked0,
        "design.v_belts",
        &[top],
        target.component,
        v0,
        2,
    )
}

/// Every insertion kind on every shaft target (along Z, inclined, a linked
/// file, inside a subassembly): Parallel Key's shaft groove, Spur Gears as
/// Feature and as Existing, V-Belts with an Existing and a Virtual pulley,
/// each a run recorded and deleted whole.
#[test]
fn feature_and_existing_kinds_on_every_shaft() {
    type Case = fn(&mut Target) -> Result<(), String>;
    let cases: [(&str, Case); 4] = [
        ("Parallel Key, Shaft Groove Create New", key_groove),
        ("Spur Gears, Gear 1 = Feature", |t| gear_kind(t, true)),
        ("Spur Gears, Gear 1 = Existing", |t| gear_kind(t, false)),
        ("V-Belts, Pulley 1 = Existing, 3 = Virtual", existing_pulley),
    ];
    let mut failed = Vec::new();
    for (name, f) in cases {
        for t in targets().iter().filter(|t| t.kind == Kind::Shaft) {
            let mut t = t.clone();
            let r = f(&mut t);
            println!(
                "| {name} | {} | {} |",
                t.name,
                r.as_ref()
                    .map_or_else(|e| format!("FAIL: {e}"), |_| "pass".into())
            );
            if let Err(e) = r {
                failed.push(format!("{name} on {}: {e}", t.name));
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
