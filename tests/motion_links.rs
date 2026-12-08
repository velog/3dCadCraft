//! Motion links made from picks (spec 3.1b §3.4a, the Constrain dialog's Motion,
//! Transitional and Constraint Set tabs): a gear pair, rack and pinion, a cam follower,
//! the relationships Motion adds, two UCS made one.

use std::sync::Arc;

use cadcraft3d::assembly::mechanisms::solve_in;
use cadcraft3d::assembly::motion::LinkKind;
use cadcraft3d::assembly::motion_link::{
    self, LinkSpec, cam_chain, constraint_set, make_motion, make_transitional, transitional_value,
};
use cadcraft3d::assembly::recognize::{coaxial_faces, planar_faces};
use cadcraft3d::assembly::relation::{self, Constraint, ConstraintKind, Geom, GeomRef, OriginItem};
use cadcraft3d::assembly::tree::Linked;
use cadcraft3d::assembly::{PickMesh, flexible};
use cadcraft3d::document::{
    AssemblyDocument, DocRef, DocumentData, DocumentId, Occurrence, Project,
};
use cadcraft3d::kernel::{Real, Transform3, Vector3};
use cadcraft3d::part::primitive::add_primitive;
use cadcraft3d::part::{
    ExtentDirection, ExtrudeFeature, Operation, OriginPlane, PartDocument, PlaneRef,
    PrimitiveFeature, PrimitiveKind, SketchPlacement, UcsDef, WorkDef, WorkFeature,
};
use cadcraft3d::sketch::Point2;

fn xy() -> SketchPlacement {
    SketchPlacement::on_origin_plane(OriginPlane::XY)
}

fn p(x: Real, y: Real) -> Point2 {
    Point2::new(x, y)
}

/// A box from (x0, y0, 0) to (x1, y1, h), with a hole of radius `r` through (0, 0) when
/// `r > 0`.
fn block(x0: Real, y0: Real, x1: Real, y1: Real, h: Real, r: Real) -> PartDocument {
    let mut part = PartDocument::default();
    let f = PrimitiveFeature::extrude(&part, h);
    // The Box primitive takes the rectangle's centre and a corner.
    add_primitive(
        &mut part,
        PrimitiveKind::Box,
        xy(),
        &[p((x0 + x1) / 2.0, (y0 + y1) / 2.0), p(x1, y1)],
        f,
    )
    .unwrap();
    if r > 0.0 {
        let mut e = ExtrudeFeature::new(Vec::new(), h + 2.0);
        e.operation = Operation::Cut;
        e.direction = ExtentDirection::Flipped;
        add_primitive(
            &mut part,
            PrimitiveKind::Cylinder,
            SketchPlacement {
                plane: PlaneRef::Face("Extrusion1:End".into()),
                ..Default::default()
            },
            &[p(0.0, 0.0), p(r, 0.0)],
            PrimitiveFeature::Extrude(e),
        )
        .unwrap();
    }
    part.regenerate().unwrap();
    part
}

/// A round shaft of radius `r` about Z from z = 0 to `h`.
fn shaft(r: Real, h: Real) -> PartDocument {
    let mut part = PartDocument::default();
    let f = PrimitiveFeature::extrude(&part, h);
    add_primitive(
        &mut part,
        PrimitiveKind::Cylinder,
        xy(),
        &[p(0.0, 0.0), p(r, 0.0)],
        f,
    )
    .unwrap();
    part.regenerate().unwrap();
    part
}

struct Built {
    project: Project,
    asm: AssemblyDocument,
    top: DocRef,
}

impl Built {
    fn new(parts: Vec<(&str, PartDocument, [Real; 3], bool)>) -> Self {
        let mut project = Project::new("motion");
        let mut asm = AssemblyDocument::default();
        for (name, part, [x, y, z], grounded) in parts {
            let id = project.add_document(name, DocumentData::Part(part));
            asm.place(
                DocRef::local(id),
                name,
                Transform3::translation(x, y, z),
                grounded,
            );
        }
        let top = DocRef::local(DocumentId::new_random());
        Self { project, asm, top }
    }

    fn id(&self, name: &str) -> u32 {
        self.asm
            .occurrences
            .iter()
            .find(|o| o.name.starts_with(name))
            .map(|o| o.id)
            .unwrap()
    }

    fn part(&self, occ: u32) -> &PartDocument {
        let o = self.asm.find(occ).unwrap();
        match &self.project.document(o.component.document).unwrap().data {
            DocumentData::Part(p) => p,
            _ => panic!("not a part"),
        }
    }

    fn local(&self, r: &GeomRef) -> Result<Geom, String> {
        if let GeomRef::Origin {
            occurrence: relation::ASSEMBLY,
            item,
            ..
        } = r
        {
            return Ok(item.geom());
        }
        let part = self.part(r.occurrence());
        relation::resolve_in(part, r)
    }

    /// The round (cylindrical) face of a component, by its geometry.
    fn round_face(&self, occ: u32) -> GeomRef {
        let part = self.part(occ);
        for (_, f) in part.body.faces() {
            let Some(name) = f.name.clone() else {
                continue;
            };
            let g = GeomRef::Face {
                occurrence: occ,
                sub: Vec::new(),
                name,
                hint: [0.0; 3],
            };
            if matches!(relation::resolve_in(part, &g), Ok(Geom::Cylinder { .. })) {
                return g;
            }
        }
        panic!("no round face");
    }

    /// The planar face of a component whose outward normal is `n` (assembly coordinates).
    fn plane_face(&self, occ: u32, n: Vector3) -> GeomRef {
        let part = self.part(occ);
        let t = self.asm.find(occ).unwrap().transform;
        for (_, f) in part.body.faces() {
            let Some(name) = f.name.clone() else {
                continue;
            };
            let g = GeomRef::Face {
                occurrence: occ,
                sub: Vec::new(),
                name,
                hint: [0.0; 3],
            };
            if let Ok(Geom::Plane { n: m, .. }) = relation::resolve_in(part, &g)
                && ((t.rotation * m) - n).norm() < 1e-6
            {
                return g;
            }
        }
        panic!("no face along {n}");
    }

    /// Makes a Transitional link, the cam's chain from its part (`cam_chain`).
    fn transitional(&self, a: &mut AssemblyDocument, spec: &LinkSpec) -> motion_link::Made {
        let local = |r: &GeomRef| self.local(r);
        let chain = |g: &GeomRef| match g {
            GeomRef::Face { name, .. } => cam_chain(self.part(g.occurrence()), name),
            _ => Vec::new(),
        };
        make_transitional(a, &local, &chain, spec, None).unwrap()
    }

    fn origin(&self, occ: u32, item: OriginItem) -> GeomRef {
        GeomRef::Origin {
            occurrence: occ,
            sub: Vec::new(),
            item,
        }
    }

    fn solve(&mut self) {
        let s = solve_in(&self.project, &self.asm, None);
        assert!(s.converged, "residual {}", s.residual);
        flexible::apply(&s, &mut self.asm);
    }

    fn partner(
        &self,
    ) -> impl Fn(&AssemblyDocument, u32, &motion_link::Axis) -> Vec<(u32, GeomRef)> + '_ {
        let linked = Linked::new();
        move |a: &AssemblyDocument, occ: u32, ax: &motion_link::Axis| {
            coaxial_faces(&self.project, &linked, self.top, a, occ, (ax.p, ax.d), 0.01)
        }
    }

    fn make(&mut self, kind: LinkKind, spec: &LinkSpec) -> Result<motion_link::Made, String> {
        let mut a = self.asm.clone();
        let made = {
            let local = |r: &GeomRef| self.local(r);
            let partner = self.partner();
            let planes = planar_faces(&self.project, &Linked::new(), self.top, &self.asm);
            make_motion(&mut a, &local, &partner, &planes, kind, spec, None, 0.01)
        }?;
        self.asm = a;
        Ok(made)
    }

    /// Holds relationship `id` at `v`, solves, then lets the links follow.
    fn drive(&mut self, id: u32, v: Real) {
        let c = self.asm.constraint_mut(id).unwrap();
        c.locked = true;
        c.value = v;
        self.solve();
        self.follow();
    }

    fn follow(&mut self) {
        let mut a = self.asm.clone();
        {
            let local = |r: &GeomRef| self.local(r);
            let project = &self.project;
            let mut solve = |x: &mut AssemblyDocument| {
                let s = solve_in(project, x, None);
                assert!(s.converged, "residual {}", s.residual);
                flexible::apply(&s, x);
            };
            let meshes: Vec<(u32, Arc<PickMesh>)> = self
                .asm
                .occurrences
                .iter()
                .map(|o| (o.id, Arc::new(PickMesh::of(self.part(o.id)))))
                .collect();
            let mesh = |o: &Occurrence| meshes.iter().find(|m| m.0 == o.id).map(|m| m.1.clone());
            let faces = |g: &GeomRef, names: &[String]| {
                Some(Arc::new(PickMesh::of_faces(
                    self.part(g.occurrence()),
                    names,
                )))
            };
            let trans =
                |x: &AssemblyDocument, l: &_| transitional_value(x, &local, &mesh, &faces, l);
            motion_link::follow(&mut a, &local, &mut solve, &trans, None);
        }
        self.asm = a;
    }

    /// A component's turn about world Z (degrees).
    fn turn(&self, occ: u32) -> Real {
        let t = self.asm.find(occ).unwrap().transform;
        let x = t.rotation * Vector3::x();
        x.y.atan2(x.x).to_degrees()
    }

    fn x(&self, occ: u32) -> Real {
        self.asm.find(occ).unwrap().transform.translation.vector.x
    }
}

/// Two bearing blocks (grounded) and two shafts on Rotational joints about Z, 40 apart:
/// the first shaft Ø20, the second Ø10.
fn gear_pair(joints: bool) -> (Built, [u32; 2]) {
    let mut b = Built::new(vec![
        (
            "BlockA",
            block(-15.0, -15.0, 15.0, 15.0, 10.0, 10.0),
            [0.0; 3],
            true,
        ),
        (
            "BlockB",
            block(-15.0, -15.0, 15.0, 15.0, 10.0, 5.0),
            [40.0, 0.0, 0.0],
            true,
        ),
        ("Big", shaft(10.0, 30.0), [0.0, 0.0, -5.0], false),
        ("Small", shaft(5.0, 30.0), [40.0, 0.0, -5.0], false),
    ]);
    let mut ids = [0; 2];
    if joints {
        for (k, (holder, s)) in [("BlockA", "Big"), ("BlockB", "Small")]
            .into_iter()
            .enumerate()
        {
            let (h, s) = (b.id(holder), b.id(s));
            let mut c = Constraint::new(
                ConstraintKind::Rotational,
                b.origin(h, OriginItem::ZAxis),
                b.origin(s, OriginItem::ZAxis),
            );
            c.aligned = true;
            ids[k] = b.asm.add_constraint(c);
        }
        b.solve();
    }
    (b, ids)
}

#[test]
fn a_gear_pair_turns_the_second_shaft_at_the_ratio() {
    for reverse in [false, true] {
        let (mut b, joints) = gear_pair(true);
        let (big, small) = (b.id("Big"), b.id("Small"));
        let spec = LinkSpec::new(b.round_face(big), b.round_face(small), 2.0, reverse);
        let made = b.make(LinkKind::Rotation, &spec).unwrap();
        assert!(
            made.added.is_empty(),
            "the joints measure both turns: {made:?}"
        );
        let l = &b.asm.motion.links[0];
        assert_eq!((l.driver, l.driven), (joints[0], joints[1]));
        assert_eq!(l.spec.as_ref(), Some(&spec));
        let (t0, s0) = (b.turn(big), b.turn(small));
        b.drive(joints[0], 30f64.to_radians());
        let (t1, s1) = (b.turn(big) - t0, b.turn(small) - s0);
        assert!((t1.abs() - 30.0).abs() < 1e-6, "{t1}");
        let want = if reverse { -2.0 * t1 } else { 2.0 * t1 };
        assert!(
            (s1 - want).abs() < 1e-5,
            "reverse {reverse}: {t1}° gave {s1}°, not {want}°"
        );
    }
}

#[test]
fn the_default_ratio_is_the_first_radius_over_the_second() {
    let (b, _) = gear_pair(true);
    let axis = |occ: u32| {
        let g = b.local(&b.round_face(occ)).unwrap();
        motion_link::axis_of(&g).unwrap()
    };
    let (big, small) = (axis(b.id("Big")), axis(b.id("Small")));
    let r = motion_link::default_ratio(LinkKind::Rotation, Some(&big), Some(&small));
    assert!((r - 2.0).abs() < 1e-9, "{r}");
    let d = motion_link::default_ratio(LinkKind::RotationTranslation, Some(&small), None);
    assert!((d - std::f64::consts::TAU * 5.0).abs() < 1e-9, "{d}");
}

#[test]
fn a_shaft_nothing_holds_about_its_axis_gets_a_mate_in_its_bore() {
    let (mut b, _) = gear_pair(false);
    let (big, small) = (b.id("Big"), b.id("Small"));
    let spec = LinkSpec::new(b.round_face(big), b.round_face(small), 2.0, true);
    let before = b.asm.constraints.len();
    let made = b.make(LinkKind::Rotation, &spec).unwrap();
    assert_eq!(made.added.len(), 2, "{made:?}");
    assert_eq!(b.asm.constraints.len(), before + 2);
    assert!(
        b.asm
            .constraints
            .iter()
            .all(|c| c.kind == ConstraintKind::Mate),
        "{:?}",
        b.asm.constraints
    );
    // The added Mates hold the shafts in their blocks' bores: nothing moves.
    let (x0, x1) = (b.x(big), b.x(small));
    b.solve();
    assert!((b.x(big) - x0).abs() < 1e-6 && (b.x(small) - x1).abs() < 1e-6);
    let driver = b.asm.motion.links[0].driver;
    let (t0, s0) = (b.turn(big), b.turn(small));
    b.drive(driver, 20f64.to_radians());
    let (t1, s1) = (b.turn(big) - t0, b.turn(small) - s0);
    assert!((t1.abs() - 20.0).abs() < 1e-5, "{t1}");
    assert!((s1 + 2.0 * t1).abs() < 1e-4, "{t1}° gave {s1}°");
}

#[test]
fn a_grounded_side_or_a_missing_slide_is_refused_and_changes_nothing() {
    let (mut b, _) = gear_pair(true);
    let (block, small) = (b.id("BlockA"), b.id("Small"));
    let before = b.asm.clone();
    let spec = LinkSpec::new(b.round_face(block), b.round_face(small), 1.0, false);
    let e = b.make(LinkKind::Rotation, &spec).unwrap_err();
    assert!(e.contains("grounded"), "{e}");
    // Rotation–Translation onto a shaft nothing lets slide.
    let spec = LinkSpec::new(
        b.round_face(b.id("Big")),
        b.origin(small, OriginItem::XAxis),
        10.0,
        false,
    );
    let e = b.make(LinkKind::RotationTranslation, &spec).unwrap_err();
    assert!(e.contains("slide"), "{e}");
    assert_eq!(b.asm.constraints, before.constraints);
    assert!(b.asm.motion.links.is_empty());
}

#[test]
fn rack_and_pinion_slides_the_distance_per_turn() {
    for reverse in [false, true] {
        let mut b = Built::new(vec![
            (
                "Base",
                block(-15.0, -15.0, 15.0, 15.0, 10.0, 5.0),
                [0.0; 3],
                true,
            ),
            ("Pinion", shaft(5.0, 30.0), [0.0, 0.0, -5.0], false),
            (
                "Rack",
                block(-20.0, 0.0, 20.0, 4.0, 4.0, 0.0),
                [0.0, 5.0, 20.0],
                false,
            ),
        ]);
        let (base, pinion, rack) = (b.id("Base"), b.id("Pinion"), b.id("Rack"));
        let mut c = Constraint::new(
            ConstraintKind::Rotational,
            b.origin(base, OriginItem::ZAxis),
            b.origin(pinion, OriginItem::ZAxis),
        );
        c.aligned = true;
        let turn = b.asm.add_constraint(c);
        // The rack slides along X at y = 5, z = 20.
        let mut s = Constraint::new(
            ConstraintKind::Slider,
            b.origin(base, OriginItem::XAxis),
            b.origin(rack, OriginItem::XAxis),
        );
        s.aligned = true;
        b.asm.add_constraint(s);
        b.asm.find_mut(rack).unwrap().transform = Transform3::translation(0.0, 0.0, 0.0);
        b.solve();
        let spec = LinkSpec::new(
            b.round_face(pinion),
            b.origin(rack, OriginItem::XAxis),
            std::f64::consts::TAU * 5.0,
            reverse,
        );
        b.make(LinkKind::RotationTranslation, &spec).unwrap();
        let (t0, x0) = (b.turn(pinion), b.x(rack));
        b.drive(turn, 90f64.to_radians());
        let (t1, dx) = (b.turn(pinion) - t0, b.x(rack) - x0);
        assert!((t1.abs() - 90.0).abs() < 1e-5, "{t1}");
        // A quarter turn of a Ø10 pinion: a quarter of its circumference.
        let quarter = std::f64::consts::TAU * 5.0 / 4.0;
        assert!((dx.abs() - quarter).abs() < 1e-4, "{dx} mm for {t1}°");
        // Forward / Reverse: the other way.
        let forward = dx * t1.signum();
        assert_eq!(forward > 0.0, !reverse, "reverse {reverse}: {dx} for {t1}");
    }
}

#[test]
fn a_cam_follower_stays_in_contact() {
    // A follower block slides along X on a Slider joint; the cam block, 50 along X, slides on
    // its own. The follower keeps touching the cam wherever the cam goes.
    let mut b = Built::new(vec![
        (
            "Base",
            block(-5.0, -5.0, 5.0, 5.0, 2.0, 0.0),
            [0.0, 0.0, -10.0],
            true,
        ),
        (
            "Follower",
            block(-5.0, -5.0, 5.0, 5.0, 10.0, 0.0),
            [0.0; 3],
            false,
        ),
        (
            "Cam",
            block(-5.0, -5.0, 5.0, 5.0, 10.0, 0.0),
            [50.0, 0.0, 0.0],
            false,
        ),
    ]);
    let (base, follower, cam) = (b.id("Base"), b.id("Follower"), b.id("Cam"));
    let mut ids = Vec::new();
    for occ in [follower, cam] {
        let mut s = Constraint::new(
            ConstraintKind::Slider,
            b.origin(base, OriginItem::XAxis),
            b.origin(occ, OriginItem::XAxis),
        );
        s.aligned = true;
        ids.push(b.asm.add_constraint(s));
    }
    // Lift both off the base's axis the way they stand (the Slider holds them on its line).
    for o in [follower, cam] {
        let t = b.asm.find(o).unwrap().transform.translation.vector;
        b.asm.find_mut(o).unwrap().transform = Transform3::translation(t.x, 0.0, 0.0);
    }
    b.solve();
    // The follower's side facing the cam, the cam's side facing the follower.
    let spec = LinkSpec::new(
        b.plane_face(follower, Vector3::x()),
        b.plane_face(cam, -Vector3::x()),
        0.0,
        false,
    );
    {
        let mut a = b.asm.clone();
        let made = b.transitional(&mut a, &spec);
        let l = a.motion.links.iter().find(|l| l.id == made.link).unwrap();
        assert_eq!((l.cam, l.driven), (Some(cam), ids[0]));
        b.asm = a;
    }
    b.follow();
    // Touching: the follower's +X side (x + 5) on the cam's -X side (x − 5).
    let gap = (b.x(cam) - 5.0) - (b.x(follower) + 5.0);
    assert!(
        gap.abs() < 0.05,
        "gap {gap}: follower at {}, cam at {}",
        b.x(follower),
        b.x(cam)
    );
    // The cam moves on: the follower follows it.
    b.drive(ids[1], 70.0);
    let gap = (b.x(cam) - 5.0) - (b.x(follower) + 5.0);
    assert!((b.x(cam) - 70.0).abs() < 1e-6, "{}", b.x(cam));
    assert!(gap.abs() < 0.05, "gap {gap} after the cam moved");
}

#[test]
fn a_constraint_set_makes_two_ucs_one() {
    let ucs = |mut part: PartDocument, at: [Real; 3], angle: Real| {
        let w = WorkFeature::new(WorkDef::Ucs(UcsDef::Offsets {
            x: at[0],
            y: at[1],
            z: at[2],
            rx: 0.0,
            ry: 0.0,
            rz: angle,
        }));
        part.add_work(w).unwrap();
        part.regenerate().unwrap();
        part
    };
    let mut b = Built::new(vec![
        (
            "A",
            ucs(
                block(0.0, 0.0, 10.0, 10.0, 10.0, 0.0),
                [10.0, 0.0, 10.0],
                0.0,
            ),
            [0.0; 3],
            true,
        ),
        (
            "B",
            ucs(block(0.0, 0.0, 6.0, 6.0, 6.0, 0.0), [0.0, 0.0, 0.0], 0.7),
            [40.0, 5.0, 3.0],
            false,
        ),
    ]);
    let (a, bb) = (b.id("A"), b.id("B"));
    let ids = constraint_set(&mut b.asm, (a, &[], "UCS1"), (bb, &[], "UCS1")).unwrap();
    assert_eq!(ids.len(), 3);
    b.solve();
    // B's UCS (its origin, turned 0.7 about Z) now stands on A's (at (10, 0, 10), unturned).
    let t = b.asm.find(bb).unwrap().transform;
    let o = t * cadcraft3d::kernel::Point3::origin();
    let turned = nalgebra::UnitQuaternion::from_axis_angle(&Vector3::z_axis(), 0.7);
    let x = t.rotation * (turned * Vector3::x());
    assert!(
        (o - cadcraft3d::kernel::Point3::new(10.0, 0.0, 10.0)).norm() < 1e-5,
        "{o}"
    );
    assert!((x - Vector3::x()).norm() < 1e-5, "{x}");
}

/// A cam whose chain the follower rides: a round disc (r 10, z 0..10) with a wide block on
/// top (60 × 60, z 10..20) that is not tangent to it. The follower slides along X towards
/// the disc; the block stands 20 nearer, but only the picked face and the faces tangent to
/// it are the cam (Inventor's transitional faces).
#[test]
fn a_follower_rides_the_cams_face_chain_only() {
    let mut cam_part = shaft(10.0, 10.0);
    let top = PrimitiveFeature::extrude(&cam_part, 10.0);
    add_primitive(
        &mut cam_part,
        PrimitiveKind::Box,
        SketchPlacement {
            plane: PlaneRef::Face("Extrusion1:End".into()),
            ..Default::default()
        },
        &[p(0.0, 0.0), p(30.0, 30.0)],
        top,
    )
    .unwrap();
    cam_part.regenerate().unwrap();
    let mut b = Built::new(vec![
        (
            "Base",
            block(-5.0, -5.0, 5.0, 5.0, 2.0, 0.0),
            [0.0, 0.0, -5.0],
            true,
        ),
        (
            // z −5..15 on the base's axis: beside the disc and the block.
            "Follower",
            block(-5.0, -5.0, 5.0, 5.0, 20.0, 0.0),
            [-60.0, 0.0, -5.0],
            false,
        ),
        ("Cam", cam_part, [0.0; 3], true),
    ]);
    let (base, follower, cam) = (b.id("Base"), b.id("Follower"), b.id("Cam"));
    let mut s = Constraint::new(
        ConstraintKind::Slider,
        b.origin(base, OriginItem::XAxis),
        b.origin(follower, OriginItem::XAxis),
    );
    s.aligned = true;
    let slide = b.asm.add_constraint(s);
    b.solve();
    let round = b.round_face(cam);
    let spec = LinkSpec::new(
        b.plane_face(follower, Vector3::x()),
        round.clone(),
        0.0,
        false,
    );
    let mut a = b.asm.clone();
    let made = b.transitional(&mut a, &spec);
    let l = a.motion.links.iter().find(|l| l.id == made.link).unwrap();
    assert_eq!(l.driven, slide);
    let chain = &l.spec.as_ref().unwrap().chain;
    let GeomRef::Face { name, .. } = &round else {
        panic!("a face");
    };
    assert_eq!(chain.first(), Some(name), "the picked face first");
    // Only round faces: the disc's wall, never the block on top or the end faces.
    for n in chain {
        let g = GeomRef::Face {
            occurrence: cam,
            sub: Vec::new(),
            name: n.clone(),
            hint: [0.0; 3],
        };
        assert!(
            matches!(b.local(&g), Ok(Geom::Cylinder { .. })),
            "{n} in the chain {chain:?}"
        );
    }
    b.asm = a;
    b.follow();
    // The follower's +X face (x + 5) on the disc's wall (x = −10), not on the block (−30).
    let x = b.x(follower);
    assert!((x + 15.0).abs() < 0.05, "follower at {x}");
    // A link saved before the chain (none stored) still rides the whole cam component.
    for l in &mut b.asm.motion.links {
        if let Some(s) = l.spec.as_mut() {
            s.chain.clear();
        }
    }
    b.follow();
    let x = b.x(follower);
    assert!((x + 35.0).abs() < 0.05, "old link: follower at {x}");
}

/// Rack and pinion with a rack nothing holds: Rotation–Translation ties it to the grounded
/// base (its end face measures the slide, two side faces keep it on its line) and it slides
/// the distance per turn, nothing else moving.
#[test]
fn a_free_rack_gets_what_it_needs_to_slide() {
    let mut b = Built::new(vec![
        (
            "Base",
            block(-15.0, -15.0, 15.0, 15.0, 10.0, 5.0),
            [0.0; 3],
            true,
        ),
        ("Pinion", shaft(5.0, 30.0), [0.0, 0.0, -5.0], false),
        (
            "Rack",
            block(-20.0, 0.0, 20.0, 4.0, 4.0, 0.0),
            [0.0, 5.0, 20.0],
            false,
        ),
    ]);
    let (base, pinion, rack) = (b.id("Base"), b.id("Pinion"), b.id("Rack"));
    let mut c = Constraint::new(
        ConstraintKind::Rotational,
        b.origin(base, OriginItem::ZAxis),
        b.origin(pinion, OriginItem::ZAxis),
    );
    c.aligned = true;
    let turn = b.asm.add_constraint(c);
    b.solve();
    let start = b.asm.find(rack).unwrap().transform;
    let n0 = b.asm.constraints.len();
    let spec = LinkSpec::new(
        b.round_face(pinion),
        b.origin(rack, OriginItem::XAxis),
        std::f64::consts::TAU * 5.0,
        false,
    );
    let made = b.make(LinkKind::RotationTranslation, &spec).unwrap();
    assert_eq!(made.added.len(), 3, "{:?}", made.added);
    assert_eq!(b.asm.constraints.len(), n0 + 3);
    assert!(made.added[0].contains("slides from"), "{:?}", made.added);
    // Nothing moved by adding them.
    b.solve();
    let t = b.asm.find(rack).unwrap().transform;
    assert!((t.translation.vector - start.translation.vector).norm() < 1e-6);
    let (t0, x0) = (b.turn(pinion), b.x(rack));
    b.drive(turn, 90f64.to_radians());
    let (t1, dx) = (b.turn(pinion) - t0, b.x(rack) - x0);
    assert!((t1.abs() - 90.0).abs() < 1e-5, "{t1}");
    let quarter = std::f64::consts::TAU * 5.0 / 4.0;
    assert!((dx.abs() - quarter).abs() < 1e-4, "{dx} mm for {t1}°");
    assert!(dx * t1.signum() > 0.0, "Forward: {dx} for {t1}");
    // Only along its line: no drift sideways, no turn.
    let t = b.asm.find(rack).unwrap().transform;
    let v = t.translation.vector - start.translation.vector;
    assert!(v.y.abs() < 1e-6 && v.z.abs() < 1e-6, "{v}");
    assert!(t.rotation.angle_to(&start.rotation) < 1e-6);
}

/// A rack the user already holds (a Flush of its XY plane, Inventor's way) gets only the
/// relationship that measures its slide.
#[test]
fn a_held_rack_gets_only_the_measure_of_its_slide() {
    let mut b = Built::new(vec![
        (
            "Base",
            block(-15.0, -15.0, 15.0, 15.0, 10.0, 5.0),
            [0.0; 3],
            true,
        ),
        ("Pinion", shaft(5.0, 30.0), [0.0, 0.0, -5.0], false),
        (
            "Rack",
            block(-20.0, 0.0, 20.0, 4.0, 4.0, 0.0),
            [0.0, 5.0, 20.0],
            false,
        ),
    ]);
    let (base, pinion, rack) = (b.id("Base"), b.id("Pinion"), b.id("Rack"));
    let mut c = Constraint::new(
        ConstraintKind::Rotational,
        b.origin(base, OriginItem::ZAxis),
        b.origin(pinion, OriginItem::ZAxis),
    );
    c.aligned = true;
    let turn = b.asm.add_constraint(c);
    let mut f = Constraint::new(
        ConstraintKind::Flush,
        b.origin(base, OriginItem::XyPlane),
        b.origin(rack, OriginItem::XyPlane),
    );
    f.value = 20.0;
    b.asm.add_constraint(f);
    b.solve();
    let z0 = b.asm.find(rack).unwrap().transform.translation.vector.z;
    assert!((z0 - 20.0).abs() < 1e-6, "{z0}");
    let spec = LinkSpec::new(
        b.round_face(pinion),
        b.origin(rack, OriginItem::XAxis),
        std::f64::consts::TAU * 5.0,
        true,
    );
    let made = b.make(LinkKind::RotationTranslation, &spec).unwrap();
    assert_eq!(made.added.len(), 1, "{:?}", made.added);
    let (t0, x0) = (b.turn(pinion), b.x(rack));
    b.drive(turn, 90f64.to_radians());
    let (t1, dx) = (b.turn(pinion) - t0, b.x(rack) - x0);
    let quarter = std::f64::consts::TAU * 5.0 / 4.0;
    assert!((dx.abs() - quarter).abs() < 1e-4, "{dx} mm for {t1}°");
    assert!(dx * t1.signum() < 0.0, "Reverse: {dx} for {t1}");
}
