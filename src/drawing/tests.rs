use std::sync::Arc;

use super::hlr::{part_model, view_lines};
use super::sheet::{Prim, format_prims};
use super::*;
use crate::document::{DocumentData, DocumentId, Project};
use crate::part::{OriginPlane, PartDocument, PrimitiveFeature, PrimitiveKind, SketchPlacement};
use crate::sketch::Point2;

fn model() -> DocRef {
    DocRef::local(DocumentId::new_random())
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} vs {b}");
}

fn vclose(a: Vector3, b: Vector3, what: &str) {
    assert!((a - b).norm() < 1e-9, "{what}: {a:?} vs {b:?}");
}

/// Sheet sizes: ISO 216 and ANSI, both orientations.
#[test]
fn sheet_sizes() {
    assert_eq!(SheetSize::A3.dims(Orientation::Landscape), (420.0, 297.0));
    assert_eq!(SheetSize::A3.dims(Orientation::Portrait), (297.0, 420.0));
    assert_eq!(SheetSize::A0.dims(Orientation::Landscape), (1189.0, 841.0));
    let (w, h) = SheetSize::AnsiB.dims(Orientation::Landscape);
    close(w, 431.8, 1e-9, "ANSI B width");
    close(h, 279.4, 1e-9, "ANSI B height");
    let c = SheetSize::Custom {
        width: 100.0,
        height: 300.0,
    };
    assert_eq!(c.dims(Orientation::Landscape), (300.0, 100.0));
    // Every named size is landscape and ISO halves keep √2.
    for s in SheetSize::NAMED {
        let (w, h) = s.landscape();
        assert!(w > h, "{s:?}");
    }
    for s in [
        SheetSize::A4,
        SheetSize::A3,
        SheetSize::A2,
        SheetSize::A1,
        SheetSize::A0,
    ] {
        let (w, h) = s.landscape();
        close(w / h, 2f64.sqrt(), 0.01, "ISO ratio");
    }
}

/// Standard frames are right-handed, unit and look the right way.
#[test]
fn standard_frames() {
    for o in ViewOrientation::ALL {
        let f = o.frame();
        close(f.right.norm(), 1.0, 1e-12, "unit");
        close(f.up.norm(), 1.0, 1e-12, "unit");
        vclose(f.right.cross(&f.up), f.toward, o.label());
    }
    let f = ViewOrientation::Front.frame();
    vclose(f.right, Vector3::x(), "front right");
    vclose(f.up, Vector3::z(), "front up");
    let t = ViewOrientation::Top.frame();
    vclose(t.right, Vector3::x(), "top right");
    vclose(t.up, Vector3::y(), "top up");
}

/// Projected frames follow the projection type: third angle puts the view
/// of the right side on the right, first angle the view of the left side.
#[test]
fn projected_frames() {
    let front = ViewOrientation::Front.frame();
    let third = |d| front.projected(d, Projection::ThirdAngle);
    let first = |d| front.projected(d, Projection::FirstAngle);
    vclose(
        third(ProjectDir::Right).toward,
        Vector3::x(),
        "3rd right = right side",
    );
    vclose(third(ProjectDir::Up).toward, Vector3::z(), "3rd up = top");
    vclose(
        third(ProjectDir::Up).up,
        Vector3::y(),
        "top view: back is up",
    );
    vclose(
        first(ProjectDir::Right).toward,
        -Vector3::x(),
        "1st right = left side",
    );
    vclose(
        first(ProjectDir::Down).toward,
        Vector3::z(),
        "1st below = top",
    );
    // A view from the top is the same picture wherever it is placed.
    vclose(first(ProjectDir::Down).up, Vector3::y(), "1st top view up");
    vclose(
        third(ProjectDir::Up).right,
        first(ProjectDir::Down).right,
        "same top view",
    );
    for d in [ProjectDir::Left, ProjectDir::Down, ProjectDir::Iso(1, 1)] {
        let f = third(d);
        vclose(f.right.cross(&f.up), f.toward, "right-handed");
    }
    assert_eq!(ProjectDir::from_offset(100.0, 5.0), Some(ProjectDir::Right));
    assert_eq!(ProjectDir::from_offset(-3.0, -80.0), Some(ProjectDir::Down));
    assert_eq!(
        ProjectDir::from_offset(50.0, 60.0),
        Some(ProjectDir::Iso(1, 1))
    );
    assert_eq!(ProjectDir::from_offset(0.0, 0.0), None);
}

/// Views: ids, identifiers, alignment of projected views, inherited scale,
/// moving a parent moves aligned children, delete takes dependents.
#[test]
fn views_place_move_delete() {
    let mut d = DrawingDocument::default();
    assert_eq!(d.standard.projection, Projection::FirstAngle, "ISO default");
    let m = model();
    let b = d
        .add_base_view(
            m,
            ViewOrientation::Front,
            [150.0, 180.0],
            0.5,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let r = d.add_projected_view(b, [300.0, 170.0]).unwrap();
    let t = d.add_projected_view(b, [160.0, 60.0]).unwrap();
    let iso = d.add_projected_view(b, [300.0, 60.0]).unwrap();
    let sheet = d.sheet().unwrap().clone();
    assert_eq!(
        sheet.view(r).unwrap().position,
        [300.0, 180.0],
        "aligned row"
    );
    assert_eq!(
        sheet.view(t).unwrap().position,
        [150.0, 60.0],
        "aligned column"
    );
    assert_eq!(
        sheet.view(iso).unwrap().position,
        [300.0, 60.0],
        "iso is free"
    );
    assert_eq!(sheet.view(r).unwrap().identifier, "VIEW2");
    assert_eq!(d.effective(&sheet, r).unwrap().0, 0.5, "scale from base");
    assert_eq!(d.model_of(&sheet, iso), Some(m));
    // Moving the base drags its aligned children along.
    assert!(d.move_view(b, [170.0, 200.0]));
    let s = d.sheet().unwrap();
    assert_eq!(s.view(r).unwrap().position[1], 200.0);
    assert_eq!(s.view(t).unwrap().position[0], 170.0);
    // A projected view slides only along its axis.
    d.move_view(r, [320.0, 10.0]);
    assert_eq!(d.sheet().unwrap().view(r).unwrap().position, [320.0, 200.0]);
    // Alt: the base alone; its children stay, a plain move aligns again.
    assert!(d.move_view_alone(b, [180.0, 210.0]));
    let s = d.sheet().unwrap();
    assert_eq!(s.view(b).unwrap().position, [180.0, 210.0]);
    assert_eq!(s.view(r).unwrap().position, [320.0, 200.0]);
    assert_eq!(s.view(t).unwrap().position[0], 170.0);
    assert!(d.move_view_alone(r, [330.0, 150.0]), "off its row");
    assert_eq!(d.sheet().unwrap().view(r).unwrap().position, [330.0, 150.0]);
    d.move_view(r, [330.0, 150.0]);
    assert_eq!(d.sheet().unwrap().view(r).unwrap().position[1], 210.0);
    d.move_view(b, [170.0, 200.0]);
    // Scale of the base reaches the children.
    d.sheet_mut().unwrap().view_mut(b).unwrap().scale = 2.0;
    let s = d.sheet().unwrap().clone();
    assert_eq!(d.effective(&s, t).unwrap().0, 2.0);
    // Delete the base: every child goes with it; ids are not reused.
    let mut gone = d.delete_view(b);
    gone.sort();
    assert_eq!(gone, vec![b, r, t, iso]);
    assert!(d.sheet().unwrap().views.is_empty());
    let again = d
        .add_base_view(m, ViewOrientation::Top, [0.0, 0.0], 1.0, ViewStyle::Shaded)
        .unwrap();
    assert!(again > iso);
    assert!(d.delete_view(999).is_empty());
}

/// Sheets: New Sheet names, delete keeps one, numbering skips excluded.
#[test]
fn sheets() {
    let mut d = DrawingDocument::new(DrawingStandard::of(StandardKind::Ansi));
    assert_eq!(d.standard.projection, Projection::ThirdAngle);
    assert_eq!(d.sheets[0].size, SheetSize::AnsiB);
    assert_eq!(d.new_sheet(), 1);
    assert_eq!(d.sheets[1].name, "Sheet:2");
    d.new_sheet();
    d.sheets[1].exclude_from_count = true;
    assert_eq!(d.sheet_number(2), (2, 2));
    assert_eq!(d.sheet_number(1), (0, 2));
    assert!(d.delete_sheet(0));
    assert_eq!(d.active_sheet, 1);
    assert!(d.delete_sheet(0));
    assert!(!d.delete_sheet(0), "the last sheet stays");
    assert_eq!(d.new_sheet(), 1);
    assert_eq!(d.sheets[1].name, "Sheet:1");
}

/// Save / load round trip inside a project, references and Pack remap.
#[test]
fn round_trip_and_references() {
    let mut p = Project::new("P");
    let part = p.add_document("Part1", DocumentData::Part(PartDocument::default()));
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            DocRef::local(part),
            ViewOrientation::IsoTopRight,
            [100.0, 100.0],
            1.0,
            ViewStyle::HiddenShown,
        )
        .unwrap();
    d.add_projected_view(b, [100.0, 30.0]).unwrap();
    let id = p.add_document("Drawing1", DocumentData::Drawing(d.clone()));
    p.validate().unwrap();
    let doc = p.document(id).unwrap();
    assert_eq!(doc.data.kind(), crate::document::DocumentKind::Drawing);
    assert_eq!(doc.data.references(), vec![DocRef::local(part)]);
    let json = serde_json::to_string(&doc.data).unwrap();
    let back: DocumentData = serde_json::from_str(&json).unwrap();
    let DocumentData::Drawing(e) = back else {
        panic!("not a drawing");
    };
    assert_eq!(e.sheets[0].views, d.sheets[0].views);
    assert_eq!(e.standard, d.standard);
    assert_eq!(
        serde_json::to_string(&DocumentData::Drawing(e)).unwrap(),
        json
    );
}

/// The border and title block: frame inside the sheet, fields filled.
#[test]
fn sheet_format() {
    let d = DrawingDocument::default();
    let prims = format_prims(&d, 0, &|f| match f {
        TitleField::Title => "BRACKET".into(),
        TitleField::PartNumber => "P-100".into(),
        _ => String::new(),
    });
    let texts: Vec<&str> = prims
        .iter()
        .filter_map(|p| match p {
            Prim::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    for want in [
        "BRACKET",
        "P-100",
        "Designed by",
        "Scale",
        "Sheet",
        "1 / 1",
        "A",
        "1",
        "6",
    ] {
        assert!(texts.contains(&want), "{want} in {texts:?}");
    }
    let (w, h) = d.sheets[0].dims();
    for p in &prims {
        if let Prim::Line { a, b, .. } = p {
            for q in [a, b] {
                assert!(q[0] >= -1e-9 && q[0] <= w + 1e-9 && q[1] >= -1e-9 && q[1] <= h + 1e-9);
            }
        }
    }
    assert_eq!(scale_text(0.5), "1 : 2");
    assert_eq!(scale_text(2.0), "2 : 1");
    assert_eq!(scale_text(1.0), "1 : 1");
    assert_eq!(fit_scale((200.0, 100.0), (420.0, 297.0), 0.4), 0.5);
}

fn primitive(kind: PrimitiveKind, c: Point2, q: Point2, h: f64) -> PartDocument {
    let mut part = PartDocument::default();
    let f = PrimitiveFeature::extrude(&part, h);
    crate::part::primitive::add_primitive(
        &mut part,
        kind,
        SketchPlacement::on_origin_plane(OriginPlane::XY),
        &[c, q],
        f,
    )
    .unwrap();
    part
}

fn length(lines: &[Vec<[f64; 2]>]) -> f64 {
    lines
        .iter()
        .flat_map(|l| l.windows(2))
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum()
}

/// A 40 × 20 × 10 box: the front view is its 40 × 10 outline with nothing
/// hidden; the iso view hides the three back edges (30 + 10 + 20 long).
#[test]
fn hlr_box() {
    let part = primitive(
        PrimitiveKind::Box,
        Point2::new(0.0, 0.0),
        Point2::new(20.0, 10.0),
        10.0,
    );
    let meshes = part_model(&part);
    let front = view_lines(&meshes, &ViewOrientation::Front.frame());
    let (w, h) = front.size();
    close(w, 40.0, 1e-6, "front width");
    close(h, 10.0, 1e-6, "front height");
    close(length(&front.hidden), 0.0, 1e-6, "front: nothing hidden");
    // The outline (each edge seen twice: front and back edges coincide).
    assert!(length(&front.visible) >= 2.0 * (40.0 + 10.0) - 1e-6);
    let iso = view_lines(&meshes, &ViewOrientation::IsoTopRight.frame());
    // Hidden: the three edges at the back lower corner, foreshortened by
    // the isometric projection (√(2/3) of their length).
    let k = (2.0f64 / 3.0).sqrt();
    close(
        length(&iso.hidden),
        (40.0 + 20.0 + 10.0) * k,
        0.5,
        "iso hidden",
    );
    close(
        length(&iso.visible),
        (2.0 * 40.0 + 2.0 * 20.0 + 2.0 * 10.0 + 40.0 + 20.0 + 10.0) * k,
        0.5,
        "iso visible",
    );
}

/// A cylinder r 10, h 30 standing on XY: the front view is a 20 × 30
/// rectangle whose sides are silhouettes; the top view a circle.
#[test]
fn hlr_cylinder_silhouettes() {
    let part = primitive(
        PrimitiveKind::Cylinder,
        Point2::new(0.0, 0.0),
        Point2::new(10.0, 0.0),
        30.0,
    );
    let meshes = part_model(&part);
    let front = view_lines(&meshes, &ViewOrientation::Front.frame());
    let (w, h) = front.size();
    close(w, 20.0, 0.05, "front width");
    close(h, 30.0, 1e-6, "front height");
    // Two silhouette sides of 30 + top and bottom (front and back halves
    // of each circle overlap: 2 × 20 each, the back half hidden by nothing
    // but drawn on top of the front one).
    let vis = length(&front.visible);
    assert!(vis >= 2.0 * 30.0 + 2.0 * 20.0 - 0.2, "visible {vis}");
    let top = view_lines(&meshes, &ViewOrientation::Top.frame());
    let (w, h) = top.size();
    close(w, 20.0, 0.05, "top width");
    close(h, 20.0, 0.05, "top height");
    // The bottom circle lies under the top one: not drawn hidden.
    close(
        length(&top.hidden),
        0.0,
        1e-6,
        "no hidden line on a visible one",
    );
    close(
        length(&top.visible),
        2.0 * std::f64::consts::PI * 10.0,
        0.3,
        "one circle",
    );
}

/// A plate with a through hole, seen from the front: the hole's two walls
/// are hidden lines of the plate's height.
#[test]
fn hlr_hidden_hole() {
    let mut part = primitive(
        PrimitiveKind::Box,
        Point2::new(0.0, 0.0),
        Point2::new(30.0, 20.0),
        10.0,
    );
    let mut e = crate::part::ExtrudeFeature::new(Vec::new(), 10.0);
    e.operation = crate::part::Operation::Cut;
    let f = PrimitiveFeature::Extrude(e);
    crate::part::primitive::add_primitive(
        &mut part,
        PrimitiveKind::Cylinder,
        SketchPlacement::on_origin_plane(OriginPlane::XY),
        &[Point2::new(0.0, 0.0), Point2::new(5.0, 0.0)],
        f,
    )
    .unwrap();
    let front = view_lines(&part_model(&part), &ViewOrientation::Front.frame());
    let hidden = length(&front.hidden);
    assert!(hidden >= 2.0 * 10.0 - 0.2, "hole walls hidden: {hidden}");
    let (w, _) = front.size();
    close(w, 60.0, 1e-6, "plate width");
}

/// Lines of a part in a standard view, with the view's placement.
fn lines_of(part: &PartDocument, o: ViewOrientation) -> super::hlr::ViewLines {
    view_lines(&part_model(part), &o.frame())
}

/// Annotations attach to edges by name: a horizontal dimension over the
/// box's 40 mm front edge, a diameter, a centre mark and a centreline on a
/// cylinder seen from the top; a missing edge orphans, never panics.
#[test]
fn annotations_resolve_by_edge_name() {
    use super::annot::{Placement, resolve};
    let boxed = primitive(
        PrimitiveKind::Box,
        Point2::new(0.0, 0.0),
        Point2::new(20.0, 10.0),
        10.0,
    );
    let front = lines_of(&boxed, ViewOrientation::Front);
    // A visible straight edge 40 long in x.
    let e = front
        .edges
        .iter()
        .find(|e| e.straight && e.visible && ((e.b[0] - e.a[0]).abs() - 40.0).abs() < 1e-6)
        .expect("a 40 mm edge");
    let name = e.name.clone().expect("named edge");
    let pl = Placement {
        position: [100.0, 100.0],
        scale: 2.0,
        center: front.center(),
        breaks: front.breaks,
    };
    let view = |v: u32| (v == 1).then_some((pl, &front));
    let dim = |dim: DimKind, b: Option<PointRef>| {
        AnnotationKind::Dimension(Dimension {
            shift: 0.0,
            c: None,
            arrows: Default::default(),
            radial: Default::default(),
            hide_ext: [false; 2],
            dim,
            a: PointRef {
                view: 1,
                edge: name.clone(),
                role: PointRole::Start,
                other: None,
            },
            b,
            text: [0.0, 30.0],
            precision: 2,
            format: Default::default(),
        })
    };
    let end = Some(PointRef {
        view: 1,
        edge: name.clone(),
        role: PointRole::End,
        other: None,
    });
    let h = resolve(&dim(DimKind::Horizontal, end.clone()), &view).unwrap();
    close(h.value.unwrap(), 40.0, 1e-9, "horizontal value (model mm)");
    let v = resolve(&dim(DimKind::Vertical, end.clone()), &view).unwrap();
    close(
        v.value.unwrap(),
        0.0,
        1e-9,
        "vertical value of a horizontal edge",
    );
    let a = resolve(&dim(DimKind::Aligned, end.clone()), &view).unwrap();
    close(a.value.unwrap(), 40.0, 1e-9, "aligned value");
    assert!(
        h.prims
            .iter()
            .any(|p| matches!(p, super::sheet::Prim::Text { text, .. } if text == "40,00")),
        "value text"
    );
    assert_eq!(
        h.prims
            .iter()
            .filter(|p| matches!(p, super::sheet::Prim::Fill { .. }))
            .count(),
        2,
        "two arrows"
    );
    // The text slides along the line: past the second extension line the
    // dimension line runs on under it.
    let slid = |shift: f64, arrows| {
        let AnnotationKind::Dimension(mut d) = dim(DimKind::Horizontal, end.clone()) else {
            panic!("a dimension");
        };
        d.shift = shift;
        d.arrows = arrows;
        AnnotationKind::Dimension(d)
    };
    let xs = |k: &AnnotationKind| -> (f64, f64, f64) {
        let p = resolve(k, &view).unwrap().prims;
        let tx = p
            .iter()
            .find_map(|q| match q {
                super::sheet::Prim::Text { at, .. } => Some(at[0]),
                _ => None,
            })
            .unwrap();
        let (lo, hi) = p.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| match q {
            super::sheet::Prim::Line { a, b, .. } if (a[1] - b[1]).abs() < 1e-9 => {
                (lo.min(a[0]).min(b[0]), hi.max(a[0]).max(b[0]))
            }
            _ => (lo, hi),
        });
        (tx, lo, hi)
    };
    let (t0, lo0, hi0) = xs(&slid(0.0, Default::default()));
    // `shift` runs from the first point to the second (this edge's start
    // may be on either side).
    let (t1, lo1, hi1) = xs(&slid(60.0, Default::default()));
    close((t1 - t0).abs(), 60.0, 1e-9, "text moved along");
    close(hi0 - lo0, 80.0, 1e-9, "line between the extension lines");
    assert!(
        hi1 > hi0 + 15.0 || lo1 < lo0 - 15.0,
        "line runs on under the text: {lo1} {hi1}"
    );
    // Arrowheads outside: the line gets tails past both ends.
    use super::annot::ArrowSide;
    let (_, lo2, hi2) = xs(&slid(0.0, [ArrowSide::Outside; 2]));
    assert!(lo2 < lo0 - 2.0 && hi2 > hi0 + 2.0, "tails: {lo2} {hi2}");
    // Angle between the 40 mm edge and an upright edge of the box: 90°.
    let up = front
        .edges
        .iter()
        .find(|e| e.straight && e.visible && (e.b[0] - e.a[0]).abs() < 1e-6)
        .and_then(|e| e.name.clone())
        .expect("an upright edge");
    let AnnotationKind::Dimension(mut ang) = dim(DimKind::Angle, None) else {
        panic!("a dimension");
    };
    ang.b = Some(PointRef {
        view: 1,
        edge: up,
        role: PointRole::Start,
        other: None,
    });
    // Inside the box's corner region near its middle.
    ang.text = [0.0, 0.0];
    let r = resolve(&AnnotationKind::Dimension(ang.clone()), &view).unwrap();
    close(r.value.unwrap(), 90.0, 1e-6, "right angle");
    assert!(
        r.prims
            .iter()
            .any(|p| matches!(p, super::sheet::Prim::Text { text, .. } if text == "90°")),
        "angle text: {:?}",
        r.prims
            .iter()
            .filter_map(|p| match p {
                super::sheet::Prim::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    );
    // Two parallel edges have no angle.
    ang.b = Some(PointRef {
        view: 1,
        edge: name.clone(),
        role: PointRole::End,
        other: None,
    });
    assert!(resolve(&AnnotationKind::Dimension(ang), &view).is_err());
    // Orphan: an edge that does not exist.
    let orphan = AnnotationKind::CenterMark {
        view: 1,
        edge: "Nope:E1".into(),
    };
    assert!(matches!(
        resolve(&orphan, &view),
        Err(super::annot::Orphan::Missing(_))
    ));
    assert!(matches!(
        resolve(&orphan, &|_| None),
        Err(super::annot::Orphan::NoView)
    ));

    let cyl = primitive(
        PrimitiveKind::Cylinder,
        Point2::new(0.0, 0.0),
        Point2::new(10.0, 0.0),
        30.0,
    );
    let top = lines_of(&cyl, ViewOrientation::Top);
    let circles: Vec<String> = top
        .edges
        .iter()
        .filter(|e| e.circle.is_some())
        .filter_map(|e| e.name.clone())
        .collect();
    assert!(
        !circles.is_empty(),
        "the cylinder's circles are seen face-on"
    );
    let pl = Placement {
        position: [50.0, 50.0],
        scale: 1.0,
        center: top.center(),
        breaks: top.breaks,
    };
    let view = |v: u32| (v == 2).then_some((pl, &top));
    let d = AnnotationKind::Dimension(Dimension {
        shift: 0.0,
        c: None,
        arrows: Default::default(),
        radial: Default::default(),
        hide_ext: [false; 2],
        dim: DimKind::Diameter,
        a: PointRef {
            view: 2,
            edge: circles[0].clone(),
            role: PointRole::Center,
            other: None,
        },
        b: None,
        text: [20.0, 20.0],
        precision: 2,
        format: Default::default(),
    });
    let r = resolve(&d, &view).unwrap();
    close(r.value.unwrap(), 20.0, 1e-9, "diameter");
    assert!(
        r.prims
            .iter()
            .any(|p| matches!(p, super::sheet::Prim::Text { text, .. } if text == "Ø20,00"))
    );
    let cm = resolve(
        &AnnotationKind::CenterMark {
            view: 2,
            edge: circles[0].clone(),
        },
        &view,
    )
    .unwrap();
    // The cross (2 lines through the centre) and 4 centre-line pieces past
    // the circle by the overshoot (2.5 mm, Inventor's ISO).
    let crosses: Vec<_> = cm
        .prims
        .iter()
        .filter_map(|p| match p {
            super::sheet::Prim::Line { a, b, .. } => Some((*a, *b)),
            _ => None,
        })
        .collect();
    assert_eq!(crosses.len(), 2);
    for (a, b) in crosses {
        close((a[0] + b[0]) * 0.5, 50.0, 1e-6, "cross x");
        close((a[1] + b[1]) * 0.5, 50.0, 1e-6, "cross y");
    }
    let reach = cm
        .prims
        .iter()
        .filter_map(|p| match p {
            super::sheet::Prim::Center { a, b, .. } => Some(
                (a[0] - 50.0)
                    .hypot(a[1] - 50.0)
                    .max((b[0] - 50.0).hypot(b[1] - 50.0)),
            ),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(reach.len(), 4);
    for r in reach {
        close(r, 10.0 + 2.5, 1e-6, "past the circle by the overshoot");
    }
    assert_eq!(super::annot::format_value(12.5, 2), "12.5");
    assert_eq!(super::annot::format_value(20.0, 2), "20");
    assert_eq!(super::annot::format_value(1.005, 0), "1");
}

/// Annotations are stored, numbered, removed with their view and survive a
/// save round trip.
#[test]
fn annotations_in_the_document() {
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Front,
            [100.0, 100.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let cm = d
        .add_annotation(AnnotationKind::CenterMark {
            view: b,
            edge: "Extrusion1:E1".into(),
        })
        .unwrap();
    let t = d
        .add_annotation(AnnotationKind::Text {
            at: [20.0, 20.0],
            text: "NOTE 1\nЗабележка".into(),
            height: 3.5,
            rich: None,
        })
        .unwrap();
    assert!(t > cm);
    let json = serde_json::to_string(&d).unwrap();
    let back: DrawingDocument = serde_json::from_str(&json).unwrap();
    assert_eq!(back.sheets[0].annotations, d.sheets[0].annotations);
    d.delete_view(b);
    let left: Vec<u32> = d.sheets[0].annotations.iter().map(|a| a.id).collect();
    assert_eq!(
        left,
        vec![t],
        "the view's centre mark went with it, the text stays"
    );
    assert!(d.delete_annotation(t));
    assert!(!d.delete_annotation(t));
    let mut e = back;
    e.next_annotation_id = 0;
    e.fix();
    assert!(e.next_annotation_id > t, "ids are never reused after load");
}

/// The sheet's display list goes to PDF: a valid document, one page per
/// sheet.
#[test]
fn pdf_of_a_sheet() {
    let part = primitive(
        PrimitiveKind::Box,
        Point2::new(0.0, 0.0),
        Point2::new(20.0, 10.0),
        10.0,
    );
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Front,
            [150.0, 180.0],
            2.0,
            ViewStyle::HiddenShown,
        )
        .unwrap();
    d.add_projected_view(b, [150.0, 80.0]).unwrap();
    d.new_sheet();
    let lines_front = Arc::new(lines_of(&part, ViewOrientation::Front));
    let lines_top = Arc::new(lines_of(&part, ViewOrientation::Bottom));
    let pages: Vec<super::pdf::Page> = (0..d.sheets.len())
        .map(|i| {
            let lines = |v: u32| {
                Some(if v == b {
                    lines_front.clone()
                } else {
                    lines_top.clone()
                })
            };
            super::pdf::Page {
                size: d.sheets[i].dims(),
                prims: super::render::sheet_list(
                    &d,
                    i,
                    &|_| "TITLE".into(),
                    &lines,
                    &Default::default(),
                ),
            }
        })
        .collect();
    assert!(
        pages[0]
            .prims
            .iter()
            .any(|p| matches!(p, super::sheet::Prim::Path { dashed: false, .. }))
    );
    let bytes = super::pdf::write(&pages, None, Default::default()).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Count 2"), "two pages");
}

/// Every group of the display list starts with its layer's pen; a layer
/// that is off leaves its group out; an annotation's own layer wins over the
/// Object Defaults; a layer that does not plot is left out of the PDF.
#[test]
fn layers_drive_the_display_list() {
    use super::sheet::Prim;
    let part = primitive(
        PrimitiveKind::Box,
        Point2::new(0.0, 0.0),
        Point2::new(20.0, 10.0),
        10.0,
    );
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Front,
            [150.0, 180.0],
            2.0,
            ViewStyle::HiddenShown,
        )
        .unwrap();
    let note = d
        .add_annotation(AnnotationKind::Text {
            at: [30.0, 30.0],
            text: "NOTE".into(),
            height: 3.5,
            rich: None,
        })
        .unwrap();
    let front = Arc::new(lines_of(&part, ViewOrientation::Front));
    let list = |d: &DrawingDocument| {
        super::render::sheet_list(
            d,
            0,
            &|_| "T".into(),
            &|_| Some(front.clone()),
            &Default::default(),
        )
    };
    let pens = |l: &[Prim]| -> Vec<[u8; 3]> {
        l.iter()
            .filter_map(|p| match p {
                Prim::Pen { color, .. } => Some(*color),
                _ => None,
            })
            .collect()
    };
    let has_text = |l: &[Prim], t: &str| {
        l.iter()
            .any(|p| matches!(p, Prim::Text { text, .. } if text == t))
    };
    let all = list(&d);
    assert!(
        matches!(all.first(), Some(Prim::Pen { .. })),
        "starts with a pen"
    );
    assert!(has_text(&all, "NOTE"));
    // Notes are on Symbol (ISO): coloured, then turned off.
    let sym = d.styles.defaults.symbol_layer.clone();
    let red = [200, 0, 0];
    for l in d.styles.layers.iter_mut().filter(|l| l.name == sym) {
        l.color = red;
    }
    assert!(pens(&list(&d)).contains(&red));
    for l in d.styles.layers.iter_mut().filter(|l| l.name == sym) {
        l.on = false;
    }
    assert!(
        !has_text(&list(&d), "NOTE"),
        "a layer that is off hides its notes"
    );
    // The note's own layer wins.
    if let Some(a) = d.sheets[0].annotations.iter_mut().find(|a| a.id == note) {
        a.layer = Some("Dimension (ISO)".into());
    }
    assert!(has_text(&list(&d), "NOTE"));
    // Hidden edges off: no dashed path is left.
    let hid = d.styles.defaults.hidden_layer.clone();
    for l in d.styles.layers.iter_mut().filter(|l| l.name == hid) {
        l.on = false;
    }
    assert!(
        !list(&d)
            .iter()
            .any(|p| matches!(p, Prim::Path { dashed: true, .. }))
    );
    // A non-plotting layer: its text is not in the PDF stream.
    for l in d
        .styles
        .layers
        .iter_mut()
        .filter(|l| l.name == "Dimension (ISO)")
    {
        l.plot = false;
    }
    let l = list(&d);
    assert!(has_text(&l, "NOTE"), "still on the screen list");
    let page = super::pdf::Page {
        size: d.sheets[0].dims(),
        prims: l,
    };
    let pdf = |page: &super::pdf::Page, all_black: bool| {
        let o = super::pdf::PdfOptions {
            all_black,
            ..Default::default()
        };
        String::from_utf8_lossy(&super::pdf::write(std::slice::from_ref(page), None, o).unwrap())
            .into_owned()
    };
    // Red (200, 0, 0) is in the content stream, and gone with All Colors
    // as Black.
    let vis = d.styles.defaults.visible_layer.clone();
    for l in d.styles.layers.iter_mut().filter(|l| l.name == vis) {
        l.color = red;
    }
    let coloured = super::pdf::Page {
        size: page.size,
        prims: list(&d),
    };
    let text = pdf(&coloured, false);
    assert!(text.starts_with("%PDF-"));
    // 200 / 255 in the stroke colour operator.
    let red_op = "0.78431374 0 0 RG";
    assert!(text.contains(red_op), "red layer colour in the PDF");
    assert!(!pdf(&coloured, true).contains(red_op), "all black");
    // The view's lines (Visible layer) leave the PDF when it does not plot.
    let before = pdf(&coloured, false)
        .matches(
            " l
",
        )
        .count();
    for l in d.styles.layers.iter_mut().filter(|l| l.name == vis) {
        l.plot = false;
    }
    let after_page = super::pdf::Page {
        size: page.size,
        prims: list(&d),
    };
    let after = pdf(&after_page, false)
        .matches(
            " l
",
        )
        .count();
    assert!(
        after < before,
        "non-plotting layer printed: {before} -> {after}"
    );
    // An old drawing without the new layers gets the built-in ones.
    let mut old = DrawingDocument::default();
    old.styles.layers.retain(|l| l.name != sym);
    let s = old.styles.layer(&sym);
    assert_eq!(s.name, sym);
    // Loading completes the layer list (the Layer lists offer it).
    old.fix();
    assert!(old.styles.layers.iter().any(|l| l.name == sym));
    let mut ansi = DrawingDocument::default();
    ansi.standard.kind = super::StandardKind::Ansi;
    ansi.styles = super::style::DrawingStyles::of(super::StandardKind::Ansi);
    ansi.styles.defaults.symbol_layer = "Symbol (ISO)".into();
    ansi.styles.layers.retain(|l| l.name != "Symbol (ISO)");
    ansi.fix();
    assert_eq!(ansi.styles.defaults.symbol_layer, "Symbol (ANSI)");
    let _ = b;
}

fn plate_with_hole() -> PartDocument {
    plate_with_hole_at([0.0, 0.0])
}

fn plate_with_hole_at(c: [f64; 2]) -> PartDocument {
    // 60 × 40 × 10 centred on the origin, a Ø10 hole through `c`.
    let mut part = primitive(
        PrimitiveKind::Box,
        Point2::new(0.0, 0.0),
        Point2::new(30.0, 20.0),
        10.0,
    );
    let mut e = crate::part::ExtrudeFeature::new(Vec::new(), 10.0);
    e.operation = crate::part::Operation::Cut;
    crate::part::primitive::add_primitive(
        &mut part,
        PrimitiveKind::Cylinder,
        SketchPlacement::on_origin_plane(OriginPlane::XY),
        &[Point2::new(c[0], c[1]), Point2::new(c[0] + 5.0, c[1])],
        crate::part::PrimitiveFeature::Extrude(e),
    )
    .unwrap();
    part
}

fn area(lp: &[[f64; 2]]) -> f64 {
    lp.windows(2)
        .map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1])
        .sum::<f64>()
        .abs()
        * 0.5
}

/// An offset section: a line of three segments (x = -20 below the hole,
/// a jog, x = 0 through the hole's upper half) cuts each part along its
/// own plane; the projected cut faces add up (200 + 150 mm²), unlike the
/// straight line through the hole (300 mm²).
#[test]
fn offset_section_cuts_each_segment_on_its_own_plane() {
    let part = plate_with_hole();
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Top,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let s = d
        .add_section_view(b, [-20.0, -25.0], [0.0, 25.0], [250.0, 160.0])
        .unwrap();
    if let Some(v) = d.sheet_mut().and_then(|sh| sh.view_mut(s))
        && let ViewKind::Section { a, b, mid, .. } = &mut v.kind
    {
        *a = [-20.0, -25.0];
        *b = [0.0, 25.0];
        *mid = vec![[-20.0, 0.0], [0.0, 0.0]];
    }
    let sheet = d.sheet().unwrap().clone();
    let LinesJob::Model { frame, aligned, .. } = d.lines_job(&sheet, s).unwrap() else {
        panic!("a model job");
    };
    // Square to the first segment (along y): the view looks along ±x.
    assert!(frame.toward.x.abs() > 1.0 - 1e-9);
    assert_eq!(aligned.as_ref().map(|a| a.poly.len()), Some(4));
    let lines = super::hlr::view_lines_with(&part_model(&part), &frame, aligned.as_deref());
    let total: f64 = lines.section.iter().map(|l| area(l)).sum();
    close(total, 200.0 + 150.0, 1.0, "offset cut area");
    // The removed region is the viewer's side of the whole line: one convex
    // cell per segment of the extended line.
    let cells = super::hlr::section_cells(
        &[[-20.0, -25.0], [-20.0, 0.0], [0.0, 0.0], [0.0, 25.0]],
        &ViewOrientation::Top.frame(),
        &frame,
        1000.0,
    );
    assert_eq!(cells.len(), 5);
}

/// Section Depth Distance (Inventor's behaviour): a Ø16 boss stands
/// 12 mm behind the cut; at 5 mm it is left out, at 16 mm the far plane
/// (4 mm from its axis) cuts it, whose outline there is drawn
/// (±√(8² − 4²) = ±6.93 mm), and Full shows it whole (±8).
#[test]
fn section_depth_distance_leaves_out_what_lies_farther() {
    let mut part = plate_with_hole_at([20.0, -10.0]);
    crate::part::primitive::add_primitive(
        &mut part,
        PrimitiveKind::Cylinder,
        SketchPlacement::on_origin_plane(OriginPlane::XY),
        &[Point2::new(0.0, 5.0), Point2::new(8.0, 5.0)],
        crate::part::PrimitiveFeature::Extrude(crate::part::ExtrudeFeature::new(Vec::new(), 20.0)),
    )
    .unwrap();
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Top,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let s = d
        .add_section_view(b, [-40.0, -15.0], [40.0, -15.0], [150.0, 240.0])
        .unwrap();
    let mut seen = |depth: Option<f64>| {
        if let Some(v) = d.sheet_mut().and_then(|sh| sh.view_mut(s))
            && let ViewKind::Section { depth: dd, .. } = &mut v.kind
        {
            *dd = depth;
        }
        let sheet = d.sheet().unwrap().clone();
        let LinesJob::Model { frame, aligned, .. } = d.lines_job(&sheet, s).unwrap() else {
            panic!("a model job");
        };
        assert_eq!(aligned.as_ref().and_then(|a| a.depth), depth);
        let lines = super::hlr::view_lines_with(&part_model(&part), &frame, aligned.as_deref());
        let pts: Vec<[f64; 2]> = lines.visible.iter().flatten().copied().collect();
        let lo = pts.iter().map(|p| p[1]).fold(f64::MAX, f64::min);
        let hi = pts.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
        let boss: Vec<f64> = pts
            .iter()
            .filter(|p| p[1] > lo + 10.5)
            .map(|p| p[0])
            .collect();
        let width = boss.iter().copied().fold(f64::MIN, f64::max)
            - boss.iter().copied().fold(f64::MAX, f64::min);
        (hi - lo, if boss.is_empty() { 0.0 } else { width }, lines)
    };
    let (h, w, full) = seen(None);
    close(h, 20.0, 1e-3, "full: the boss's height");
    close(w, 16.0, 0.05, "full: the boss whole");
    let (h, w, near) = seen(Some(5.0));
    close(h, 10.0, 1e-3, "5 mm: only the plate");
    assert_eq!(w, 0.0);
    let (h, w, _) = seen(Some(16.0));
    close(h, 20.0, 1e-3, "16 mm: the boss's height");
    close(
        w,
        2.0 * 48f64.sqrt(),
        0.05,
        "16 mm: the boss cut by the far plane",
    );
    // The cut face is hatched as before; the far plane adds no hatching.
    assert_eq!(near.section.len(), full.section.len());
}

/// An aligned section: x = 0 up to the hole's centre, then 45° out to the
/// corner. Aligned turns the inclined segment into the first one's plane,
/// so its cut face keeps its true length (from the hole's rim, r = 5, to the
/// plate's edge, r = 20·√2); Projected foreshortens it.
#[test]
fn aligned_section_turns_inclined_segments_into_the_view() {
    let part = plate_with_hole();
    let area_of = |aligned_method: bool| {
        let mut d = DrawingDocument::default();
        let b = d
            .add_base_view(
                model(),
                ViewOrientation::Top,
                [150.0, 150.0],
                1.0,
                ViewStyle::HiddenRemoved,
            )
            .unwrap();
        let s = d
            .add_section_view_line(b, &[[0.0, -25.0], [0.0, 0.0], [25.0, 25.0]], [250.0, 160.0])
            .unwrap();
        if let Some(v) = d.sheet_mut().and_then(|sh| sh.view_mut(s))
            && let ViewKind::Section { aligned, .. } = &mut v.kind
        {
            *aligned = aligned_method;
        }
        let sheet = d.sheet().unwrap().clone();
        let LinesJob::Model { frame, aligned, .. } = d.lines_job(&sheet, s).unwrap() else {
            panic!("a model job");
        };
        assert_eq!(aligned.as_ref().map(|a| a.unfold), Some(aligned_method));
        let lines = super::hlr::view_lines_with(&part_model(&part), &frame, aligned.as_deref());
        lines.section.iter().map(|l| area(l)).sum::<f64>()
    };
    let true_len = 20.0 * 2f64.sqrt() - 5.0;
    close(
        area_of(true),
        150.0 + true_len * 10.0,
        2.0,
        "aligned cut area",
    );
    close(
        area_of(false),
        150.0 + (20.0 - 5.0 / 2f64.sqrt()) * 10.0,
        2.0,
        "projected cut area",
    );
}

/// A section line's point snapped to the hole's centre is tied to it: when
/// the hole moves, the point follows (the free end stays); the tie is
/// saved with the drawing.
#[test]
fn section_line_points_follow_the_model() {
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Top,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let frame = ViewOrientation::Top.frame();
    let before = std::sync::Arc::new(super::hlr::view_lines(
        &part_model(&plate_with_hole()),
        &frame,
    ));
    let line = [[0.0, -25.0], [0.0, 0.0]];
    let s = d.add_section_view_line(b, &line, [250.0, 160.0]).unwrap();
    assert!(d.set_section_line(s, &line, Some(&before)));
    let kind = |d: &DrawingDocument| d.sheet().unwrap().view(s).unwrap().kind.clone();
    let ViewKind::Section { anchors, .. } = kind(&d) else {
        panic!("a section");
    };
    assert!(anchors[0].is_none(), "the free end is not tied");
    assert_eq!(
        anchors[1].as_ref().map(|a| a.at),
        Some(super::AnchorAt::Center)
    );
    // Unchanged model: nothing moves.
    assert!(!d.follow_section_lines(0, &|_| Some(before.clone())));
    let after = std::sync::Arc::new(super::hlr::view_lines(
        &part_model(&plate_with_hole_at([10.0, 5.0])),
        &frame,
    ));
    assert!(d.follow_section_lines(0, &|_| Some(after.clone())));
    let ViewKind::Section { a, b: end, .. } = kind(&d) else {
        panic!("a section");
    };
    assert_eq!(a, [0.0, -25.0]);
    close(end[0], 10.0, 1e-6, "followed x");
    close(end[1], 5.0, 1e-6, "followed y");
    let text = serde_json::to_string(&d).unwrap();
    let back: DrawingDocument = serde_json::from_str(&text).unwrap();
    assert_eq!(kind(&back), kind(&d));
}

/// Section A-A through the hole of a plate seen from the top: two cut faces
/// of 15 × 10 each, hatched; the view looks square to the line and stays
/// aligned with the parent along it.
#[test]
fn section_view_of_a_plate() {
    let part = plate_with_hole();
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Top,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    // A vertical line through the hole (top view plane = x, y).
    let s = d
        .add_section_view(b, [0.0, -25.0], [0.0, 25.0], [250.0, 160.0])
        .unwrap();
    let sheet = d.sheet().unwrap().clone();
    let v = sheet.view(s).unwrap();
    assert_eq!(v.identifier, "A");
    assert_eq!(
        v.position,
        [250.0, 150.0],
        "slides square to the line from the parent"
    );
    assert_eq!(v.label_lines(1.0)[0], "SECTION A-A");
    let LinesJob::Model { frame, aligned, .. } = d.lines_job(&sheet, s).unwrap() else {
        panic!("a model job");
    };
    // The line (y) stays up on the sheet; the view looks along ±x.
    vclose(frame.up, Vector3::y(), "section up");
    assert!(frame.toward.x.abs() > 1.0 - 1e-9);
    let lines = super::hlr::view_lines_with(&part_model(&part), &frame, aligned.as_deref());
    assert_eq!(
        lines.section.len(),
        2,
        "two cut faces beside the hole: {:?}",
        lines.section.len()
    );
    let total: f64 = lines.section.iter().map(|l| area(l)).sum();
    close(total, 2.0 * 15.0 * 10.0, 0.5, "cut area");
    // Aligned: the parent's middle (y = 0) is the view's anchor along y.
    close(lines.center()[1], 0.0, 1e-6, "aligned along the line");
    let h = super::render::hatch(&lines.section, std::f64::consts::FRAC_PI_4, 3.0);
    assert!(h.len() > 5, "hatched");
    // The hole's walls are visible lines in the section (seen through the
    // cut), not hidden.
    assert!(lines.visible.len() > 4);
    // Moving the parent moves the section along the line only.
    d.move_view(b, [150.0, 170.0]);
    assert_eq!(d.sheet().unwrap().view(s).unwrap().position, [250.0, 170.0]);
    // The section line on the parent and the hatching are in the list.
    let ls = Arc::new(lines);
    let base_lines = Arc::new(lines_of(&part, ViewOrientation::Top));
    let list = super::render::sheet_list(
        &d,
        0,
        &|_| String::new(),
        &|id| {
            Some(if id == s {
                ls.clone()
            } else {
                base_lines.clone()
            })
        },
        &Default::default(),
    );
    assert!(
        list.iter()
            .any(|p| matches!(p, super::sheet::Prim::Center { .. })),
        "section line"
    );
    assert!(
        list.iter()
            .any(|p| matches!(p, super::sheet::Prim::Text { text, .. } if text == "SECTION A-A"))
    );
}

/// Detail and auxiliary views: the detail clips its parent's lines to the
/// fence and centres on it; an auxiliary view of a horizontal edge is the
/// view from above (as a projected one).
#[test]
fn detail_and_auxiliary_views() {
    let part = plate_with_hole();
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Top,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let det = d
        .add_detail_view(b, [5.0, 0.0], 4.0, [300.0, 100.0], 4.0)
        .unwrap();
    let sheet = d.sheet().unwrap().clone();
    assert_eq!(sheet.view(det).unwrap().identifier, "A");
    assert_eq!(d.effective(&sheet, det).unwrap().0, 4.0, "own scale");
    let top = lines_of(&part, ViewOrientation::Top);
    let clipped = super::hlr::clip_circle(&top, [5.0, 0.0], 4.0);
    assert_eq!(clipped.center(), [5.0, 0.0]);
    assert!(!clipped.visible.is_empty(), "the hole's rim is inside");
    // A line crossing the fence with both ends outside is cut, not lost.
    let crossing = super::hlr::ViewLines {
        visible: vec![vec![[-50.0, 0.0], [50.0, 0.0]]],
        visible_src: vec![None],
        ..Default::default()
    };
    let c = super::hlr::clip_circle(&crossing, [0.0, 0.0], 5.0);
    assert_eq!(c.visible.len(), 1);
    let l = &c.visible[0];
    close(l[0][0], -5.0, 1e-6, "enters at the fence");
    close(l[l.len() - 1][0], 5.0, 1e-6, "leaves at the fence");
    for l in &clipped.visible {
        for q in l {
            assert!((q[0] - 5.0).hypot(q[1]) <= 4.0 + 1e-6);
        }
    }
    // Auxiliary of the front view's top edge (horizontal) = the top view.
    let mut d = DrawingDocument::default();
    let f = d
        .add_base_view(
            model(),
            ViewOrientation::Front,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let aux = d
        .add_auxiliary_view(f, [-30.0, 10.0], [30.0, 10.0], [150.0, 60.0])
        .unwrap();
    let p = d.add_projected_view(f, [150.0, 60.0]).unwrap();
    let sheet = d.sheet().unwrap().clone();
    let fa = d.frame_of(&sheet, aux).unwrap();
    let fp = d.frame_of(&sheet, p).unwrap();
    vclose(fa.toward, fp.toward, "aux = projected below");
    vclose(fa.up, fp.up, "same up");
    assert_eq!(
        d.sheet().unwrap().view(aux).unwrap().position,
        [150.0, 60.0]
    );
    // Deleting the parent takes the children and their annotations.
    let gone = d.delete_view(f);
    assert_eq!(gone.len(), 3);
}

/// Hole notes take their text from the edge's hole (so they follow the Hole
/// feature); a circle without a hole orphans the note. Leader texts draw an
/// arrow at their tip and stack their lines above the shoulder.
#[test]
fn hole_notes_and_leader_texts() {
    use super::annot::{Placement, resolve};
    use super::hlr::{ViewEdge, ViewLines};
    let mut lines = ViewLines {
        edges: vec![ViewEdge {
            name: Some("Hole1:Bore:1".into()),
            a: [5.0, 0.0],
            b: [5.0, 0.0],
            circle: Some(([0.0, 0.0], 5.0)),
            straight: false,
            visible: true,
            note: Some("Ø10 THRU\nM12x1.75 - 6H".into()),
            hole: Some("Hole1:1".into()),
            full_circle: true,
        }],
        min: [-30.0, -20.0],
        max: [30.0, 20.0],
        ..Default::default()
    };
    let pl = Placement {
        breaks: Default::default(),
        position: [100.0, 100.0],
        scale: 1.0,
        center: [0.0, 0.0],
    };
    let note = AnnotationKind::HoleNote {
        view: 1,
        edge: "Hole1:Bore:1".into(),
        text: [20.0, 15.0],
    };
    let s = {
        let view = |v: u32| (v == 1).then_some((pl, &lines));
        resolve(&note, &view).unwrap()
    };
    let texts: Vec<&str> = s
        .prims
        .iter()
        .filter_map(|p| match p {
            Prim::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        texts,
        vec!["M12x1.75 - 6H", "Ø10 THRU"],
        "bottom line first"
    );
    assert!(
        s.prims.iter().any(|p| matches!(p, Prim::Fill { .. })),
        "arrow at the rim"
    );
    lines.edges[0].note = None;
    let view = |v: u32| (v == 1).then_some((pl, &lines));
    assert!(matches!(
        resolve(&note, &view),
        Err(super::annot::Orphan::Missing(_))
    ));
    let lt = resolve(
        &AnnotationKind::LeaderText {
            tip: [50.0, 50.0],
            at: [70.0, 60.0],
            text: "WELD ALL ROUND".into(),
            rich: None,
        },
        &view,
    )
    .unwrap();
    assert!(
        lt.prims
            .iter()
            .any(|p| matches!(p, Prim::Fill { pts } if pts[0] == [50.0, 50.0]))
    );
}

/// Styles drive the drawing: a dimension style with a comma, three decimals
/// kept, a prefix and open arrows changes the text and the arrows; new /
/// rename / delete keep the references; styles in use cannot be deleted.
#[test]
fn styles_drive_annotations() {
    use super::annot::{Placement, resolve_with};
    use super::style::{DrawingStyles, StyleType, Terminator};
    let boxed = primitive(
        PrimitiveKind::Box,
        Point2::new(0.0, 0.0),
        Point2::new(20.0, 10.0),
        10.0,
    );
    let front = lines_of(&boxed, ViewOrientation::Front);
    let e = front
        .edges
        .iter()
        .find(|e| e.straight && e.visible && ((e.b[0] - e.a[0]).abs() - 40.0).abs() < 1e-6)
        .expect("a 40 mm edge");
    let name = e.name.clone().unwrap_or_default();
    let pl = Placement {
        position: [100.0, 100.0],
        scale: 1.0,
        center: front.center(),
        breaks: front.breaks,
    };
    let view = |v: u32| (v == 1).then_some((pl, &front));
    let dim = AnnotationKind::Dimension(Dimension {
        shift: 0.0,
        c: None,
        arrows: Default::default(),
        radial: Default::default(),
        hide_ext: [false; 2],
        dim: DimKind::Horizontal,
        a: PointRef {
            view: 1,
            edge: name.clone(),
            role: PointRole::Start,
            other: None,
        },
        b: Some(PointRef {
            view: 1,
            edge: name,
            role: PointRole::End,
            other: None,
        }),
        text: [0.0, 20.0],
        precision: 2,
        format: Default::default(),
    });
    let mut st = DrawingStyles::default();
    let texts = |st: &DrawingStyles| -> Vec<String> {
        resolve_with(&dim, &view, &st.look())
            .unwrap()
            .prims
            .iter()
            .filter_map(|p| match p {
                Prim::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        texts(&st),
        vec!["40,00".to_string()],
        "Inventor's ISO: comma, 2 decimals"
    );
    let d = &mut st.dimension[0];
    d.decimal_comma = true;
    d.trailing_zeros = true;
    d.precision = 3;
    d.prefix = "(".into();
    d.suffix = ")".into();
    d.terminator = Terminator::Open;
    assert_eq!(texts(&st), vec!["(40,000)".to_string()]);
    let s = resolve_with(&dim, &view, &st.look()).unwrap();
    assert!(
        !s.prims.iter().any(|p| matches!(p, Prim::Fill { .. })),
        "open arrows"
    );
    // New / rename / delete.
    let name = st.dimension[0].name.clone();
    let copy = st.duplicate(StyleType::Dimension, &name).unwrap();
    assert_eq!(st.dimension.len(), 2);
    assert!(
        st.delete(StyleType::Dimension, &name).is_err(),
        "in use by Object Defaults"
    );
    st.defaults.dimension = copy.clone();
    st.rename(StyleType::Dimension, &copy, "Shop").unwrap();
    assert_eq!(st.defaults.dimension, "Shop");
    st.delete(StyleType::Dimension, &name).unwrap();
    assert!(
        st.delete(StyleType::Dimension, "Shop").is_err(),
        "the last one stays"
    );
    // Renaming a text style follows into the dimension style that uses it.
    let t = st.text[0].name.clone();
    st.rename(StyleType::Text, &t, "Big").unwrap();
    assert_eq!(st.dimension[0].text_style, "Big");
    assert_eq!(st.look().dim_text.name, "Big");
    // ANSI: horizontal text, a decimal point.
    let ansi = DrawingStyles::of(StandardKind::Ansi);
    assert!(!ansi.dimension[0].decimal_comma);
    // Old drawings without styles read the ISO ones.
    let old: DrawingDocument = serde_json::from_str(
        r#"{"sheets":[{"name":"Sheet:1","size":"A3","orientation":"Landscape"}]}"#,
    )
    .unwrap();
    assert_eq!(old.styles, DrawingStyles::default());
}

/// Our ISO and ANSI defaults keep the reference values of
/// `tests/data/drawing_defaults.json`.
#[test]
fn iso_and_ansi_defaults() {
    use super::style::{DrawingStyles, LineType, TextOrientation};
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/data/drawing_defaults.json"),
    )
    .unwrap();
    let r: serde_json::Value = serde_json::from_str(&text).unwrap();
    let f = |v: &serde_json::Value| v.as_f64().unwrap();
    for (kind, key) in [(StandardKind::Iso, "ISO"), (StandardKind::Ansi, "ANSI")] {
        let st = DrawingStyles::of(kind);
        let x = &r[key];
        let d = &st.dimension[0];
        let rd = &x["dimension"];
        assert_eq!(
            d.decimal_comma,
            rd["decimal_comma"].as_bool().unwrap(),
            "{key} decimal"
        );
        assert_eq!(
            f64::from(d.precision),
            f(&rd["precision"]),
            "{key} precision"
        );
        assert_eq!(d.trailing_zeros, rd["trailing_zeros"].as_bool().unwrap());
        for (ours, name) in [
            (d.arrow_size, "arrow_size"),
            (d.arrow_height, "arrow_height"),
            (d.extension, "extension"),
            (d.origin_offset, "origin_offset"),
            (d.gap, "gap"),
        ] {
            close(ours, f(&rd[name]), 1e-9, &format!("{key} dimension {name}"));
        }
        assert_eq!(
            d.orientation == TextOrientation::Aligned,
            rd["aligned_text"].as_bool().unwrap(),
            "{key} text orientation"
        );
        close(
            st.text[0].height,
            f(&x["note_text"]["height"]),
            1e-9,
            "note text height",
        );
        let c = &st.center_mark[0];
        let rc = &x["center_mark"];
        close(c.mark, f(&rc["mark"]), 1e-9, "centre mark");
        close(c.gap, f(&rc["gap"]), 1e-9, "centre gap");
        close(c.overshoot, f(&rc["overshoot"]), 1e-9, "centre overshoot");
        assert_eq!(
            DrawingStandard::of(kind).projection == Projection::FirstAngle,
            x["first_angle"].as_bool().unwrap()
        );
    }
    let iso = DrawingStyles::of(StandardKind::Iso);
    let l = &r["ISO"]["layers"];
    for (name, key) in [
        ("Visible (ISO)", "visible"),
        ("Hidden (ISO)", "hidden"),
        ("Center Mark (ISO)", "center_mark"),
        ("Dimension (ISO)", "dimension"),
        ("Hatch (ISO)", "hatch"),
        ("Section Line (ISO)", "section_line"),
        ("Border (ISO)", "border"),
        ("Title (ISO)", "title"),
        ("Centerline (ISO)", "centerline"),
        ("Symbol (ISO)", "symbol"),
        ("Detail Boundary (ISO)", "detail_boundary"),
        ("Break Line (ISO)", "break_line"),
        ("Visible Narrow (ISO)", "visible_narrow"),
        ("Hidden Narrow (ISO)", "hidden_narrow"),
        ("Sketch Geometry (ISO)", "sketch_geometry"),
    ] {
        assert!(iso.layers.iter().any(|x| x.name == name), "{name} missing");
        close(iso.layer(name).weight, f(&l[key]), 1e-3, name);
    }
    // The layer each object type takes (Object Defaults).
    let o = &r["ISO"]["object_layers"];
    let s = |k: &str| o[k].as_str().unwrap_or_default().to_owned();
    let d = &iso.defaults;
    assert_eq!(d.dimension_layer, s("dimension"));
    assert_eq!(d.center_layer, s("center_mark"));
    assert_eq!(d.centerline_layer, s("centerline"));
    for k in [
        "general_note",
        "leader_text",
        "hole_note",
        "parts_list",
        "balloon",
        "revision_table",
        "table",
        "view_label",
    ] {
        assert_eq!(d.symbol_layer, s(k), "{k}");
    }
    assert_eq!(d.detail_layer, s("detail_callout"));
    assert_eq!(d.section_layer, s("section_line"));
    assert_eq!(d.border_layer, s("border"));
    assert_eq!(d.title_layer, s("title_block"));
    assert_eq!(
        iso.layer("Center Mark (ISO)").line_type,
        LineType::Continuous
    );
    // Border and title block.
    let b = &r["ISO"]["border"];
    let d = DrawingDocument::default();
    let (lo, _) = super::sheet::frame(&d.sheets[0]);
    close(lo[0], f(&b["margin"]), 1e-9, "A3 margin");
    assert_eq!(super::sheet::ZONES.0 as f64, f(&b["zones"][0]));
    assert_eq!(super::sheet::ZONES.1 as f64, f(&b["zones"][1]));
    close(
        super::sheet::TITLE_W,
        f(&r["ISO"]["title_block"]["width"]),
        1e-9,
        "title block width",
    );
    close(
        super::sheet::TITLE_H,
        f(&r["ISO"]["title_block"]["height"]),
        1e-9,
        "title block height",
    );
    // The same diameter text as Inventor's (Ø11,00).
    let look = iso.look();
    assert_eq!(
        format!("Ø{}", {
            let mut t = format!("{:.*}", usize::from(look.dim.precision), 11.0);
            if look.dim.decimal_comma {
                t = t.replace('.', ",");
            }
            t
        }),
        r["ISO"]["dimension"]["sample"].as_str().unwrap()
    );
}

/// An assembly view (a plate and three blocks): the parts list lists the
/// BOM, a balloon on a block shows the block's item number, and renumbering
/// the parts list by part number renumbers the balloon too.
#[test]
fn assembly_parts_list_and_balloons() {
    use super::annot::{Placement, resolve_in};
    use super::parts::{Balloon, PartsList, SortBy, Tables};
    use crate::assembly::bom::{self, ComponentInfo};
    use crate::document::AssemblyDocument;
    use crate::kernel::Transform3;
    let mut project = Project::new("Asm");
    let plate = project.add_document(
        "Plate",
        DocumentData::Part(PartDocument::with_box("Box1", [80.0, 50.0, 12.0]).unwrap()),
    );
    let block = project.add_document(
        "Block",
        DocumentData::Part(PartDocument::with_box("Box1", [10.0, 10.0, 30.0]).unwrap()),
    );
    let mut asm = AssemblyDocument::default();
    asm.place(DocRef::local(plate), "Plate", Transform3::identity(), true);
    for k in 0..3 {
        let t = Transform3::translation(10.0 + 25.0 * f64::from(k), 20.0, 12.0);
        asm.place(DocRef::local(block), "Block", t, false);
    }
    let a = project.add_document("Assembly1", DocumentData::Assembly(asm.clone()));
    let model_of = |id: DocumentId| match &project.document(id).unwrap().data {
        DocumentData::Part(p) => Arc::new(part_model(p)),
        _ => panic!("a part"),
    };
    let (mp, mb) = (model_of(plate), model_of(block));
    let instances: Vec<hlr::Instance> = asm
        .occurrences
        .iter()
        .map(|o| hlr::Instance {
            id: o.id,
            sub: Vec::new(),
            transform: o.transform,
            model: if o.component.document == plate {
                mp.clone()
            } else {
                mb.clone()
            },
        })
        .collect();
    let vm = hlr::assembly_model(&instances, hlr::Simplify::default());
    let lines = view_lines(&vm, &ViewOrientation::Front.frame());
    let mut d = DrawingDocument::default();
    let v = d
        .add_base_view(
            DocRef::local(a),
            ViewOrientation::Front,
            [120.0, 180.0],
            1.0,
            ViewStyle::HiddenShown,
        )
        .unwrap();
    let block_occ = asm.occurrences[1].id;
    let edge = lines
        .edges
        .iter()
        .filter_map(|e| e.name.clone())
        .find(|n| hlr::occurrence_of(n) == Some(block_occ))
        .expect("an edge of the first block");
    d.add_annotation(AnnotationKind::PartsList(PartsList::new(v, [405.0, 287.0])));
    let balloon = AnnotationKind::Balloon(Balloon {
        view: v,
        edge,
        along: 0.5,
        at: [-50.0, 40.0],
        shape: Default::default(),
        bom: Default::default(),
        text: None,
    });
    d.add_annotation(balloon.clone());
    let info = |r: DocRef| ComponentInfo {
        file_name: project.document(r.document).unwrap().name.clone(),
        ..Default::default()
    };
    let rows = |_: DocRef, _: ViewReps, k: super::parts::BomKind, merge: bool| {
        Some(bom::rows(&asm, k.view(), merge, &info))
    };
    let texts = |prims: &[Prim]| -> Vec<String> {
        prims
            .iter()
            .filter_map(|p| match p {
                Prim::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    };
    let pl = Placement {
        position: [120.0, 180.0],
        scale: 1.0,
        center: lines.center(),
        breaks: lines.breaks,
    };
    let view = |id: u32| (id == v).then_some((pl, &lines));
    let look = d.styles.look();
    let tables = Tables::build(&d, 0, &rows);
    let list = resolve_in(&d.sheets[0].annotations[0].kind, &view, &look, &tables).unwrap();
    let t = texts(&list.prims);
    assert!(
        t.contains(&"Plate".to_owned()) && t.contains(&"Block".to_owned()),
        "{t:?}"
    );
    assert!(t.contains(&"3".to_owned()), "three blocks: {t:?}");
    let b = resolve_in(&balloon, &view, &look, &tables).unwrap();
    assert_eq!(texts(&b.prims), ["2"]);
    // Sorted by part number and renumbered: Block becomes item 1.
    if let AnnotationKind::PartsList(p) = &mut d.sheets[0].annotations[0].kind {
        p.sort = Some(SortBy {
            column: "part_number".into(),
            ascending: true,
            renumber: true,
        });
    }
    let tables = Tables::build(&d, 0, &rows);
    let b = resolve_in(&balloon, &view, &look, &tables).unwrap();
    assert_eq!(texts(&b.prims), ["1"]);
    // A missing edge orphans the balloon.
    let mut gone = balloon.clone();
    if let AnnotationKind::Balloon(b) = &mut gone {
        b.edge = "o99/none".into();
    }
    assert!(resolve_in(&gone, &view, &look, &tables).is_err());
}

/// A 100 × 60 × 2 sheet with a 25 mm flange.
fn sheet_part() -> PartDocument {
    use crate::part::SketchOptions;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 60.0))
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    let prof = vec![crate::part::ProfileRef::of(&r[0], r[0].interior_point())];
    let face = p.add_sheet_face(i, prof, false).unwrap();
    let (body, edge) = p
        .sheet_edge_at(crate::kernel::Point3::new(50.0, 0.0, 2.0))
        .unwrap();
    assert_eq!(body, face);
    let fl = crate::part::sheet_metal::SheetFlangeFeature::new(&body, vec![edge], 25.0);
    p.add_sheet_flange(fl).unwrap();
    p
}

/// A flat pattern view: the flat's outline seen on its top face, one bend
/// with its centre line and extents across the flat, and its bend note in
/// the dimension style (`UP 90,00° R2,00`).
#[test]
fn flat_pattern_view_and_bend_note() {
    use super::annot::{Placement, bend_note_text, resolve};
    let part = sheet_part();
    let flats = part.flat_patterns();
    let (a, b) = flats[0].size;
    let lines = hlr::flat_lines(&part, &ViewOrientation::Top.frame(), None).expect("a flat");
    let (w, h) = lines.size();
    let (long, short) = (w.max(h), w.min(h));
    close(long, a.max(b), 0.05, "flat length");
    close(short, a.min(b), 0.05, "flat width");
    assert_eq!(lines.bends.len(), 1);
    let bend = &lines.bends[0];
    let len = (bend.centre[1][0] - bend.centre[0][0]).hypot(bend.centre[1][1] - bend.centre[0][1]);
    close(len, 100.0, 0.05, "bend line length");
    close(bend.angle, 90.0, 1e-6, "bend angle");
    // The zone is the bend allowance wide, around the centre line.
    let z = &bend.zone;
    let width = (z[0][0][0] - z[1][0][0]).hypot(z[0][0][1] - z[1][0][1]);
    let ba = std::f64::consts::FRAC_PI_2 * (2.0 + 0.44 * 2.0);
    close(width, ba, 0.01, "bend zone");
    let st = super::style::DrawingStyles::default();
    let text = bend_note_text(bend, &st.dimension[0]);
    assert!(text.ends_with(" 90,00° R2,00"), "{text}");
    assert!(text.starts_with("UP") || text.starts_with("DOWN"));
    // The note annotation resolves on the bend, and is orphaned without it.
    let pl = Placement {
        position: [200.0, 150.0],
        scale: 1.0,
        center: lines.center(),
        breaks: lines.breaks,
    };
    let view = |id: u32| (id == 1).then_some((pl, &lines));
    let note = AnnotationKind::BendNote {
        view: 1,
        bend: bend.middle(),
        offset: [0.0, 0.0],
    };
    let s = resolve(&note, &view).unwrap();
    assert!(matches!(&s.prims[0], Prim::Text { text: t, .. } if *t == text));
    let far = AnnotationKind::BendNote {
        view: 1,
        bend: [bend.middle()[0] + 500.0, 0.0],
        offset: [0.0, 0.0],
    };
    assert!(resolve(&far, &view).is_err());
    // Dragged a little along the line it stays on the line; dragged off
    // the bend it gets a leader whose tip lies on the centre line.
    let along = AnnotationKind::BendNote {
        view: 1,
        bend: bend.middle(),
        offset: [1.0, 1.0],
    };
    assert_eq!(resolve(&along, &view).unwrap().prims.len(), 1);
    let dragged = AnnotationKind::BendNote {
        view: 1,
        bend: bend.middle(),
        offset: [30.0, 40.0],
    };
    let s = resolve(&dragged, &view).unwrap();
    assert!(s.prims.len() > 2, "{:?}", s.prims);
    assert!(
        s.prims
            .iter()
            .any(|p| matches!(p, Prim::Text { angle, .. } if angle.abs() < 1e-12))
    );
    let (a, c) = (pl.to_sheet(bend.centre[0]), pl.to_sheet(bend.centre[1]));
    let on_line = |q: [f64; 2]| {
        let (d, e) = ([c[0] - a[0], c[1] - a[1]], [q[0] - a[0], q[1] - a[1]]);
        (d[0] * e[1] - d[1] * e[0]).abs() / d[0].hypot(d[1]) < 1e-6
    };
    assert!(
        s.prims
            .iter()
            .any(|p| matches!(p, Prim::Line { a, .. } if on_line(*a))),
        "{:?}",
        s.prims
    );
    // The bend layers draw the lines: chain centre line, two extents.
    let mut d = DrawingDocument::default();
    let v = d
        .add_base_view(
            model(),
            ViewOrientation::Top,
            [200.0, 150.0],
            1.0,
            ViewStyle::HiddenShown,
        )
        .unwrap();
    d.sheets[0].views[0].sheet_metal = SheetView::Flat;
    assert!(d.flat_of(&d.sheets[0], v));
    let extras = super::render::view_extras(&d, 0, &|id| (id == v).then_some((pl, &lines)));
    assert_eq!(
        extras
            .iter()
            .filter(|p| matches!(p, Prim::Center { chain: true, .. }))
            .count(),
        1
    );
    // Each kind of bend line can be switched off per view.
    let paths = |d: &DrawingDocument| {
        super::render::view_extras(d, 0, &|id| (id == v).then_some((pl, &lines)))
            .iter()
            .fold((0, 0), |(c, p), x| match x {
                Prim::Center { .. } => (c + 1, p),
                Prim::Path { .. } => (c, p + 1),
                _ => (c, p),
            })
    };
    let (c0, p0) = paths(&d);
    d.sheets[0].views[0].display.bend_extents = false;
    assert_eq!(paths(&d), (c0, p0 - 2));
    d.sheets[0].views[0].display.bend_centerlines = false;
    assert_eq!(paths(&d), (c0 - 1, p0 - 2));
}

/// Baseline, chain and ordinate sets over the box's front view: points of
/// its edges measured along x and y; repeated coordinates count once.
#[test]
fn dimension_sets_measure_from_the_origin() {
    use super::annot::{Placement, resolve, set_members};
    use super::dimset::{DimSet, SetDir, SetKind};
    use super::sheet::Prim;
    let boxed = primitive(
        PrimitiveKind::Box,
        Point2::new(0.0, 0.0),
        Point2::new(20.0, 10.0),
        10.0,
    );
    let front = lines_of(&boxed, ViewOrientation::Front);
    let pl = Placement {
        position: [100.0, 100.0],
        scale: 1.0,
        center: front.center(),
        breaks: front.breaks,
    };
    let view = |v: u32| (v == 1).then_some((pl, &front));
    // Every end point of the visible straight edges.
    let points: Vec<PointRef> = front
        .edges
        .iter()
        .filter(|e| e.straight && e.visible && e.name.is_some())
        .flat_map(|e| {
            [PointRole::Start, PointRole::End].map(|role| PointRef {
                view: 1,
                edge: e.name.clone().unwrap_or_default(),
                role,
                other: None,
            })
        })
        .collect();
    assert!(points.len() >= 4);
    let set = |kind, dir, at| DimSet {
        kind,
        dir,
        points: points.clone(),
        origin: 0,
        at,
    };
    let texts = |s: &DimSet| -> Vec<String> {
        resolve(&AnnotationKind::DimSet(s.clone()), &view)
            .unwrap()
            .prims
            .iter()
            .filter_map(|p| match p {
                Prim::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    };
    // Two x coordinates (40 apart), two y coordinates (10 apart).
    let b = set(SetKind::Baseline, SetDir::Horizontal, [0.0, 30.0]);
    assert_eq!(set_members(&b, &view, 6.0).unwrap().len(), 1);
    assert_eq!(texts(&b), ["40,00"]);
    let c = set(SetKind::Chain, SetDir::Vertical, [40.0, 0.0]);
    assert_eq!(texts(&c), ["10,00"]);
    let mut o = set(SetKind::Ordinate, SetDir::Horizontal, [0.0, 30.0]);
    let mut t = texts(&o);
    t.sort();
    assert_eq!(t, ["0,00", "40,00"]);
    assert!(set_members(&o, &view, 6.0).unwrap().is_empty());
    // A missing origin orphans the set.
    o.points[0].edge = "gone".into();
    assert!(resolve(&AnnotationKind::DimSet(o), &view).is_err());
    // Save / load.
    let a = AnnotationKind::DimSet(b);
    let back: AnnotationKind = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
    assert_eq!(back, a);
}

/// Arrange Dimensions over the box's front view: horizontal dimensions above
/// it go into rows Part Offset outside the view, Spacing apart, shortest
/// first, non-overlapping ones sharing a row; the text keeps its place
/// along the line.
#[test]
fn arrange_puts_dimensions_in_rows() {
    use super::annot::{Placement, dim_points};
    use super::arrange::arrange;
    let boxed = primitive(
        PrimitiveKind::Box,
        Point2::new(0.0, 0.0),
        Point2::new(20.0, 10.0),
        10.0,
    );
    let front = lines_of(&boxed, ViewOrientation::Front);
    let pl = Placement {
        position: [100.0, 100.0],
        scale: 1.0,
        center: front.center(),
        breaks: front.breaks,
    };
    let view = |v: u32| (v == 1).then_some((pl, &front));
    let e = front
        .edges
        .iter()
        .find(|e| e.straight && e.visible && ((e.b[0] - e.a[0]).abs() - 40.0).abs() < 1e-6)
        .expect("a 40 mm edge");
    let name = e.name.clone().unwrap_or_default();
    let p = |role| PointRef {
        view: 1,
        edge: name.clone(),
        role,
        other: None,
    };
    let dim = |text: [f64; 2]| Dimension {
        shift: 0.0,
        c: None,
        arrows: Default::default(),
        radial: Default::default(),
        hide_ext: [false; 2],
        dim: DimKind::Horizontal,
        a: p(PointRole::Start),
        b: Some(p(PointRole::End)),
        text,
        precision: 2,
        format: Default::default(),
    };
    // Two overlapping 40 mm dimensions placed untidily above the view.
    let (d1, d2) = (dim([3.0, 40.0]), dim([-2.0, 13.0]));
    assert!(dim_points(&d1, &view).is_some());
    let top = pl.to_sheet(front.max)[1].max(pl.to_sheet(front.min)[1]);
    let r = arrange(&[(1, &d1), (2, &d2)], &view, 10.0, 6.0);
    assert_eq!(r.len(), 2);
    let y = |id: u32| {
        r.iter()
            .find(|x| x.0 == id)
            .map(|x| 100.0 + x.1[1])
            .unwrap()
    };
    let mut ys = [y(1), y(2)];
    ys.sort_by(f64::total_cmp);
    close(ys[0], top + 10.0, 1e-9, "first row at the part offset");
    close(ys[1], top + 16.0, 1e-9, "second row one spacing further");
    // The text keeps its place along the line.
    close(
        r.iter().find(|x| x.0 == 1).unwrap().1[0],
        3.0,
        1e-12,
        "text x",
    );
    // A dimension inside the view's box is left alone.
    let inside = dim([0.0, 0.0]);
    assert!(arrange(&[(3, &inside)], &view, 10.0, 6.0).is_empty());
}

/// Chamfer notes on a real part: a 40 × 30 × 20 block with an equal 2 mm
/// chamfer and a 2 mm × 30° chamfer on two upright edges, seen from the top.
/// The values follow the reference edge as in Inventor (`2,00 X 30,00°`
/// along the face the distance was taken on, `1,15 X 60,00°` along the
/// other), and the note is orphaned when the chamfer goes.
#[test]
fn chamfer_notes_measure_from_the_reference() {
    use super::annot::{Placement, resolve};
    use super::chamfer_note::ChamferNote;
    use crate::part::blend::{BlendFeature, BlendKind, ChamferMethod, EdgeRef};
    let mut part = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    part.add_blend(BlendFeature::chamfer(
        vec![EdgeRef {
            faces: ["Box1:Left".into(), "Box1:Front".into()],
            hint: [0.0, 0.0, 10.0],
        }],
        2.0,
    ))
    .unwrap();
    let mut c = BlendFeature::chamfer(
        vec![EdgeRef {
            faces: ["Box1:Front".into(), "Box1:Right".into()],
            hint: [40.0, 0.0, 10.0],
        }],
        2.0,
    );
    if let BlendKind::Chamfer { method, angle, .. } = &mut c.kind {
        *method = ChamferMethod::DistanceAngle;
        *angle = 30f64.to_radians();
    }
    part.add_blend(c).unwrap();
    let lines = lines_of(&part, ViewOrientation::Top);
    let named: Vec<&super::hlr::ViewEdge> = lines
        .edges
        .iter()
        .filter(|e| e.visible && e.straight && e.circle.is_none() && e.name.is_some())
        .collect();
    let slanted =
        |e: &super::hlr::ViewEdge| (e.b[0] - e.a[0]).abs() > 1e-6 && (e.b[1] - e.a[1]).abs() > 1e-6;
    let pl = Placement {
        position: [100.0, 100.0],
        scale: 1.0,
        center: lines.center(),
        breaks: lines.breaks,
    };
    let mut texts = Vec::new();
    for ch in named.iter().filter(|e| slanted(e)) {
        for r in named.iter().filter(|e| !slanted(e)) {
            let n = ChamferNote::new(
                1,
                ch.name.as_deref().unwrap(),
                r.name.as_deref().unwrap(),
                [20.0, 20.0],
            );
            let Ok((_, v)) = n.measure(&lines) else {
                continue;
            };
            let s = resolve(&AnnotationKind::ChamferNote(n), &|id: u32| {
                (id == 1).then_some((pl, &lines))
            })
            .unwrap();
            let text = s.prims.iter().find_map(|p| match p {
                Prim::Text { text, .. } => Some(text.clone()),
                _ => None,
            });
            assert!((s.value.unwrap() - v.distance1).abs() < 1e-9);
            texts.push(text.unwrap());
        }
    }
    texts.sort();
    texts.dedup();
    assert_eq!(texts, ["1,15 X 60,00°", "2,00 X 30,00°", "2,00 X 45,00°"]);
    // A missing edge orphans the note.
    let n = ChamferNote::new(1, "Nope:E1", "Box1:Top", [0.0, 0.0]);
    assert!(matches!(
        resolve(&AnnotationKind::ChamferNote(n), &|id: u32| (id == 1)
            .then_some((pl, &lines))),
        Err(super::annot::Orphan::Missing(_))
    ));
}

/// A view sketch's lines end to end are the section line; construction
/// lines are left out; two pieces or a closed loop are refused.
#[test]
fn view_sketch_line_is_its_chain() {
    use super::view_sketch::{LineError, ViewSketch};
    use crate::sketch::Style;
    let pts = [[0.0, 30.0], [0.0, -10.0], [20.0, -10.0], [20.0, -30.0]];
    let mut s = ViewSketch::from_line(&pts);
    assert_eq!(s.line().unwrap(), pts.to_vec());
    // Its direction is the first line's, whichever end the walk finds.
    let mut back = pts;
    back.reverse();
    assert_eq!(ViewSketch::from_line(&back).line().unwrap(), back.to_vec());
    let c = s.0.add_line(Point2::new(50.0, 0.0), Point2::new(60.0, 0.0));
    s.0.set_style(c, Style::Construction).unwrap();
    assert_eq!(s.line().unwrap().len(), 4, "construction left out");
    s.0.set_style(c, Style::Normal).unwrap();
    assert_eq!(s.line(), Err(LineError::NotOneChain));
    assert_eq!(ViewSketch::default().line(), Err(LineError::Empty));
    // Saved and read back the same.
    let json = serde_json::to_string(&s).unwrap();
    let back: ViewSketch = serde_json::from_str(&json).unwrap();
    assert_eq!(back, s);
}

/// A section line set from its sketch keeps the sketch; moving the line
/// (grips, model ties) moves the sketch's points with it.
#[test]
fn section_sketch_follows_the_line() {
    use super::view_sketch::ViewSketch;
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Top,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let s = d
        .add_section_view(b, [-40.0, 0.0], [40.0, 0.0], [150.0, 60.0])
        .unwrap();
    let pts = [[0.0, 30.0], [0.0, -10.0], [20.0, -10.0]];
    d.set_section_sketch(s, ViewSketch::from_line(&pts), None)
        .unwrap();
    let kind = |d: &DrawingDocument| d.sheet().unwrap().view(s).unwrap().kind.clone();
    assert_eq!(kind(&d).section_line().unwrap(), pts.to_vec());
    let moved = [[5.0, 30.0], [5.0, -10.0], [20.0, -10.0]];
    d.set_section_line(s, &moved, None);
    let ViewKind::Section { sketch, .. } = kind(&d) else {
        panic!("a section");
    };
    assert_eq!(sketch.unwrap().line().unwrap(), moved.to_vec());
    // An empty sketch is refused and changes nothing.
    assert!(
        d.set_section_sketch(s, ViewSketch::default(), None)
            .is_err()
    );
    assert_eq!(kind(&d).section_line().unwrap(), moved.to_vec());
}

/// Detail fences (Inventor's Fence Shape / Cutout Shape): a rectangle cuts
/// lines at its sides, bend lines are cut too (a bend missing the fence is
/// left out), a jagged cut stays within its wander and is the same every
/// time.
#[test]
fn detail_fences_cut_lines_and_bends() {
    use super::hlr::{Fence, JAG, ViewBend, ViewLines, clip_fence};
    let bend = |y: f64| ViewBend {
        centre: [[-50.0, y], [50.0, y]],
        zone: [
            [[-50.0, y - 1.0], [50.0, y - 1.0]],
            [[-50.0, y + 1.0], [50.0, y + 1.0]],
        ],
        up: true,
        angle: 90.0,
        radius: 2.0,
        kfactor: 0.44,
    };
    let lines = ViewLines {
        visible: vec![vec![[-50.0, 0.0], [50.0, 0.0]]],
        visible_src: vec![None],
        bends: vec![bend(2.0), bend(30.0)],
        ..Default::default()
    };
    let rect = Fence {
        center: [0.0, 0.0],
        radius: 10.0,
        half: Some([10.0, 5.0]),
        jagged: false,
    };
    let c = clip_fence(&lines, &rect);
    let l = &c.visible[0];
    close(l[0][0], -10.0, 1e-6, "enters at the left side");
    close(l[l.len() - 1][0], 10.0, 1e-6, "leaves at the right side");
    assert_eq!(c.bends.len(), 1, "the bend at y = 30 misses the fence");
    close(c.bends[0].centre[0][0], -10.0, 1e-6, "bend line cut");
    close(c.bends[0].centre[1][0], 10.0, 1e-6, "bend line cut");
    close(c.bends[0].zone[1][1][0], 10.0, 1e-6, "bend extent cut");
    assert_eq!((c.min, c.max), ([-10.0, -5.0], [10.0, 5.0]));
    // Jagged: within the wander, not at the smooth side, the same twice.
    let jag = Fence {
        jagged: true,
        ..rect
    };
    let j = clip_fence(&lines, &jag);
    let end = j.visible[0][j.visible[0].len() - 1][0];
    assert!(end > 10.0 * (1.0 - JAG) - 1e-6 && end < 10.0 * (1.0 + JAG) + 1e-6);
    assert!((end - 10.0).abs() > 1e-3, "a jagged cut wanders");
    assert_eq!(clip_fence(&lines, &jag), j);
}

/// A detail view made with the command's options keeps them; moving its
/// fence moves the detail's centre; a detail saved before the options read
/// back as before (smooth, full boundary).
#[test]
fn detail_view_options_and_fence_edit() {
    use super::DetailLook;
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Top,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let look = DetailLook {
        rect: Some([8.0, 4.0]),
        ..DetailLook::default()
    };
    let det = d
        .add_detail_view_with(b, [5.0, 0.0], 0.0, look, [300.0, 100.0], 4.0)
        .unwrap();
    let kind = |d: &DrawingDocument| d.sheet().unwrap().view(det).unwrap().kind.clone();
    let ViewKind::Detail {
        rect,
        jagged,
        full_boundary,
        radius,
        ..
    } = kind(&d)
    else {
        panic!("a detail");
    };
    assert_eq!(
        (rect, jagged, full_boundary, radius),
        (Some([8.0, 4.0]), true, false, 8.0)
    );
    assert!(d.set_detail_fence(det, [20.0, 3.0], 0.0, Some([6.0, 6.0])));
    let f = kind(&d).fence().unwrap();
    assert_eq!((f.center, f.half), ([20.0, 3.0], Some([6.0, 6.0])));
    assert!(
        !d.set_detail_fence(det, [0.0, 0.0], 0.0, Some([0.0, 6.0])),
        "no size"
    );
    // The old form: centre and radius only.
    let old: ViewKind =
        serde_json::from_str(r#"{"kind":"Detail","parent":1,"center":[0,0],"radius":5}"#).unwrap();
    let ViewKind::Detail {
        rect,
        jagged,
        full_boundary,
        connection,
        ..
    } = old
    else {
        panic!("a detail");
    };
    assert_eq!(
        (rect, jagged, full_boundary, connection),
        (None, false, true, false)
    );
}

/// A rim next to the silhouette runs almost along the line of sight, so it is classified with
/// the tests of a silhouette: its own wall does not hide it (`hlr_cylinder_silhouettes`), but a
/// wall standing just in front of the whole cylinder still does.
#[test]
fn a_rim_seen_edge_on_behind_a_wall_stays_hidden() {
    use crate::kernel::Transform3;
    let cylinder = primitive(
        PrimitiveKind::Cylinder,
        Point2::new(0.0, 0.0),
        Point2::new(10.0, 0.0),
        30.0,
    );
    let wall = PartDocument::with_box("Box1", [60.0, 60.0, 60.0]).unwrap();
    let wall_model = hlr::part_model(&wall);
    let positions: Vec<_> = wall_model
        .meshes
        .iter()
        .flat_map(|m| m.faces.positions.iter().copied())
        .collect();
    let middle = |f: fn(&crate::kernel::Point3) -> f64| {
        let lo = positions.iter().map(f).fold(f64::MAX, f64::min);
        let hi = positions.iter().map(f).fold(f64::MIN, f64::max);
        (lo + hi) / 2.0
    };
    let centre = [middle(|p| p.x), middle(|p| p.y), middle(|p| p.z)];
    let frame = ViewOrientation::Front.frame();
    // The wall's back face 0.2 mm in front of the cylinder, towards the viewer.
    let at = frame.toward * (30.0 + 10.2);
    let shift =
        Transform3::translation(at.x - centre[0], at.y - centre[1], at.z + 15.0 - centre[2]);
    let vm = hlr::assembly_model(
        &[
            hlr::Instance {
                id: 1,
                sub: Vec::new(),
                transform: Transform3::identity(),
                model: std::sync::Arc::new(hlr::part_model(&cylinder)),
            },
            hlr::Instance {
                id: 2,
                sub: Vec::new(),
                transform: shift,
                model: std::sync::Arc::new(wall_model),
            },
        ],
        hlr::Simplify::default(),
    );
    let front = view_lines(&vm, &frame);
    let (w, h) = front.size();
    close(w, 60.0, 1e-6, "only the wall sets the view's size");
    close(h, 60.0, 1e-6, "only the wall sets the view's size");
    let centre = [(front.min[0] + w / 2.0), (front.min[1] + h / 2.0)];
    let inside = |p: &[f64; 2]| (p[0] - centre[0]).abs() < 25.0 && (p[1] - centre[1]).abs() < 25.0;
    let seen: Vec<_> = front
        .visible
        .iter()
        .filter(|l| l.iter().any(inside))
        .collect();
    assert!(seen.is_empty(), "visible through the wall: {seen:?}");
    assert!(
        length(&front.hidden) > 2.0 * 30.0 + 2.0 * 20.0 - 0.2,
        "hidden {}",
        length(&front.hidden)
    );
}

/// Parts inside a subassembly (spec 3.1a) keep their edges apart in an
/// assembly view, and their edges still belong to the top-level occurrence
/// (balloons and parts lists count those).
#[test]
fn nested_parts_name_their_edges_by_path() {
    let part = PartDocument::with_box("Box1", [10.0, 10.0, 10.0]).unwrap();
    let m = std::sync::Arc::new(hlr::part_model(&part));
    let inst = |sub: Vec<u32>, x: f64| hlr::Instance {
        id: 3,
        sub,
        transform: crate::kernel::Transform3::translation(x, 0.0, 0.0),
        model: m.clone(),
    };
    let vm = hlr::assembly_model(
        &[inst(vec![1], 0.0), inst(vec![2], 30.0)],
        hlr::Simplify::default(),
    );
    let names: Vec<&str> = vm.edges.iter().filter_map(|e| e.name.as_deref()).collect();
    let first = names.iter().filter(|n| n.starts_with("o3/s1/")).count();
    let second = names.iter().filter(|n| n.starts_with("o3/s2/")).count();
    assert!(first > 0 && first == second, "{names:?}");
    assert!(names.iter().all(|n| hlr::occurrence_of(n) == Some(3)));
}

/// Break views (spec 4.10), Inventor's numbers for a 200 × 30 × 10 bar seen
/// from the top at 1:1 with a break from x = 60 to 140: the view is
/// 120 + 6 mm wide (the default gap 6 mm; 125 with a 5 mm gap), keeps its
/// centre, nothing is drawn in the removed stretch, and a dimension over
/// the whole bar still reads 200 while its ends lie 126 mm apart.
#[test]
fn break_views_shorten_and_keep_true_values() {
    use super::annot::{Orphan, Placement, resolve};
    use super::brk::{self, BreakOrientation, BreakStyle, ViewBreak};
    let part = PartDocument::with_box("Box1", [200.0, 30.0, 10.0]).unwrap();
    let whole = lines_of(&part, ViewOrientation::Top);
    let (w, h) = whole.size();
    close(w, 200.0, 1e-6, "whole width");
    close(h, 30.0, 1e-6, "whole height");
    let x0 = whole.min[0];
    let b = ViewBreak::new(BreakOrientation::Horizontal, x0 + 140.0, x0 + 60.0);
    assert_eq!(
        (b.from, b.to),
        (x0 + 60.0, x0 + 140.0),
        "taken in either order"
    );
    assert_eq!(
        (b.gap, b.display, b.style),
        (6.0, 5, BreakStyle::Rectangular)
    );
    let broken = brk::apply(&whole, std::slice::from_ref(&b), 1.0);
    let (w, h) = broken.size();
    close(w, 126.0, 1e-9, "broken width (Inventor: 126)");
    close(h, 30.0, 1e-9, "height unchanged");
    let narrow = brk::apply(
        &whole,
        &[ViewBreak {
            gap: 5.0,
            ..b.clone()
        }],
        1.0,
    );
    close(narrow.size().0, 125.0, 1e-9, "gap 5 (Inventor: 125)");
    // A suppressed break leaves the view whole.
    let off = ViewBreak {
        suppressed: true,
        ..b.clone()
    };
    assert_eq!(brk::apply(&whole, std::slice::from_ref(&off), 1.0), whole);
    // At 1:2 the gap stays 6 sheet mm: 120 / 2 + 6 = 66 mm on the sheet.
    close(
        brk::apply(&whole, std::slice::from_ref(&b), 0.5).size().0 * 0.5,
        66.0,
        1e-9,
        "1:2",
    );
    for p in broken.visible.iter().chain(&broken.hidden).flatten() {
        assert!(
            !broken.breaks.removed(*p),
            "a point in the removed stretch: {p:?}"
        );
    }
    assert_eq!(
        broken.visible.len(),
        whole.visible.len() + 2,
        "the two long edges each cut in two"
    );
    let pl = Placement {
        position: [200.0, 90.0],
        scale: 1.0,
        center: broken.center(),
        breaks: broken.breaks,
    };
    let (a, z) = (pl.to_sheet(broken.min), pl.to_sheet(broken.max));
    close(a[0], 137.0, 1e-9, "left end on the sheet (Inventor: 137)");
    close(z[0], 263.0, 1e-9, "right end on the sheet (Inventor: 263)");
    close((a[1] + z[1]) * 0.5, 90.0, 1e-9, "centre kept");
    // Sheet → view and back, a point in the gap going to the stretch's end.
    let q = [x0 + 150.0, whole.min[1] + 5.0];
    let back = pl.to_view(pl.to_sheet(q));
    close(back[0], q[0], 1e-9, "round trip x");
    close(back[1], q[1], 1e-9, "round trip y");
    close(
        pl.to_view([199.0, 90.0])[0],
        x0 + 60.0,
        1e-9,
        "gap, left half",
    );
    close(
        pl.to_view([201.0, 90.0])[0],
        x0 + 140.0,
        1e-9,
        "gap, right half",
    );
    // A dimension over the whole bar.
    let e = broken
        .edges
        .iter()
        .find(|e| e.straight && e.visible && ((e.b[0] - e.a[0]).abs() - 200.0).abs() < 1e-6)
        .expect("a 200 mm edge");
    let name = e.name.clone().expect("named edge");
    let dim = AnnotationKind::Dimension(Dimension {
        shift: 0.0,
        c: None,
        arrows: Default::default(),
        radial: Default::default(),
        hide_ext: [false; 2],
        dim: DimKind::Horizontal,
        a: PointRef {
            view: 1,
            edge: name.clone(),
            role: PointRole::Start,
            other: None,
        },
        b: Some(PointRef {
            view: 1,
            edge: name.clone(),
            role: PointRole::End,
            other: None,
        }),
        text: [0.0, 30.0],
        precision: 2,
        format: Default::default(),
    });
    let view = |v: u32| (v == 1).then_some((pl, &broken));
    let s = resolve(&dim, &view).unwrap();
    close(
        s.value.unwrap(),
        200.0,
        1e-9,
        "the true length (Inventor: 200)",
    );
    let xs: Vec<f64> = s
        .prims
        .iter()
        .filter_map(|p| match p {
            super::sheet::Prim::Line { a, b, .. } => Some([a[0], b[0]]),
            _ => None,
        })
        .flatten()
        .collect();
    let span =
        xs.iter().copied().fold(f64::MIN, f64::max) - xs.iter().copied().fold(f64::MAX, f64::min);
    assert!(span < 130.0, "drawn across the shortened view: {span}");
    // An end in a removed stretch hides the dimension.
    let end = brk::apply(
        &whole,
        &[
            b.clone(),
            ViewBreak::new(BreakOrientation::Horizontal, x0 + 150.0, x0 + 210.0),
        ],
        1.0,
    );
    let pl2 = Placement {
        center: end.center(),
        breaks: end.breaks,
        ..pl
    };
    assert_eq!(
        resolve(&dim, &|v: u32| (v == 1).then_some((pl2, &end))),
        Err(Orphan::Broken)
    );
}

/// Breaks refuse empty and overlapping stretches; cut faces are split into
/// closed loops; the break lines sit at both piece ends; files without
/// breaks keep no `breaks` key and breaks survive a save.
#[test]
fn breaks_check_clip_and_save() {
    use super::brk::{self, BreakError, BreakMap, BreakOrientation, BreakStyle, ViewBreak};
    let b = ViewBreak::new(BreakOrientation::Horizontal, 10.0, 20.0);
    assert_eq!(
        brk::check(
            &ViewBreak::new(BreakOrientation::Horizontal, 5.0, 5.0),
            &[],
            None
        ),
        Err(BreakError::Empty)
    );
    let over = ViewBreak::new(BreakOrientation::Horizontal, 15.0, 30.0);
    assert_eq!(
        brk::check(&over, std::slice::from_ref(&b), None),
        Err(BreakError::Overlaps)
    );
    assert_eq!(
        brk::check(&over, std::slice::from_ref(&b), Some(0)),
        Ok(()),
        "editing itself"
    );
    let across = ViewBreak::new(BreakOrientation::Vertical, 15.0, 30.0);
    assert_eq!(
        brk::check(&across, std::slice::from_ref(&b), None),
        Ok(()),
        "other axis"
    );
    let map = BreakMap::new(std::slice::from_ref(&b), 1.0);
    let square = vec![[0.0, 0.0], [30.0, 0.0], [30.0, 5.0], [0.0, 5.0], [0.0, 0.0]];
    let loops = map.clip_loop(&square);
    assert_eq!(loops.len(), 2, "one loop per piece");
    for lp in &loops {
        assert_eq!(lp.first(), lp.last(), "closed");
        for p in lp {
            assert!(!map.removed(*p));
        }
    }
    let line = vec![[0.0, 1.0], [12.0, 1.0], [30.0, 1.0]];
    let pieces = map.clip_polyline(&line);
    assert_eq!(
        pieces,
        vec![
            vec![[0.0, 1.0], [10.0, 1.0]],
            vec![[20.0, 1.0], [30.0, 1.0]]
        ]
    );
    // Break lines: two per break, Structural with its symbols past the span.
    let ends = [([0.0, 0.0], [0.0, 30.0]), ([6.0, 0.0], [6.0, 30.0])];
    let rect = brk::break_lines(&b, ends);
    assert_eq!(rect.len(), 2);
    let st = ViewBreak {
        style: BreakStyle::Structural,
        symbols: 3,
        ..b.clone()
    };
    let lines = brk::break_lines(&st, ends);
    assert_eq!(lines[0].len(), 2 + 4 * 3, "three Z symbols");
    assert!(
        lines[0][0][1] < 0.0 && lines[0].last().unwrap()[1] > 30.0,
        "past the geometry"
    );
    // Saved with the view, absent when there is none.
    let mut d = DrawingDocument::default();
    let v = d
        .add_base_view(
            model(),
            ViewOrientation::Top,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    assert!(!serde_json::to_string(&d).unwrap().contains("breaks"));
    assert_eq!(d.add_break(v, b.clone()), Ok(0));
    assert_eq!(d.add_break(v, over.clone()), Err(BreakError::Overlaps));
    let text = serde_json::to_string(&d).unwrap();
    let back: DrawingDocument = serde_json::from_str(&text).unwrap();
    assert_eq!(
        back.sheet().unwrap().view(v).unwrap().breaks,
        vec![b.clone()]
    );
    assert!(d.remove_break(v, 0));
    assert!(d.sheet().unwrap().view(v).unwrap().breaks.is_empty());
}

/// Break Out (spec 4.11): a 60 × 40 × 10 plate with a Ø10 hole, seen from
/// the top, a 20 × 20 profile round the hole. From Point on the top face
/// with depth 4 cuts at z = 6: the cut face inside the profile is hatched
/// (400 − 25π mm²), the hole shows through it, the profile is drawn and the
/// plate outside it stays. Through Part leaves nothing inside the profile.
#[test]
fn break_out_cuts_inside_the_profile() {
    use super::{BreakOut, BreakOutDepth};
    let part = plate_with_hole_at([15.0, 0.0]);
    let mut d = DrawingDocument::default();
    let v = d
        .add_base_view(
            model(),
            ViewOrientation::Top,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let lines_now = |d: &DrawingDocument| {
        let sheet = d.sheet().unwrap().clone();
        let LinesJob::Model { frame, aligned, .. } = d.lines_job(&sheet, v).unwrap() else {
            panic!("a model job");
        };
        super::hlr::view_lines_with(&part_model(&part), &frame, aligned.as_deref())
    };
    let whole = lines_now(&d);
    let (c, r) = whole
        .edges
        .iter()
        .find_map(|e| e.circle)
        .expect("the hole seen face-on");
    close(r, 5.0, 1e-6, "hole radius");
    let rect = vec![
        [c[0] - 10.0, c[1] - 10.0],
        [c[0] + 10.0, c[1] - 10.0],
        [c[0] + 10.0, c[1] + 10.0],
        [c[0] - 10.0, c[1] + 10.0],
    ];
    let top = [15.0, 0.0, 10.0];
    let out = BreakOut {
        profile: vec![rect.clone()],
        depth: BreakOutDepth::FromPoint {
            point: top,
            depth: 4.0,
            hole: None,
        },
        section_all: false,
        sketch: Some(Box::new(super::view_sketch::ViewSketch::from_line(&rect))),
        suppressed: false,
    };
    assert_eq!(d.add_break_out(v, out.clone()), Some(0));
    // The break out under a point of its profile (the right-click menu).
    let outs = &d.sheet().unwrap().view(v).unwrap().break_outs;
    assert_eq!(BreakOut::under(outs, c), Some(0));
    assert_eq!(BreakOut::under(outs, [c[0] + 30.0, c[1]]), None);
    let cut = lines_now(&d);
    // The hatched area, sampled on a 0.25 mm grid (even-odd over the loops).
    let hatched = |l: &super::hlr::ViewLines| {
        let mut n = 0usize;
        let s = 0.25;
        let (x0, y0) = (c[0] - 10.0, c[1] - 10.0);
        for i in 0..80 {
            for j in 0..80 {
                let q = [x0 + (i as f64 + 0.5) * s, y0 + (j as f64 + 0.5) * s];
                let k = l
                    .section
                    .iter()
                    .filter(|lp| super::hlr::inside_loop(lp, q))
                    .count();
                n += k % 2;
            }
        }
        n as f64 * s * s
    };
    let a = hatched(&cut);
    close(
        a,
        400.0 - 25.0 * std::f64::consts::PI,
        3.0,
        "cut face round the hole",
    );
    let near = |l: &super::hlr::ViewLines, p: [f64; 2]| {
        l.visible
            .iter()
            .flatten()
            .any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 0.3)
    };
    assert!(near(&cut, [c[0] + 5.0, c[1]]), "the hole's rim at the cut");
    assert!(near(&cut, rect[2]), "the profile drawn");
    assert!(
        near(&cut, [whole.min[0], whole.min[1]]),
        "the plate outside"
    );
    // Through Part: nothing inside the profile but its own lines.
    let through = BreakOut {
        depth: BreakOutDepth::ThroughPart,
        ..out.clone()
    };
    assert!(d.set_break_out(v, 0, through));
    let gone = lines_now(&d);
    assert_eq!(hatched(&gone), 0.0, "no material left to cut");
    assert!(
        !near(&gone, [c[0] + 5.0, c[1]]),
        "the hole is gone with the rest"
    );
    assert!(near(&gone, rect[0]));
    // Saved with the view; deleting it makes the view whole.
    let text = serde_json::to_string(&d).unwrap();
    let back: DrawingDocument = serde_json::from_str(&text).unwrap();
    assert_eq!(
        back.sheet().unwrap().view(v).unwrap().break_outs,
        d.sheet().unwrap().view(v).unwrap().break_outs,
        "profile, depth and sketch saved"
    );
    assert!(d.remove_break_out(v, 0));
    assert!(!serde_json::to_string(&d).unwrap().contains("break_outs"));
    assert_eq!(lines_now(&d), whole);
}

/// Break Out › To Hole: the cut goes through the axis of a hole seen from
/// the side (a front view of a box with a clearance hole drilled from the
/// top); a hole seen face-on (the top view) is refused.
#[test]
fn break_out_to_hole_cuts_through_the_axis() {
    use super::{BreakOut, BreakOutDepth, break_out_hole_point};
    use crate::kernel::Point3;
    use crate::part::hole::HoleCenter;
    use crate::part::standards::Standards;
    use crate::part::{FastenerFit, HoleFeature, HoleSpec};
    let t = Standards::builtin();
    let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).unwrap();
    let (i, ids) = part
        .create_hole_sketch("Box1:Top", &[Point3::new(30.0, 25.0, 20.0)])
        .unwrap();
    let mut def =
        HoleFeature::new(HoleSpec::clearance(&t, "ISO 273", "M6", FastenerFit::Normal).unwrap());
    def.sketch = part.sketches[i].id.clone();
    def.centers = ids.into_iter().map(HoleCenter::Point).collect();
    part.add_hole(def).unwrap();
    let h = part.holes()[0].clone();
    let top = ViewOrientation::Top.frame();
    assert!(break_out_hole_point(&h, &top).is_err(), "seen face-on");
    let mut d = DrawingDocument::default();
    let v = d
        .add_base_view(
            model(),
            ViewOrientation::Front,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let frame = d.frame_of(d.sheet().unwrap(), v).unwrap();
    let p = break_out_hole_point(&h, &frame).unwrap();
    let axis = frame.depth(&Point3::new(p[0], p[1], p[2]));
    close(
        axis,
        frame.depth(&Point3::new(30.0, 25.0, 0.0)),
        1e-9,
        "the axis' depth",
    );
    // A profile round the hole in the front view, cut at its axis.
    let c = frame.project(&Point3::new(30.0, 25.0, 10.0));
    let rect = vec![
        [c[0] - 8.0, c[1] - 12.0],
        [c[0] + 8.0, c[1] - 12.0],
        [c[0] + 8.0, c[1] + 12.0],
        [c[0] - 8.0, c[1] + 12.0],
    ];
    let out = BreakOut {
        profile: vec![rect],
        depth: BreakOutDepth::FromPoint {
            point: p,
            depth: 0.0,
            hole: Some(h.key()),
        },
        section_all: false,
        sketch: None,
        suppressed: false,
    };
    assert_eq!(
        out.cut(&frame, &|_| None).unwrap().depth,
        axis,
        "To Hole cuts at the axis"
    );
    d.add_break_out(v, out.clone()).unwrap();
    let sheet = d.sheet().unwrap().clone();
    let LinesJob::Model { frame, aligned, .. } = d.lines_job(&sheet, v).unwrap() else {
        panic!("a model job");
    };
    let l = super::hlr::view_lines_with(&part_model(&part), &frame, aligned.as_deref());
    // The cut face: the profile's 16 × 20 of material (the box's top is
    // at the profile's middle + 10) less the bore's Ø6.6 strip.
    let cut: f64 = l.section.iter().map(|lp| area(lp)).sum();
    close(
        cut,
        16.0 * 20.0 - 6.6 * 20.0,
        4.0,
        "the cut face beside the bore",
    );
    // Suppressed: the view is drawn whole, the break out kept.
    assert!(d.suppress_break(v, true, 0, true));
    assert!(!d.suppress_break(v, true, 0, true), "already suppressed");
    let sheet = d.sheet().unwrap().clone();
    let LinesJob::Model { frame, aligned, .. } = d.lines_job(&sheet, v).unwrap() else {
        panic!("a model job");
    };
    let l = super::hlr::view_lines_with(&part_model(&part), &frame, aligned.as_deref());
    assert!(l.section.is_empty(), "nothing cut while suppressed");
    assert_eq!(BreakOut::under(&sheet.view(v).unwrap().break_outs, c), None);
    // An old build reads it as From Point at depth 0: the same cut.
    let text = serde_json::to_string(&out).unwrap();
    assert!(text.contains("\"hole\""));
    let back: BreakOut = serde_json::from_str(&text).unwrap();
    assert_eq!(back, out);
}

/// Break Out › To Sketch: a line sketched in the front view, falling from
/// z = 20 at x = -30 to z = 0 at x = 30, cuts the top view's break out at a
/// slant: inside a profile over x in -20..10 the plane is inside the 10 mm
/// plate only where x > 0, so the cut face seen from the top is 10 × 20.
#[test]
fn break_out_to_sketch_cuts_along_the_line() {
    use super::{BreakOut, BreakOutDepth, break_out_sketch_plane};
    let part = plate_with_hole_at([20.0, 8.0]);
    let mut d = DrawingDocument::default();
    let top = d
        .add_base_view(
            model(),
            ViewOrientation::Top,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let front = d
        .add_base_view(
            model(),
            ViewOrientation::Front,
            [150.0, 250.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let sheet = d.sheet().unwrap().clone();
    let (ft, ff) = (
        d.frame_of(&sheet, top).unwrap(),
        d.frame_of(&sheet, front).unwrap(),
    );
    let on_front = |x: f64, z: f64| ff.project(&crate::kernel::Point3::new(x, 0.0, z));
    let line = [on_front(-30.0, 20.0), on_front(30.0, 0.0)];
    // The plane seen from the top: z = 10 - x / 3.
    let (depth, slope) = break_out_sketch_plane(line, &ff, &ft).unwrap();
    let z_at = |x: f64, y: f64| {
        let q = ft.project(&crate::kernel::Point3::new(x, y, 0.0));
        let p = ft.right * q[0]
            + ft.up * q[1]
            + ft.toward * (depth + slope[0] * q[0] + slope[1] * q[1]);
        p.z
    };
    close(z_at(-30.0, 0.0), 20.0, 1e-9, "the plane at x = -30");
    close(z_at(30.0, 5.0), 0.0, 1e-9, "the plane at x = 30");
    // Seen edge-on from the front view itself: refused.
    assert!(break_out_sketch_plane(line, &ff, &ff).is_err());
    let corner = |x: f64, y: f64| ft.project(&crate::kernel::Point3::new(x, y, 0.0));
    let rect = vec![
        corner(-20.0, -10.0),
        corner(10.0, -10.0),
        corner(10.0, 10.0),
        corner(-20.0, 10.0),
    ];
    let out = BreakOut {
        profile: vec![rect],
        depth: BreakOutDepth::ToSketch {
            view: front,
            line,
            sketch: None,
        },
        section_all: false,
        sketch: None,
        suppressed: false,
    };
    d.add_break_out(top, out.clone()).unwrap();
    let sheet = d.sheet().unwrap().clone();
    let LinesJob::Model { frame, aligned, .. } = d.lines_job(&sheet, top).unwrap() else {
        panic!("a model job");
    };
    let l = super::hlr::view_lines_with(&part_model(&part), &frame, aligned.as_deref());
    let cut: f64 = l.section.iter().map(|lp| area(lp)).sum();
    close(
        cut,
        10.0 * 20.0,
        2.0,
        "the slanted cut face seen from the top",
    );
    // The sketch's view deleted: the view is drawn whole.
    let mut gone = d.clone();
    gone.sheet_mut().unwrap().views.retain(|v| v.id != front);
    let sheet = gone.sheet().unwrap().clone();
    let LinesJob::Model { frame, aligned, .. } = gone.lines_job(&sheet, top).unwrap() else {
        panic!("a model job");
    };
    let l = super::hlr::view_lines_with(&part_model(&part), &frame, aligned.as_deref());
    assert!(l.section.is_empty());
    let text = serde_json::to_string(&out).unwrap();
    assert_eq!(serde_json::from_str::<BreakOut>(&text).unwrap(), out);
}

#[test]
fn a_projected_view_follows_the_representations_of_its_base() {
    let mut d = DrawingDocument::default();
    let model = crate::document::DocRef::local(crate::document::DocumentId::new_random());
    let base = d
        .add_base_view(
            model,
            ViewOrientation::Front,
            [100.0, 100.0],
            1.0,
            ViewStyle::default(),
        )
        .unwrap();
    let reps = ViewReps {
        view: Some(2),
        position: Some(1),
        variant: None,
    };
    d.sheet_mut().unwrap().view_mut(base).unwrap().reps = reps;
    let top = d.add_projected_view(base, [100.0, 200.0]).unwrap();
    let sheet = d.sheet().unwrap().clone();
    assert_eq!(d.reps_of(&sheet, top), reps);
    let LinesJob::Model { reps: got, .. } = d.lines_job(&sheet, top).unwrap() else {
        panic!("a model job");
    };
    assert_eq!(got, reps);
    // Saved only when chosen.
    let v = sheet.view(top).unwrap();
    assert!(!serde_json::to_string(v).unwrap().contains("reps"));
}

// ---- drawing sketches and Draft View (spec 4.12) ------------------------------

/// A sketch with a 30 x 20 rectangle from (x, y), a centreline and a
/// construction circle (the last two: one shown as a chain, one only while
/// editing).
fn rect_sketch(x: f64, y: f64) -> view_sketch::ViewSketch {
    let mut s = view_sketch::ViewSketch::default();
    let sk = &mut s.0;
    let p: Vec<_> = [[x, y], [x + 30.0, y], [x + 30.0, y + 20.0], [x, y + 20.0]]
        .iter()
        .map(|q| sk.add_point(Point2::new(q[0], q[1])))
        .collect();
    for k in 0..4 {
        sk.add_line_between(p[k], p[(k + 1) % 4]).unwrap();
    }
    let a = sk.add_point(Point2::new(x - 5.0, y + 10.0));
    let b = sk.add_point(Point2::new(x + 35.0, y + 10.0));
    let c = sk.add_line_between(a, b).unwrap();
    sk.set_style(c, crate::sketch::Style::Centerline).unwrap();
    let o = sk.add_point(Point2::new(x + 15.0, y + 10.0));
    let circle = sk.add_circle_at(o, 4.0).unwrap();
    sk.set_style(circle, crate::sketch::Style::Construction)
        .unwrap();
    s
}

/// Sheet and view sketches: added with their own names and ids (never
/// reused), edited, hidden, deleted; a view's go with the view; they survive
/// a save; `fix` keeps the next id above every sketch.
#[test]
fn drawing_sketches_live_on_sheets_and_views() {
    let mut d = DrawingDocument::default();
    let v = d
        .add_base_view(
            model(),
            ViewOrientation::Front,
            [100.0, 100.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let a = d.add_sketch(None, rect_sketch(10.0, 10.0)).unwrap();
    let b = d.add_sketch(Some(v), rect_sketch(0.0, 0.0)).unwrap();
    let c = d
        .add_sketch(Some(v), view_sketch::ViewSketch::default())
        .unwrap();
    assert_eq!((a, b, c), (1, 2, 3));
    let sheet = d.sheet().unwrap();
    assert_eq!(sheet.sketches[0].name, "Sketch1");
    let names: Vec<&str> = sheet
        .view(v)
        .unwrap()
        .sketches
        .iter()
        .map(|k| k.name.as_str())
        .collect();
    assert_eq!(names, ["Sketch1", "Sketch2"]);
    assert_eq!(d.find_sketch(b).map(|(o, _)| o), Some(Some(v)));
    assert_eq!(d.find_sketch(a).map(|(o, _)| o), Some(None));
    assert!(
        d.add_sketch(Some(99), view_sketch::ViewSketch::default())
            .is_none()
    );

    // Edit, hide, delete.
    assert!(d.set_sketch(c, rect_sketch(5.0, 5.0)));
    assert_eq!(d.find_sketch(c).unwrap().1.sketch, rect_sketch(5.0, 5.0));
    assert!(d.set_sketch_visible(a, false));
    assert!(!d.find_sketch(a).unwrap().1.visible);
    assert!(d.remove_sketch(c));
    assert!(!d.remove_sketch(c));
    assert!(!d.set_sketch(c, view_sketch::ViewSketch::default()));
    // A new one takes a new id, never the deleted one's.
    assert_eq!(
        d.add_sketch(Some(v), view_sketch::ViewSketch::default()),
        Some(4)
    );

    // Saved and read back.
    let json = serde_json::to_string(&d).unwrap();
    let mut back: DrawingDocument = serde_json::from_str(&json).unwrap();
    assert_eq!(back.sheets[0].sketches, d.sheets[0].sketches);
    assert_eq!(
        back.sheets[0].views[0].sketches,
        d.sheets[0].views[0].sketches
    );
    back.next_sketch_id = 1;
    back.fix();
    assert_eq!(back.next_sketch_id, 5);

    // A drawing from before sketches reads with none.
    let mut old: serde_json::Value = serde_json::from_str(&json).unwrap();
    old.as_object_mut().unwrap().remove("next_sketch_id");
    old["sheets"][0].as_object_mut().unwrap().remove("sketches");
    old["sheets"][0]["views"][0]
        .as_object_mut()
        .unwrap()
        .remove("sketches");
    let mut old: DrawingDocument = serde_json::from_value(old).unwrap();
    old.fix();
    assert!(old.sheets[0].sketches.is_empty() && old.sheets[0].views[0].sketches.is_empty());
    assert_eq!(old.next_sketch_id, 1);

    // Deleting the view takes its sketches.
    d.delete_view(v);
    assert!(d.find_sketch(b).is_none());
    assert!(d.find_sketch(a).is_some());
}

/// A finished sketch shows its normal curves solid and its centrelines as
/// chain lines; construction geometry only while editing.
#[test]
fn drawing_sketch_curves() {
    let k = view_sketch::DrawingSketch {
        id: 1,
        name: "Sketch1".into(),
        visible: true,
        sketch: rect_sketch(0.0, 0.0),
        texts: Vec::new(),
    };
    let c = k.curves();
    let solid = c
        .iter()
        .filter(|(_, l)| *l == view_sketch::CurveLook::Solid)
        .count();
    let chain = c
        .iter()
        .filter(|(_, l)| *l == view_sketch::CurveLook::Chain)
        .count();
    assert_eq!((solid, chain), (4, 1));
    let (lo, hi) = k.extent().unwrap();
    assert_eq!((lo, hi), ([-5.0, 0.0], [35.0, 20.0]));
    // Arcs follow their sweep: a quarter from (10, 0) to (0, 10).
    let mut s = view_sketch::ViewSketch::default();
    let o = s.0.add_point(Point2::new(0.0, 0.0));
    let a = s.0.add_point(Point2::new(10.0, 0.0));
    let b = s.0.add_point(Point2::new(0.0, 10.0));
    s.0.add_arc(o, a, b).unwrap();
    let arc = view_sketch::DrawingSketch { sketch: s, ..k };
    let pts = &arc.curves()[0].0;
    assert!(pts.iter().all(|p| p[0] >= -1e-9 && p[1] >= -1e-9));
    close(
        (pts[pts.len() / 2][0]).hypot(pts[pts.len() / 2][1]),
        10.0,
        1e-9,
        "on the arc",
    );
}

/// The display list draws sketches on the Sketch Geometry layer: the
/// sheet's at their sheet points, a view's through the view's placement
/// (scale 2 about its anchor); hidden sketches, a layer turned off and the
/// sketch being edited are left out.
#[test]
fn drawing_sketches_in_the_display_list() {
    let mut d = DrawingDocument::default();
    let v = d.add_draft_view([200.0, 150.0], 2.0, None, false).unwrap();
    d.add_sketch(None, rect_sketch(10.0, 10.0)).unwrap();
    let in_view = d.add_sketch(Some(v), rect_sketch(0.0, 0.0)).unwrap();
    fn draft_lines_of(doc: &DrawingDocument, id: u32) -> Option<Arc<super::hlr::ViewLines>> {
        doc.draft_lines(doc.sheet()?, id).map(Arc::new)
    }
    let list = |doc: &DrawingDocument, skip: Option<u32>| {
        let l = |id: u32| draft_lines_of(doc, id);
        let placed = super::render::placements(doc, 0, &l);
        let view = |id: u32| placed.get(&id).map(|(pl, _, l)| (*pl, l.as_ref()));
        super::render::sketch_prims(doc, 0, &view, skip)
    };
    let paths = |prims: &[Prim]| -> Vec<Vec<[f64; 2]>> {
        prims
            .iter()
            .filter_map(|p| match p {
                Prim::Path { pts, .. } => Some(pts.clone()),
                _ => None,
            })
            .collect()
    };
    let prims = list(&d, None);
    assert!(matches!(prims.first(), Some(Prim::Pen { .. })));
    let p = paths(&prims);
    assert_eq!(p.len(), 8, "four lines of each rectangle");
    assert!(
        p.contains(&vec![[10.0, 10.0], [40.0, 10.0]]),
        "sheet sketch as drawn"
    );
    // The draft view's origin at its position, model mm × 2.
    assert!(p.contains(&vec![[200.0, 150.0], [260.0, 150.0]]), "{p:?}");
    let chains = prims
        .iter()
        .filter(|p| matches!(p, Prim::Center { chain: true, .. }))
        .count();
    assert_eq!(chains, 2);
    let w = d.styles.layer(&d.styles.defaults.sketch_layer).weight;
    assert!(
        prims
            .iter()
            .all(|p| !matches!(p, Prim::Path { width, .. } if *width != w))
    );
    // Hidden, edited, layer off.
    assert_eq!(paths(&list(&d, Some(in_view))).len(), 4);
    d.set_sketch_visible(in_view, false);
    assert_eq!(paths(&list(&d, None)).len(), 4);
    let name = d.styles.defaults.sketch_layer.clone();
    if let Some(l) = d.styles.layers.iter_mut().find(|l| l.name == name) {
        l.on = false;
    }
    assert!(list(&d, None).is_empty());
    // The whole sheet's list (screen and PDF) carries them too.
    if let Some(l) = d.styles.layers.iter_mut().find(|l| l.name == name) {
        l.on = true;
    }
    let l = |id: u32| draft_lines_of(&d, id);
    let all = super::render::sheet_list(&d, 0, &|_| String::new(), &l, &Default::default());
    assert!(paths(&all).contains(&vec![[10.0, 10.0], [40.0, 10.0]]));
}

/// A Draft View: no model, its extent follows its sketches about a fixed
/// anchor (sketching does not move what is drawn), a small box while empty;
/// no projected, section or detail view can come from it; Edit View values
/// and the label stay its own.
#[test]
fn draft_views() {
    let mut d = DrawingDocument::default();
    let v = d
        .add_draft_view([150.0, 120.0], 0.5, Some("DRAFT".into()), true)
        .unwrap();
    let sheet = d.sheet().unwrap().clone();
    assert_eq!(d.model_of(&sheet, v), None);
    assert!(d.lines_job(&sheet, v).is_none());
    assert!(d.frame_of(&sheet, v).is_none());
    let empty = d.draft_lines(&sheet, v).unwrap();
    assert_eq!(empty.center(), [0.0, 0.0]);
    assert_eq!(
        (empty.min, empty.max),
        ([-40.0, -30.0], [40.0, 30.0]),
        "40 x 30 on paper"
    );
    d.add_sketch(Some(v), rect_sketch(10.0, 10.0)).unwrap();
    let sheet = d.sheet().unwrap().clone();
    let l = d.draft_lines(&sheet, v).unwrap();
    assert_eq!((l.min, l.max), ([5.0, 10.0], [45.0, 30.0]));
    assert_eq!(l.center(), [0.0, 0.0], "the anchor stays");
    assert!(d.draft_lines(&sheet, 99).is_none());
    // Only views with a model have children.
    assert!(d.add_projected_view(v, [300.0, 120.0]).is_none());
    assert!(
        d.add_section_view(v, [0.0, 0.0], [10.0, 0.0], [150.0, 50.0])
            .is_none()
    );
    assert!(
        d.add_detail_view(v, [0.0, 0.0], 5.0, [300.0, 50.0], 1.0)
            .is_none()
    );
    let view = d.sheet().unwrap().view(v).unwrap();
    assert_eq!(view.parent(), None);
    assert_eq!(view.label_lines(0.5), ["DRAFT", "SCALE 1:2"]);
    // A base view's identifier is the next free one.
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Front,
            [50.0, 50.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    assert_eq!(d.sheet().unwrap().view(b).unwrap().identifier, "VIEW1");
    // The kind reads back.
    let json = serde_json::to_string(&d).unwrap();
    assert!(json.contains(r#""kind":"Draft""#));
    let back: DrawingDocument = serde_json::from_str(&json).unwrap();
    assert_eq!(back.sheets[0].views[0].kind, ViewKind::Draft);
    assert_eq!(back.sheets[0].views[0].sketches.len(), 1);
}

/// A hand-made view for the dimension types of spec 4.14: lines L (0,0)-(40,0)
/// and M (0,0)-(0,30), P parallel to M at x = 60, S upright through (50,0),
/// a quarter arc A of radius 10 about the origin, its long way round B,
/// circles C1 (100,0) r 5 and C2 (130,0) r 10.
fn dim_types_view() -> crate::drawing::hlr::ViewLines {
    use crate::drawing::hlr::{ViewEdge, ViewLines};
    let edge = |name: &str, a: [f64; 2], b: [f64; 2], circle: Option<([f64; 2], f64)>| ViewEdge {
        name: Some(name.into()),
        a,
        b,
        circle,
        full_circle: circle.is_some() && a == b,
        straight: circle.is_none(),
        visible: true,
        note: None,
        hole: None,
    };
    let s = 10.0 * 0.5f64.sqrt();
    let o = ([0.0, 0.0], 10.0);
    ViewLines {
        edges: vec![
            edge("L", [0.0, 0.0], [40.0, 0.0], None),
            edge("M", [0.0, 0.0], [0.0, 30.0], None),
            edge("P", [60.0, 0.0], [60.0, 30.0], None),
            edge("S", [50.0, -10.0], [50.0, 10.0], None),
            edge("A", [10.0, 0.0], [0.0, 10.0], Some(o)),
            edge("B", [10.0, 0.0], [0.0, 10.0], Some(o)),
            edge("C1", [105.0, 0.0], [105.0, 0.0], Some(([100.0, 0.0], 5.0))),
            edge("C2", [140.0, 0.0], [140.0, 0.0], Some(([130.0, 0.0], 10.0))),
        ],
        visible: vec![
            vec![[10.0, 0.0], [s, s], [0.0, 10.0]],
            vec![[10.0, 0.0], [-s, -s], [0.0, 10.0]],
        ],
        visible_src: vec![Some(4), Some(5)],
        ..Default::default()
    }
}

/// How many lines and which arrowheads a circle's dimension draws.
fn radial_prims(kind: DimKind, radial: super::annot::RadialLayout) -> Vec<Prim> {
    use super::annot::{Placement, resolve};
    let lines = dim_types_view();
    let pl = Placement {
        position: [0.0, 0.0],
        scale: 2.0,
        center: lines.center(),
        breaks: lines.breaks,
    };
    let d = Dimension {
        dim: kind,
        a: PointRef {
            view: 1,
            edge: "C2".into(),
            role: PointRole::Center,
            other: None,
        },
        b: None,
        c: None,
        text: [70.0, 50.0],
        precision: 2,
        format: Default::default(),
        shift: 0.0,
        arrows: Default::default(),
        radial,
        hide_ext: [false; 2],
    };
    let view = |v: u32| (v == 1).then_some((pl, &lines));
    match resolve(&AnnotationKind::Dimension(d), &view) {
        Ok(s) => s.prims,
        Err(e) => panic!("{e:?}"),
    }
}

/// Linear Diametric: the line runs from the outline's arrowhead to the far
/// end of the text, wherever the text is (spec 4.14).
#[test]
fn linear_diametric_runs_from_the_outline_to_the_text() {
    use super::annot::{Placement, resolve};
    let lines = dim_types_view();
    let pl = Placement {
        position: [0.0, 0.0],
        scale: 1.0,
        center: lines.center(),
        breaks: lines.breaks,
    };
    let axis = pl.to_sheet([0.0, 0.0])[0];
    let outline = pl.to_sheet([60.0, 0.0])[0];
    let y = 200.0;
    let span_at = |x: f64| {
        let end = |edge: &str| PointRef {
            view: 1,
            edge: edge.into(),
            role: PointRole::Start,
            other: None,
        };
        let d = Dimension {
            dim: DimKind::LinearDiameter,
            a: end("M"),
            b: Some(end("P")),
            c: None,
            text: [x, y],
            precision: 2,
            format: Default::default(),
            shift: 0.0,
            arrows: Default::default(),
            radial: Default::default(),
            hide_ext: [false; 2],
        };
        let view = |v: u32| (v == 1).then_some((pl, &lines));
        let shown = match resolve(&AnnotationKind::Dimension(d), &view) {
            Ok(s) => s,
            Err(e) => panic!("{e:?}"),
        };
        close(
            shown.value.unwrap_or(0.0),
            120.0,
            1e-9,
            "twice the distance",
        );
        let mut range = (f64::MAX, f64::MIN);
        for p in &shown.prims {
            if let Prim::Line { a, b, .. } = p
                && (a[1] - y).abs() < 1e-9
                && (b[1] - y).abs() < 1e-9
            {
                range = (range.0.min(a[0].min(b[0])), range.1.max(a[0].max(b[0])));
            }
        }
        range
    };
    // Past the outline: the line stays outside, on the text's side.
    let (lo, hi) = span_at(outline + 30.0);
    close(lo, outline, 1e-9, "starts on the outline");
    assert!(hi > outline + 30.0);
    // Between: it stops at the text, short of the axis.
    let (lo, hi) = span_at(outline - 20.0);
    close(hi, outline, 1e-9, "ends on the outline");
    assert!(lo < outline - 20.0 && lo > axis);
    // Past the axis: it crosses the axis up to the text.
    let (lo, hi) = span_at(axis - 20.0);
    close(hi, outline, 1e-9, "from the outline");
    assert!(lo < axis - 20.0);
}

fn line_count(p: &[Prim]) -> usize {
    p.iter().filter(|x| matches!(x, Prim::Line { .. })).count()
}

#[test]
fn radial_layouts_of_spec_4_14_part_2() {
    use super::annot::RadialLayout as R;
    let plain = R::default();
    assert!(!plain.inside && plain.single && !plain.from_center);
    let one = R {
        single: false,
        ..plain
    };
    let inside = R {
        inside: true,
        ..plain
    };
    // A diameter's second line (its far side) appears only without the
    // single line; the first is the leader, then the shoulder.
    let d0 = line_count(&radial_prims(DimKind::Diameter, plain));
    let d1 = line_count(&radial_prims(DimKind::Diameter, one));
    assert_eq!(d1, d0 + 1);
    let through = R {
        inside: true,
        single: false,
        ..plain
    };
    assert_eq!(line_count(&radial_prims(DimKind::Diameter, through)), d0);
    // Radius: Arrowheads Inside changes where the leader starts, not the count.
    assert_eq!(
        line_count(&radial_prims(DimKind::Radius, plain)),
        line_count(&radial_prims(DimKind::Radius, inside))
    );
    assert_ne!(
        format!("{:?}", radial_prims(DimKind::Radius, plain)),
        format!("{:?}", radial_prims(DimKind::Radius, inside))
    );
    // Round trip, and the default is not written.
    let json = serde_json::to_string(&through).unwrap_or_default();
    assert_eq!(serde_json::from_str::<R>(&json).ok(), Some(through));
}

#[test]
fn dimension_types_of_spec_4_14_measure() {
    use super::annot::{Placement, resolve};
    let lines = dim_types_view();
    let pl = Placement {
        position: [0.0, 0.0],
        scale: 2.0,
        center: lines.center(),
        breaks: lines.breaks,
    };
    let view = |v: u32| (v == 1).then_some((pl, &lines));
    let r = |edge: &str, role: PointRole| PointRef {
        view: 1,
        edge: edge.into(),
        role,
        other: None,
    };
    let dim = |dim: DimKind, a: PointRef, b: Option<PointRef>, c: Option<PointRef>, t: [f64; 2]| {
        AnnotationKind::Dimension(Dimension {
            shift: 0.0,
            c,
            arrows: Default::default(),
            radial: Default::default(),
            hide_ext: [false; 2],
            dim,
            a,
            b,
            text: t,
            precision: 2,
            format: Default::default(),
        })
    };
    let value = |k: AnnotationKind| resolve(&k, &view).unwrap().value.unwrap();
    use PointRole::{Center, End, Intersection, Mid, Quadrant, Start, Tangent};
    let up = [0.0, 80.0];
    // Three points: the angle at the second.
    let three = dim(
        DimKind::AngleThree,
        r("L", End),
        Some(r("L", Start)),
        Some(r("M", End)),
        [30.0, 30.0],
    );
    close(value(three), 90.0, 1e-9, "three points");
    // An arc: its length and angle, the long way round from what is drawn.
    let arc = |k, e: &str| dim(k, r(e, Center), None, None, [30.0, 30.0]);
    close(
        value(arc(DimKind::ArcLength, "A")),
        5.0 * std::f64::consts::PI,
        1e-9,
        "arc length",
    );
    close(value(arc(DimKind::ArcAngle, "A")), 90.0, 1e-9, "arc angle");
    close(
        value(arc(DimKind::ArcAngle, "B")),
        270.0,
        1e-9,
        "the long way",
    );
    close(
        value(arc(DimKind::ArcLength, "B")),
        15.0 * std::f64::consts::PI,
        1e-9,
        "long arc length",
    );
    // Chord: the arc's own two ends.
    let chord = dim(
        DimKind::Aligned,
        r("A", Start),
        Some(r("A", End)),
        None,
        [30.0, 30.0],
    );
    close(value(chord), 200.0f64.sqrt(), 1e-9, "chord");
    let hz = |a: PointRef, b: PointRef| dim(DimKind::Horizontal, a, Some(b), None, up);
    // Midpoints: a line's, an arc's on the arc.
    close(
        value(hz(r("L", Mid), r("P", Start))),
        40.0,
        1e-9,
        "midpoint",
    );
    let mid = annot::point_in(&lines, &lines.edges[4], Mid).unwrap();
    close(mid[0], 10.0 * 0.5f64.sqrt(), 1e-9, "arc middle");
    let far = annot::point_in(&lines, &lines.edges[5], Mid).unwrap();
    close(far[0], -10.0 * 0.5f64.sqrt(), 1e-9, "far arc middle");
    assert!(annot::point_in(&lines, &lines.edges[6], Mid).is_none());
    // Quadrants: the circle's left point; none off an arc.
    close(
        value(hz(r("L", Start), r("C1", Quadrant(2)))),
        95.0,
        1e-9,
        "quadrant",
    );
    assert!(annot::point_in(&lines, &lines.edges[4], Quadrant(2)).is_none());
    assert!(annot::point_in(&lines, &lines.edges[5], Quadrant(2)).is_some());
    // Tangencies keep their side.
    close(
        value(hz(r("M", Start), r("C1", Tangent(true)))),
        95.0,
        1e-9,
        "near",
    );
    close(
        value(hz(r("M", Start), r("C1", Tangent(false)))),
        105.0,
        1e-9,
        "far",
    );
    let between = dim(
        DimKind::Aligned,
        r("C1", Tangent(true)),
        Some(r("C2", Tangent(true))),
        None,
        up,
    );
    close(value(between), 15.0, 1e-9, "two circles, facing sides");
    // An implied intersection at either end.
    let cross = PointRef {
        other: Some("S".into()),
        ..r("L", Intersection)
    };
    close(
        value(hz(cross.clone(), r("M", Start))),
        50.0,
        1e-9,
        "intersection",
    );
    close(value(hz(r("M", Start), cross)), 50.0, 1e-9, "second end");
    let parallel = PointRef {
        other: Some("P".into()),
        ..r("M", Intersection)
    };
    assert!(resolve(&hz(parallel, r("L", Start)), &view).is_err());
    // Linear Diametric: twice the distance, one arrowhead fewer.
    let across = dim(
        DimKind::LinearDiameter,
        r("M", Start),
        Some(r("P", Start)),
        None,
        up,
    );
    let shown = resolve(&across, &view).unwrap();
    close(shown.value.unwrap(), 120.0, 1e-9, "linear diametric");
    let plain = resolve(&hz(r("M", Start), r("P", Start)), &view).unwrap();
    close(plain.value.unwrap(), 60.0, 1e-9, "plain distance");
    // Saved and read back.
    let json = serde_json::to_string(&across).unwrap_or_default();
    let back: AnnotationKind = serde_json::from_str(&json).unwrap();
    assert_eq!(back, across);
}

/// A shaft r 10 with a flange r 15, revolved about Y.
fn flanged_shaft() -> PartDocument {
    use crate::part::{AxisRef, Operation, ProfileRef, RevolveFeature};
    let opts = crate::part::SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let xy = SketchPlacement::on_origin_plane(OriginPlane::XY);
    let mut part = PartDocument::default();
    for (k, (a, b)) in [((0.0, 0.0), (10.0, 40.0)), ((10.0, 0.0), (15.0, 10.0))]
        .into_iter()
        .enumerate()
    {
        let i = part.create_sketch(xy.clone(), &opts).unwrap();
        let sk = &mut part.sketches[i].sketch;
        sk.add_rectangle_two_point(Point2::new(a.0, a.1), Point2::new(b.0, b.1))
            .unwrap();
        let r = sk.regions();
        let pr = ProfileRef::of(&r[0], r[0].interior_point());
        let mut rv = RevolveFeature::new(vec![pr], AxisRef::Origin(1));
        if k == 1 {
            rv.operation = Operation::Join;
        }
        part.add_revolve(i, rv).unwrap();
    }
    part
}

/// A revolved part seen from the side: its outline is silhouettes, which are
/// view edges named after their face and side, straight, on the exact
/// cylinder; Linear and Linear Diametric dimensions between two of them read
/// the diameter; the names stay after a rebuild; a missing one orphans.
#[test]
fn silhouettes_of_a_revolved_part_take_dimensions() {
    use super::annot::{Placement, resolve};
    use super::hlr::silhouette_face;
    let mut part = flanged_shaft();
    let sils = |l: &super::hlr::ViewLines| {
        let mut v: Vec<(String, [f64; 2], [f64; 2], bool)> = l
            .edges
            .iter()
            .filter_map(|e| {
                let n = e.name.clone()?;
                silhouette_face(&n)?;
                Some((n, e.a, e.b, e.straight))
            })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    };
    let lines = lines_of(&part, ViewOrientation::Top);
    let found = sils(&lines);
    // Two sides of the shaft (x = ±10) and two of the flange (x = ±15).
    assert_eq!(found.len(), 4, "{found:?}");
    for (n, a, b, straight) in &found {
        assert!(*straight, "{n} straight");
        let r = a[0].abs();
        assert!(
            (r - 10.0).abs() < 1e-9 || (r - 15.0).abs() < 1e-9,
            "{n} at x = {}",
            a[0]
        );
        close(a[0], b[0], 1e-9, "upright");
        let side = if a[0] > 0.0 { ":SilR" } else { ":SilL" };
        assert!(n.ends_with(side), "{n}");
        // Every one is drawn (visible pieces carry its index).
        let k = lines
            .edges
            .iter()
            .position(|e| e.name.as_deref() == Some(n))
            .unwrap() as u32;
        assert!(lines.visible_src.contains(&Some(k)), "{n} drawn");
    }
    let shaft = found
        .iter()
        .find(|s| (s.1[0] - 10.0).abs() < 1e-9)
        .map(|s| silhouette_face(&s.0).unwrap().to_owned())
        .unwrap();
    let pl = Placement {
        position: [0.0, 0.0],
        scale: 1.0,
        center: lines.center(),
        breaks: lines.breaks,
    };
    let view = |v: u32| (v == 1).then_some((pl, &lines));
    let r = |edge: String| PointRef {
        view: 1,
        edge,
        role: PointRole::Start,
        other: None,
    };
    let dim = |kind: DimKind, a: &str, b: &str| {
        AnnotationKind::Dimension(Dimension {
            shift: 0.0,
            c: None,
            arrows: Default::default(),
            radial: Default::default(),
            hide_ext: [false; 2],
            dim: kind,
            a: r(a.to_owned()),
            b: Some(r(b.to_owned())),
            text: [0.0, 60.0],
            precision: 2,
            format: Default::default(),
        })
    };
    let (sr, sl) = (format!("{shaft}:SilR"), format!("{shaft}:SilL"));
    let value = |k: &AnnotationKind| resolve(k, &view).unwrap().value.unwrap();
    close(
        value(&dim(DimKind::Horizontal, &sr, &sl)),
        20.0,
        1e-9,
        "linear",
    );
    let dia = dim(DimKind::LinearDiameter, &sl, &sr);
    close(
        value(&dia),
        20.0,
        1e-9,
        "linear diametric between silhouettes",
    );
    let text = format!("{:?}", resolve(&dia, &view).unwrap().prims);
    assert!(text.contains('Ø'), "{text}");
    // Two ends, 20 mm apart, like any linear dimension (the menu's arrowhead
    // checks and the text drag read them); from the axis to an outline none.
    let AnnotationKind::Dimension(dd) = &dia else {
        panic!("a dimension");
    };
    let (la, lb, _) = super::annot::linear_ends(dd, &view).expect("two ends");
    close((lb[0] - la[0]).hypot(lb[1] - la[1]), 20.0, 1e-9, "ends");
    let mut axis = dd.clone();
    let flange = found
        .iter()
        .find(|s| (s.1[0] - 15.0).abs() < 1e-9)
        .map(|s| s.0.clone())
        .unwrap();
    axis.b = Some(r(flange));
    assert!(!dd.on_axis() && axis.on_axis());
    assert!(resolve(&AnnotationKind::Dimension(axis.clone()), &view).is_ok());
    assert!(super::annot::linear_ends(&axis, &view).is_none());
    // The same names after a rebuild.
    part.regenerate().unwrap();
    assert_eq!(sils(&lines_of(&part, ViewOrientation::Top)), found);
    // A silhouette that is gone: an orphan, not a panic.
    let gone = dim(DimKind::Horizontal, &format!("{shaft}:SilU"), &sl);
    assert!(resolve(&gone, &view).is_err());
}

/// Section participation (spec 4.15): a pin through a plate's hole is cut
/// in one section view and left whole in another of the same drawing, by
/// that view's own override; the cut faces are hatched per component.
#[test]
fn a_pin_is_cut_in_one_section_and_whole_in_another() {
    use super::participation::{self as dp, Leaf, StandardSection};
    use crate::document::iprops::SectionParticipation as Sp;
    use crate::kernel::Transform3;
    // Plate 60 × 40 × 10 with a Ø10 hole at the origin; a Ø10 pin 20 long
    // standing in it from z = -5.
    let plate = Arc::new(part_model(&plate_with_hole()));
    let pin = Arc::new(part_model(&primitive(
        PrimitiveKind::Cylinder,
        Point2::new(0.0, 0.0),
        Point2::new(5.0, 0.0),
        20.0,
    )));
    let instances = vec![
        hlr::Instance {
            id: 1,
            sub: Vec::new(),
            transform: Transform3::identity(),
            model: plate,
        },
        hlr::Instance {
            id: 2,
            sub: Vec::new(),
            transform: Transform3::translation(0.0, 0.0, -5.0),
            model: pin,
        },
    ];
    let vm = hlr::assembly_model(&instances, hlr::Simplify::default());
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Top,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let s1 = d
        .add_section_view(b, [-40.0, 0.0], [40.0, 0.0], [150.0, 60.0])
        .unwrap();
    let s2 = d
        .add_section_view(b, [-40.0, 0.0], [40.0, 0.0], [150.0, 260.0])
        .unwrap();
    if let Some(v) = d.sheet_mut().and_then(|sh| sh.view_mut(s2)) {
        dp::set_override(&mut v.participation, 2, &[], Sp::None);
    }
    let leaves = [
        Leaf {
            occurrence: 1,
            occurrences: vec![Sp::Default],
            ..Default::default()
        },
        Leaf {
            occurrence: 2,
            occurrences: vec![Sp::Default],
            ..Default::default()
        },
    ];
    let sheet = d.sheet().unwrap().clone();
    let lines_of = |id: u32| {
        let LinesJob::Model {
            frame, mut aligned, ..
        } = d.lines_job(&sheet, id).unwrap()
        else {
            panic!("a model job");
        };
        let v = sheet.view(id).unwrap();
        if let Some(a) = aligned.as_mut() {
            a.uncut = dp::uncut(&v.participation, v.display.standard_section, &leaves);
        }
        hlr::view_lines_with(&vm, &frame, aligned.as_deref())
    };
    let cut = lines_of(s1);
    let whole = lines_of(s2);
    let sum = |l: &hlr::ViewLines| l.section.iter().map(|lp| area(lp)).sum::<f64>();
    // Plate (60 − 10) × 10 + pin 10 × 20.
    close(sum(&cut), 500.0 + 200.0, 2.0, "both cut");
    close(sum(&whole), 500.0, 2.0, "the pin left whole");
    // One hatch group per component, the second turned.
    let groups = super::render::hatch_groups(&cut.section, &cut.section_owner);
    assert_eq!(groups.len(), 2, "plate and pin hatched apart");
    assert!(groups[0].0 != groups[1].0, "alternating directions");
    assert_eq!(
        super::render::hatch_groups(&whole.section, &whole.section_owner).len(),
        1
    );
    // The whole pin keeps its outline on the viewer's side: its edges run
    // up to y = ±5 (in front of the cut too).
    let pin_lines = |l: &hlr::ViewLines| {
        l.visible
            .iter()
            .zip(&l.visible_src)
            .filter(|(_, s)| {
                s.and_then(|k| l.edges.get(k as usize))
                    .and_then(|e| e.name.as_deref())
                    .is_some_and(|n| n.starts_with("o2/"))
            })
            .count()
    };
    assert!(pin_lines(&whole) > 0, "the whole pin is drawn");
    // Where the plane meets the whole pin no hatching is drawn: its section
    // is a cover over the plate's cut face.
    assert!(cut.section_cover.is_empty());
    close(
        whole.section_cover.iter().map(|lp| area(lp)).sum::<f64>(),
        200.0,
        2.0,
        "the pin's cover",
    );
    let square = vec![
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [0.0, 10.0],
        [0.0, 0.0],
    ];
    let kept = super::render::uncovered(vec![([-5.0, 5.0], [15.0, 5.0])], &[square]);
    assert_eq!(kept.len(), 2, "the hatch line cut out under the cover");
    close(kept[0].1[0], 0.0, 1e-9, "stops at the cover");
    close(kept[1].0[0], 10.0, 1e-9, "starts after it");
    // Standard parts: Always cuts a library pin that the view leaves alone.
    let std_leaves = [
        leaves[0].clone(),
        Leaf {
            standard: true,
            ..leaves[1].clone()
        },
    ];
    assert_eq!(
        dp::uncut(&[], StandardSection::ObeyBrowser, &std_leaves),
        vec!["o2/"]
    );
    assert!(dp::uncut(&[], StandardSection::Always, &std_leaves).is_empty());
    // A break out through the middle of the front view leaves the pin whole
    // unless it cuts every part (Section All Parts).
    let front = ViewOrientation::Front.frame();
    let square = vec![[-50.0, -20.0], [50.0, -20.0], [50.0, 30.0], [-50.0, 30.0]];
    let cut_at = front.depth(&crate::kernel::Point3::origin());
    let out_area = |every: bool| {
        let a = hlr::Aligned {
            parent: front,
            line: [0.0, 0.0],
            cut: None,
            poly: Vec::new(),
            unfold: false,
            depth: None,
            outs: vec![hlr::OutCut::new(vec![square.clone()], cut_at).every_part(every)],
            uncut: vec!["o2/".into()],
        };
        let l = hlr::view_lines_with(&vm, &front, Some(&a));
        l.section.iter().map(|lp| area(lp)).sum::<f64>()
    };
    close(out_area(false), 500.0, 2.0, "break out: the pin left whole");
    close(
        out_area(true),
        700.0,
        2.0,
        "Section All Parts: the pin cut too",
    );
    // Saved with the drawing; Default removes the entry.
    let json = serde_json::to_string(&d).unwrap();
    let back: DrawingDocument = serde_json::from_str(&json).unwrap();
    assert_eq!(
        back.sheet().unwrap().view(s2).unwrap().participation.len(),
        1
    );
    assert!(
        !json.contains("standard_section"),
        "the default is not written"
    );
}

/// Thread Feature (ISO 6410): a thread across the view gives two lines at
/// its other diameter (a shaft's on its front surface), one seen end-on
/// three quarters of a circle on its nearer end, an inclined one nothing.
#[test]
fn cosmetic_thread_lines() {
    use crate::kernel::{Point3, Vector3};
    let th = hlr::ThreadMark {
        start: Point3::new(0.0, 0.0, 0.0),
        axis: Vector3::new(0.0, 0.0, 1.0),
        radius: 3.3,
        face_radius: 4.0,
        length: 12.0,
        internal: false,
        owner: String::new(),
    };
    let front = ViewOrientation::Front.frame();
    let side = th.curves(&front);
    assert_eq!(side.len(), 2);
    for c in &side {
        let q = front.project(&c[0]);
        close(q[0].abs(), 3.3, 1e-9, "minor radius across");
        // On the shaft's front surface: √(4² − 3.3²) towards the viewer.
        close(
            front.depth(&c[0]),
            (16.0f64 - 3.3 * 3.3).sqrt(),
            1e-9,
            "lifted",
        );
        close((c[1] - c[0]).norm(), 12.0, 1e-9, "the thread's length");
    }
    let top = ViewOrientation::Top.frame();
    let end = th.curves(&top);
    assert_eq!(end.len(), 1);
    let arc = &end[0];
    // Three quarters of the circle, open in the upper right quadrant.
    let len: f64 = arc.windows(2).map(|w| (w[1] - w[0]).norm()).sum();
    close(len, 1.5 * std::f64::consts::PI * 3.3, 0.02, "3/4 circle");
    assert!(arc.iter().all(|p| {
        let q = top.project(p);
        !(q[0] > 0.1 && q[1] > 0.1)
    }));
    // On the end nearer the viewer.
    assert!(arc.iter().all(
        |p| (top.depth(p) - top.depth(&Point3::new(0.0, 0.0, 12.0))).abs() < 1e-9
            || (top.depth(p) - top.depth(&Point3::new(0.0, 0.0, 0.0))).abs() < 1e-9
    ));
    // Inclined towards the viewer: nothing (a thread lying in the view
    // plane at an angle still gives its two lines).
    let tilted = hlr::ThreadMark {
        axis: (Vector3::new(0.0, 1.0, 1.0)).normalize(),
        ..th.clone()
    };
    assert!(tilted.curves(&front).is_empty());
    let slanted = hlr::ThreadMark {
        axis: Vector3::new(1.0, 0.0, 1.0).normalize(),
        ..th
    };
    assert_eq!(slanted.curves(&front).len(), 2);
}

/// Overlay View: over its parent in the same frame and place, its own
/// positional representation over the parent's representations, dashed,
/// following the parent when it moves, saved.
#[test]
fn overlay_view_follows_its_parent() {
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            model(),
            ViewOrientation::Front,
            [150.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    if let Some(v) = d.sheet_mut().and_then(|s| s.view_mut(b)) {
        v.reps = ViewReps {
            view: Some(4),
            position: None,
            variant: Some(2),
        };
    }
    let o = d.add_overlay_view(b, 7, None).unwrap();
    let s = d.sheet().unwrap().clone();
    assert_eq!(d.frame_of(&s, o), d.frame_of(&s, b));
    assert_eq!(
        d.reps_of(&s, o),
        ViewReps {
            view: Some(4),
            position: Some(7),
            variant: Some(2),
        },
        "the parent's variant and design view, its own position"
    );
    assert_eq!(
        d.effective(&s, o).map(|e| e.1),
        Some(ViewStyle::HiddenShown)
    );
    assert!(!s.view(o).unwrap().label_visible);
    // A design view of its own.
    if let Some(ViewKind::Overlay { design, .. }) = d
        .sheet_mut()
        .and_then(|s| s.view_mut(o))
        .map(|v| &mut v.kind)
    {
        *design = Some(9);
    }
    let s = d.sheet().unwrap().clone();
    assert_eq!(d.reps_of(&s, o).view, Some(9));
    // It moves with its parent and cannot be moved off it.
    d.move_view(b, [200.0, 120.0]);
    assert_eq!(d.sheet().unwrap().view(o).unwrap().position, [200.0, 120.0]);
    d.move_view(o, [10.0, 10.0]);
    assert_eq!(d.sheet().unwrap().view(o).unwrap().position, [200.0, 120.0]);
    let json = serde_json::to_string(&d).unwrap();
    let back: DrawingDocument = serde_json::from_str(&json).unwrap();
    assert!(matches!(
        back.sheet().unwrap().view(o).unwrap().kind,
        ViewKind::Overlay { parent, position: 7, design: Some(9) } if parent == b
    ));
}

/// Parts lists read the BOM of their view's representations: a view in
/// another variant gets rows of its own.
#[test]
fn parts_list_rows_follow_the_view_variant() {
    use super::parts::{BomKind, PartsList, Tables};
    let mut d = DrawingDocument::default();
    let m = model();
    let a = d
        .add_base_view(
            m,
            ViewOrientation::Front,
            [100.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    let b = d
        .add_base_view(
            m,
            ViewOrientation::Top,
            [300.0, 150.0],
            1.0,
            ViewStyle::HiddenRemoved,
        )
        .unwrap();
    if let Some(v) = d.sheet_mut().and_then(|s| s.view_mut(b)) {
        v.reps.variant = Some(3);
    }
    d.add_annotation(AnnotationKind::PartsList(PartsList::new(a, [10.0, 10.0])));
    d.add_annotation(AnnotationKind::PartsList(PartsList::new(b, [10.0, 60.0])));
    let asked = std::cell::RefCell::new(Vec::new());
    let rows = |_: DocRef, r: ViewReps, _: BomKind, _: bool| {
        asked.borrow_mut().push(r.variant);
        Some(Vec::new())
    };
    let t = Tables::build(&d, 0, &rows);
    let mut seen = asked.borrow().clone();
    seen.sort();
    seen.dedup();
    assert_eq!(seen, [None, Some(3)], "one BOM per variant");
    assert_ne!(t.view_model[&a], t.view_model[&b]);
}
