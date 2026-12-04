//! Speed of drawing views of large assemblies and complex parts
//! (`docs/PERF.md`, spec 4.7 §3.7): 5 000 to 100 000 components, with and
//! without the simplifications (Hide small parts, minimum edge length).
//!
//! `cargo test --no-default-features --test perf_drawing -- --nocapture`;
//! `CADCRAFT3D_NO_BUDGETS=1` reports without failing (shared CI runners).

use std::sync::Arc;
use std::time::Instant;

use cadcraft3d::drawing::ViewOrientation;
use cadcraft3d::drawing::hlr::{
    Instance, Simplify, ViewModel, assembly_model, part_model, view_lines_simplified,
};
use cadcraft3d::kernel::{Point3, Real, Transform3};
use cadcraft3d::part::{
    ExtentDirection, ExtrudeFeature, Operation, PartDocument, ProfileRef, SketchOptions,
    SketchPlacement,
};

/// A box with a circle cut through it or a boss on top.
fn box_with_circle(size: [Real; 3], x: Real, y: Real, r: Real, cut: bool, h: Real) -> PartDocument {
    let mut part = PartDocument::with_box("Box1", size).unwrap();
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let j = part
        .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
        .unwrap();
    let c = part.sketches[j]
        .sketch
        .plane
        .project(&Point3::new(x, y, size[2]));
    part.sketches[j].sketch.add_circle(c, r).unwrap();
    let rg = part.sketches[j].sketch.regions();
    let mut ex = ExtrudeFeature::new(vec![ProfileRef::of(&rg[0], rg[0].interior_point())], h);
    if cut {
        ex.operation = Operation::Cut;
        ex.extent = cadcraft3d::part::Extent::ThroughAll;
        ex.direction = ExtentDirection::Flipped;
    } else {
        ex.operation = Operation::Join;
    }
    part.add_extrude(j, ex).unwrap();
    part
}

/// `n` occurrences on a grid: one plate (80 × 60 × 6, a hole) in every
/// 20, the others bolts (a 10 × 10 head with a Ø6 × 20 shank) — as large
/// assemblies are mostly fasteners.
fn assembly(n: usize, plate: &Arc<ViewModel>, bolt: &Arc<ViewModel>) -> Vec<Instance> {
    let side = (n as f64).sqrt().ceil() as usize;
    (0..n)
        .map(|k| {
            let (i, j) = ((k % side) as f64, (k / side) as f64);
            let is_plate = k % 20 == 0;
            Instance {
                id: k as u32 + 1,
                sub: Vec::new(),
                transform: Transform3::translation(
                    i * 90.0,
                    j * 70.0,
                    if is_plate { 0.0 } else { 6.0 },
                ),
                model: if is_plate {
                    plate.clone()
                } else {
                    bolt.clone()
                },
            }
        })
        .collect()
}

/// Whether case `case` runs: `CADCRAFT3D_PERF_ONLY=<part of its name>` runs
/// only the cases whose name contains it.
fn wanted(case: &str) -> bool {
    std::env::var("CADCRAFT3D_PERF_ONLY").map_or(true, |only| case.contains(only.as_str()))
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

#[test]
fn drawing_views_of_large_models() {
    let plate = Arc::new(part_model(&box_with_circle(
        [80.0, 60.0, 6.0],
        40.0,
        30.0,
        8.0,
        true,
        1.0,
    )));
    let bolt = Arc::new(part_model(&box_with_circle(
        [10.0, 10.0, 2.0],
        5.0,
        5.0,
        3.0,
        false,
        20.0,
    )));
    let front = ViewOrientation::Front.frame();
    let iso = ViewOrientation::IsoTopRight.frame();
    // (case, budget ms, components, simplification)
    let keep = Simplify::default();
    let small = Simplify {
        min_part: 30.0,
        ..keep
    };
    let cases = [
        (
            "assembly view: 5 000 components, front + iso",
            6000.0,
            5_000,
            keep,
        ),
        (
            "assembly view: 20 000 components, front + iso",
            20000.0,
            20_000,
            keep,
        ),
        (
            "assembly view: 20 000, no hidden lines",
            15000.0,
            20_000,
            Simplify {
                no_hidden: true,
                ..keep
            },
        ),
        (
            "assembly view: 20 000, hide parts < 30 mm",
            4000.0,
            20_000,
            small,
        ),
        (
            "assembly view: 100 000, hide parts < 30 mm",
            15000.0,
            100_000,
            small,
        ),
        (
            "assembly view: 100 000, hide < 30 mm, edges < 2 mm",
            15000.0,
            100_000,
            Simplify {
                min_edge: 2.0,
                ..small
            },
        ),
    ];
    let mut over = Vec::new();
    for (case, budget, n, simplify) in cases {
        if !wanted(case) {
            continue;
        }
        let inst = assembly(n, &plate, &bolt);
        let t = Instant::now();
        let model = assembly_model(&inst, simplify);
        let compose = ms(t);
        for frame in [&front, &iso] {
            let l = view_lines_simplified(&model, frame, None, simplify);
            assert!(!l.visible.is_empty(), "{case}");
        }
        let total = ms(t);
        let flag = if total > budget { "  OVER" } else { "" };
        println!(
            "{case:<56} {budget:>7.0} ms {total:>9.1} ms (compose {compose:.1} ms, {} meshes, {} edges){flag}",
            model.meshes.len(),
            model.edges.len()
        );
        if total > budget {
            over.push(case);
        }
    }
    // A complex part: a plate with 2 500 holes, three views.
    if wanted("complex part") {
        let t = Instant::now();
        let plate = holes_plate(holes_side());
        let built = ms(t);
        let t = Instant::now();
        let model = part_model(&plate);
        println!(
            "(the 2 500-hole plate: built in {built:.0} ms, its view model in {:.0} ms)",
            ms(t)
        );
        let t = Instant::now();
        for frame in [&front, &ViewOrientation::Top.frame(), &iso] {
            let l = view_lines_simplified(&model, frame, None, Simplify::default());
            assert!(!l.visible.is_empty());
        }
        let total = ms(t);
        let budget = 8000.0;
        let flag = if total > budget { "  OVER" } else { "" };
        println!(
            "{:<56} {budget:>7.0} ms {total:>9.1} ms ({} edges){flag}",
            "complex part: 2 500-hole plate, front + top + iso",
            model.edges.len()
        );
        if total > budget {
            over.push("complex part");
        }
    }
    // Break Out: the 2 500-hole plate seen from the top with a round
    // profile (48 sides) over a quarter of it, cut 2 mm deep.
    if wanted("break out") {
        use cadcraft3d::drawing::hlr::{Aligned, OutCut};
        let model = part_model(&holes_plate(holes_side()));
        let frame = ViewOrientation::Top.frame();
        let whole = view_lines_simplified(&model, &frame, None, Simplify::default());
        let c = [
            (whole.min[0] + whole.max[0]) * 0.5,
            (whole.min[1] + whole.max[1]) * 0.5,
        ];
        let r = (whole.max[0] - whole.min[0]) * 0.28;
        let ring: Vec<[f64; 2]> = (0..48)
            .map(|k| {
                let t = std::f64::consts::TAU * f64::from(k) / 48.0;
                [c[0] + r * t.cos(), c[1] + r * t.sin()]
            })
            .collect();
        let top = model
            .edges
            .iter()
            .flat_map(|e| e.pts.iter())
            .map(|p| frame.depth(p))
            .fold(f64::MIN, f64::max);
        let aligned = Aligned {
            parent: frame,
            line: [0.0, 0.0],
            cut: None,
            poly: Vec::new(),
            unfold: false,
            depth: None,
            outs: vec![OutCut::new(vec![ring], top - 2.0)],
            uncut: Vec::new(),
        };
        let t = Instant::now();
        let l = view_lines_simplified(&model, &frame, Some(&aligned), Simplify::default());
        let total = ms(t);
        assert!(!l.section.is_empty());
        let budget = 3000.0;
        let flag = if total > budget { "  OVER" } else { "" };
        println!(
            "{:<56} {budget:>7.0} ms {total:>9.1} ms ({} cut pieces){flag}",
            "break out: 2 500-hole plate, round profile",
            l.section.len()
        );
        if total > budget {
            over.push("break out");
        }
    }
    // A sheet full of toleranced dimensions: 2 000 labels with ISO fits
    // (Edit Dimension), laid out and placed every frame.
    if wanted("dimension labels") {
        use cadcraft3d::drawing::dimtext::{DimFormat, Label, TolMethod};
        let look = cadcraft3d::drawing::style::AnnotationLook::default();
        let f = DimFormat {
            tol: TolMethod::FitsTolerances,
            hole: "H7".into(),
            ..Default::default()
        };
        let t = Instant::now();
        let mut n = 0;
        for k in 0..2000 {
            let l = Label::build(1.0 + k as f64 * 0.2, "Ø", &f, &look.dim, 3.5, 1.0);
            n += l.prims([100.0, 100.0], 0.3).len();
        }
        let total = ms(t);
        let budget = 50.0;
        let flag = if total > budget { "  OVER" } else { "" };
        println!(
            "{:<56} {budget:>7.0} ms {total:>9.1} ms ({n} prims){flag}",
            "dimension labels: 2 000 with H7 fits"
        );
        if total > budget {
            over.push("dimension labels");
        }
    }
    // 2 000 dimensions of the types of spec 4.14 on 1 000 edges, drawn every
    // frame.
    if wanted("dimension types") {
        use cadcraft3d::drawing::annot::{self, Dimension, PointRef, PointRole};
        use cadcraft3d::drawing::hlr::{ViewEdge, ViewLines};
        use cadcraft3d::drawing::{AnnotationKind, DimKind};
        let edge = |k: usize| {
            let (x, y) = ((k % 50) as f64 * 30.0, (k / 50) as f64 * 30.0);
            ViewEdge {
                name: Some(format!("E{k}")),
                a: [x + 10.0, y],
                b: [x, y + 10.0],
                circle: Some(([x, y], 10.0)),
                full_circle: false,
                straight: false,
                visible: true,
                note: None,
                hole: None,
            }
        };
        let lines = ViewLines {
            edges: (0..1000).map(edge).collect(),
            ..Default::default()
        };
        let pl = cadcraft3d::drawing::annot::Placement {
            position: [0.0, 0.0],
            scale: 1.0,
            center: lines.center(),
            breaks: lines.breaks,
        };
        let view = |_: u32| Some((pl, &lines));
        let look = cadcraft3d::drawing::style::AnnotationLook::default();
        let p = |k: usize, role| PointRef {
            view: 1,
            edge: format!("E{}", k % 1000),
            role,
            other: None,
        };
        let dims: Vec<AnnotationKind> = (0..2000)
            .map(|k| {
                let arc = k % 2 == 0;
                AnnotationKind::Dimension(Dimension {
                    shift: 0.0,
                    c: None,
                    arrows: Default::default(),
                    radial: Default::default(),
                    hide_ext: [false; 2],
                    dim: if arc {
                        DimKind::ArcLength
                    } else {
                        DimKind::Aligned
                    },
                    a: p(k, PointRole::Center),
                    b: (!arc).then(|| p(k + 1, PointRole::Tangent(true))),
                    text: [k as f64, 40.0],
                    precision: 2,
                    format: Default::default(),
                })
            })
            .collect();
        let t = Instant::now();
        let prims: usize = dims
            .iter()
            .filter_map(|d| annot::resolve_with(d, &view, &look).ok())
            .map(|s| s.prims.len())
            .sum();
        let total = ms(t);
        let budget = 50.0;
        let flag = if total > budget { "  OVER" } else { "" };
        println!(
            "{:<56} {budget:>7.0} ms {total:>9.1} ms ({prims} prims){flag}",
            "dimension types: 2 000 on 1 000 edges"
        );
        if total > budget {
            over.push("dimension types");
        }
    }
    // Drawing sketches (spec 4.12): 200 sheet sketches of a rectangle, a
    // circle and an arc each, turned into the display list every frame.
    if wanted("drawing sketches") {
        use cadcraft3d::drawing::DrawingDocument;
        use cadcraft3d::drawing::view_sketch::ViewSketch;
        use cadcraft3d::sketch::Point2;
        let mut d = DrawingDocument::default();
        for k in 0..200 {
            let (x, y) = ((k % 20) as f64 * 20.0, (k / 20) as f64 * 25.0);
            let mut s = ViewSketch::default();
            let sk = &mut s.0;
            let p: Vec<_> = [[x, y], [x + 15.0, y], [x + 15.0, y + 10.0], [x, y + 10.0]]
                .iter()
                .map(|q| sk.add_point(Point2::new(q[0], q[1])))
                .collect();
            for i in 0..4 {
                sk.add_line_between(p[i], p[(i + 1) % 4]).unwrap();
            }
            sk.add_circle(Point2::new(x + 7.5, y + 5.0), 3.0).unwrap();
            let c = sk.add_point(Point2::new(x + 7.5, y + 15.0));
            let a = sk.add_point(Point2::new(x + 12.5, y + 15.0));
            let b = sk.add_point(Point2::new(x + 2.5, y + 15.0));
            sk.add_arc(c, a, b).unwrap();
            d.add_sketch(None, s).unwrap();
        }
        let t = Instant::now();
        let prims = cadcraft3d::drawing::render::sketch_prims(&d, 0, &|_| None, None);
        let total = ms(t);
        let budget = 15.0;
        let flag = if total > budget { "  OVER" } else { "" };
        println!(
            "{:<56} {budget:>7.0} ms {total:>9.1} ms ({} prims){flag}",
            "drawing sketches: 200 on a sheet",
            prims.len()
        );
        if total > budget {
            over.push("drawing sketches");
        }
    }
    // 500 sketched symbols with 20 different entries, as every frame draws
    // them: the tables' pictures, then each instance placed.
    if wanted("sketched symbols") {
        use cadcraft3d::drawing::fields;
        use cadcraft3d::drawing::parts::Tables;
        use cadcraft3d::drawing::resources::{Definition, PlacedSymbol};
        use cadcraft3d::drawing::view_sketch::{DrawingText, TextAnchor, ViewSketch};
        use cadcraft3d::drawing::{AnnotationKind, DrawingDocument, annot};
        use cadcraft3d::sketch::Point2;
        let mut sketch = ViewSketch::default();
        let p: Vec<_> = [[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [0.0, 10.0]]
            .iter()
            .map(|q| sketch.0.add_point(Point2::new(q[0], q[1])))
            .collect();
        for i in 0..4 {
            sketch.0.add_line_between(p[i], p[(i + 1) % 4]).unwrap();
        }
        sketch.0.add_circle(Point2::new(10.0, 5.0), 3.0).unwrap();
        let text = DrawingText {
            at: [2.0, 2.0],
            height: 3.5,
            anchor: TextAnchor::Left,
            angle: 0.0,
            pieces: fields::parse("<?Code>"),
        };
        let mut d = DrawingDocument::default();
        d.add_symbol(Definition::new("Mark", sketch, vec![text]))
            .unwrap();
        for k in 0..500 {
            let kind = AnnotationKind::Symbol(PlacedSymbol {
                name: "Mark".into(),
                at: [(k % 25) as f64 * 15.0, (k / 25) as f64 * 12.0],
                scale: 1.0,
                rotate: 0.3,
                fixed: false,
                leader: vec![[0.0, 0.0]],
                leader_hidden: false,
                prompts: vec![("Code".into(), format!("A{}", k % 20))],
            });
            d.add_annotation(kind).unwrap();
        }
        let look = d.styles.look();
        let t = Instant::now();
        let tables = Tables::build(&d, 0, &|_, _, _, _| None);
        let prims: usize = d.sheets[0]
            .annotations
            .iter()
            .filter_map(|a| annot::resolve_in(&a.kind, &|_| None, &look, &tables).ok())
            .map(|r| r.prims.len())
            .sum();
        let total = ms(t);
        let budget = 16.0;
        let flag = if total > budget { "  OVER" } else { "" };
        println!(
            "{:<56} {budget:>7.0} ms {total:>9.1} ms ({prims} prims){flag}",
            "sketched symbols: 500 on a sheet"
        );
        if total > budget {
            over.push("sketched symbols");
        }
    }
    // A general table of 1 000 rows × 8 columns read from CSV text, and a
    // revision table of 500 revisions with 100 clouds, drawn every frame.
    if wanted("general / revision tables") {
        use cadcraft3d::drawing::revision::{self, RevisionCloud, RevisionTable};
        use cadcraft3d::drawing::table::{self, GeneralTable};
        let look = cadcraft3d::drawing::style::AnnotationLook::default();
        let csv: String = (0..=1000)
            .map(|r| {
                (0..8)
                    .map(|c| format!("R{r}C{c}"))
                    .collect::<Vec<_>>()
                    .join(",")
                    + "\n"
            })
            .collect();
        let t = Instant::now();
        let gt = GeneralTable::from_csv([20.0, 280.0], &csv, true).unwrap();
        let mut rt = RevisionTable::default().place([250.0, 280.0], "2026-10-28");
        for _ in 0..499 {
            rt.add_revision("2026-10-28");
        }
        let cloud = RevisionCloud {
            view: None,
            pts: vec![[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]],
            arc: 8.0,
        };
        let mut n = table::prims(&gt, &look).len() + revision::prims(&rt, &look).len();
        for _ in 0..100 {
            n += revision::cloud_prims(&cloud, [10.0, 10.0], 0.35).len();
        }
        let total = ms(t);
        let budget = 50.0;
        let flag = if total > budget { "  OVER" } else { "" };
        println!(
            "{:<56} {budget:>7.0} ms {total:>9.1} ms ({n} prims){flag}",
            "general table 1 000 × 8, revisions 500, clouds 100"
        );
        if total > budget {
            over.push("general / revision tables");
        }
    }
    // A hole table of 2 500 holes in two kinds (a 50 × 50 grid of circles
    // seen face-on), with its tags.
    if wanted("hole table") {
        use cadcraft3d::drawing::annot::Placement;
        use cadcraft3d::drawing::hlr::{ViewEdge, ViewLines};
        use cadcraft3d::drawing::hole_table::{self, HoleScope, HoleTable};
        let edges: Vec<ViewEdge> = (0..2500)
            .map(|k| {
                let c = [5.0 + 5.0 * (k % 50) as f64, 5.0 + 5.0 * (k / 50) as f64];
                let r = if k % 3 == 0 { 1.5 } else { 1.0 };
                ViewEdge {
                    name: Some(format!("Hole{}:{}:Bore", k % 3, k)),
                    a: [c[0] + r, c[1]],
                    b: [c[0] + r, c[1]],
                    circle: Some((c, r)),
                    full_circle: true,
                    straight: false,
                    visible: true,
                    note: Some(format!("Ø{} THRU", 2.0 * r)),
                    hole: Some(format!("Hole{}:{}", k % 3, k)),
                }
            })
            .collect();
        let lines = ViewLines {
            edges,
            min: [0.0, 0.0],
            max: [255.0, 255.0],
            ..Default::default()
        };
        let pl = Placement {
            breaks: Default::default(),
            position: [200.0, 150.0],
            scale: 0.5,
            center: lines.center(),
        };
        let ht = HoleTable::new(1, lines.min, [20.0, 280.0], HoleScope::View);
        let look = cadcraft3d::drawing::style::AnnotationLook::default();
        let t = Instant::now();
        let prims = hole_table::prims(&ht, &lines, pl, &look);
        let total = ms(t);
        let n = ht.tagged(&lines).len();
        assert_eq!(n, 2500);
        let budget = 50.0;
        let flag = if total > budget { "  OVER" } else { "" };
        println!(
            "{:<56} {budget:>7.0} ms {total:>9.1} ms ({n} holes, {} prims){flag}",
            "hole table: 2 500 holes of two kinds",
            prims.len()
        );
        if total > budget {
            over.push("hole table");
        }
    }
    // 1 000 chamfer notes on a view of 1 000 chamfered corners (4 000
    // straight edges): each note finds its two edges by name.
    if wanted("chamfer notes") {
        use cadcraft3d::drawing::AnnotationKind;
        use cadcraft3d::drawing::annot::{Placement, resolve};
        use cadcraft3d::drawing::chamfer_note::ChamferNote;
        use cadcraft3d::drawing::hlr::{ViewEdge, ViewLines};
        let line = |name: String, a: [f64; 2], b: [f64; 2]| ViewEdge {
            name: Some(name),
            a,
            b,
            circle: None,
            full_circle: false,
            straight: true,
            visible: true,
            note: None,
            hole: None,
        };
        let mut edges = Vec::new();
        for k in 0..1000 {
            let o = [10.0 * (k % 40) as f64, 10.0 * (k / 40) as f64];
            edges.push(line(
                format!("C{k}"),
                [o[0] + 2.0, o[1]],
                [o[0], o[1] + 2.0],
            ));
            edges.push(line(
                format!("R{k}"),
                [o[0] + 2.0, o[1]],
                [o[0] + 8.0, o[1]],
            ));
            edges.push(line(
                format!("U{k}"),
                [o[0], o[1] + 2.0],
                [o[0], o[1] + 8.0],
            ));
            edges.push(line(
                format!("X{k}"),
                [o[0] + 9.0, o[1]],
                [o[0] + 9.0, o[1] + 8.0],
            ));
        }
        let lines = ViewLines {
            edges,
            min: [0.0, 0.0],
            max: [400.0, 250.0],
            ..Default::default()
        };
        let pl = Placement {
            breaks: Default::default(),
            position: [200.0, 150.0],
            scale: 0.5,
            center: lines.center(),
        };
        let notes: Vec<AnnotationKind> = (0..1000)
            .map(|k| {
                AnnotationKind::ChamferNote(ChamferNote::new(
                    1,
                    &format!("C{k}"),
                    &format!("R{k}"),
                    [10.0, 10.0],
                ))
            })
            .collect();
        let view = |id: u32| (id == 1).then_some((pl, &lines));
        let t = Instant::now();
        let shown = notes.iter().filter(|n| resolve(n, &view).is_ok()).count();
        let total = ms(t);
        assert_eq!(shown, 1000);
        let budget = 50.0;
        let flag = if total > budget { "  OVER" } else { "" };
        println!(
            "{:<56} {budget:>7.0} ms {total:>9.1} ms{flag}",
            "chamfer notes: 1 000 on 4 000 edges"
        );
        if total > budget {
            over.push("chamfer notes");
        }
    }
    // Arrange Dimensions over 1 000 horizontal dimensions above a view.
    if wanted("arrange dimensions") {
        use cadcraft3d::drawing::annot::Placement;
        use cadcraft3d::drawing::{DimKind, Dimension, PointRef, PointRole};
        let model = part_model(&box_with_circle(
            [80.0, 50.0, 10.0],
            20.0,
            10.0,
            5.0,
            true,
            10.0,
        ));
        let lines = view_lines_simplified(&model, &front, None, Simplify::default());
        let edges: Vec<String> = lines
            .edges
            .iter()
            .filter(|e| e.straight && e.visible)
            .filter_map(|e| e.name.clone())
            .collect();
        let pl = Placement {
            breaks: Default::default(),
            position: [200.0, 150.0],
            scale: 1.0,
            center: lines.center(),
        };
        let view = |v: u32| (v == 1).then_some((pl, &lines));
        let dims: Vec<Dimension> = (0..1000)
            .map(|k| {
                let e = edges[k % edges.len()].clone();
                Dimension {
                    shift: 0.0,
                    c: None,
                    arrows: Default::default(),
                    radial: Default::default(),
                    hide_ext: [false; 2],
                    dim: DimKind::Horizontal,
                    a: PointRef {
                        view: 1,
                        edge: e.clone(),
                        role: PointRole::Start,
                        other: None,
                    },
                    b: Some(PointRef {
                        view: 1,
                        edge: e,
                        role: PointRole::End,
                        other: None,
                    }),
                    text: [0.0, 40.0 + (k % 37) as f64],
                    precision: 2,
                    format: Default::default(),
                }
            })
            .collect();
        let refs: Vec<(u32, &Dimension)> = dims
            .iter()
            .enumerate()
            .map(|(k, d)| (k as u32, d))
            .collect();
        let t = Instant::now();
        let moved = cadcraft3d::drawing::arrange::arrange(&refs, &view, 10.0, 6.0);
        let total = ms(t);
        let budget = 100.0;
        let flag = if total > budget { "  OVER" } else { "" };
        println!(
            "{:<56} {budget:>7.0} ms {total:>9.1} ms ({} moved){flag}",
            "arrange dimensions: 1 000 above one view",
            moved.len()
        );
        if total > budget {
            over.push("arrange dimensions");
        }
    }
    // Three breaks in a view of 2 000 polylines of 50 points (100 000
    // points, a dense flat pattern or assembly view) and 500 cut-face loops.
    if wanted("break view") {
        use cadcraft3d::drawing::brk::{self, BreakOrientation, ViewBreak};
        use cadcraft3d::drawing::hlr::ViewLines;
        let visible: Vec<Vec<[f64; 2]>> = (0..2000)
            .map(|k| {
                let y = k as f64 * 0.1;
                (0..50)
                    .map(|i| [i as f64 * 20.0, y + (i % 2) as f64])
                    .collect()
            })
            .collect();
        let section: Vec<Vec<[f64; 2]>> = (0..500)
            .map(|k| {
                let y = k as f64 * 0.4;
                vec![
                    [0.0, y],
                    [1000.0, y],
                    [1000.0, y + 0.3],
                    [0.0, y + 0.3],
                    [0.0, y],
                ]
            })
            .collect();
        let lines = ViewLines {
            visible_src: vec![None; visible.len()],
            visible,
            section,
            min: [0.0, 0.0],
            max: [1000.0, 201.0],
            ..Default::default()
        };
        let breaks = [
            ViewBreak::new(BreakOrientation::Horizontal, 100.0, 300.0),
            ViewBreak::new(BreakOrientation::Horizontal, 500.0, 700.0),
            ViewBreak::new(BreakOrientation::Vertical, 50.0, 120.0),
        ];
        let t = Instant::now();
        let broken = brk::apply(&lines, &breaks, 0.5);
        let total = ms(t);
        let budget = 50.0;
        let flag = if total > budget { "  OVER" } else { "" };
        println!(
            "{:<56} {budget:>7.0} ms {total:>9.1} ms ({} pieces){flag}",
            "break view: 3 breaks over 100 000 points",
            broken.visible.len()
        );
        if total > budget {
            over.push("break view");
        }
    }
    if std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_none() {
        assert!(over.is_empty(), "over budget: {over:?}");
    }
}

/// A plate with an n × n grid of Ø3 holes (one cut patterned).
/// Holes along each side of the holed plate: 50 (2 500 holes), 10 on shared CI runners
/// (`CADCRAFT3D_NO_BUDGETS`: no budget to measure; building the 2 500-hole plate itself took
/// 20+ minutes there, 2026-11-12, ROADMAP K11).
fn holes_side() -> u32 {
    if std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some() {
        10
    } else {
        50
    }
}

fn holes_plate(n: u32) -> PartDocument {
    use cadcraft3d::part::{LineRef, PatternDirection, PatternFeature, PatternKind, PullRef};
    let s = 5.0;
    let size = s * f64::from(n) + 5.0;
    let mut part = box_with_circle([size, size, 5.0], 5.0, 5.0, 1.5, true, 1.0);
    let mut p = PatternFeature::rectangular();
    p.features = vec!["Extrusion1".into()];
    if let PatternKind::Rectangular { first, second } = &mut p.kind {
        (first.dir, first.count, first.spacing) = (Some(PullRef::Line(LineRef::Origin(0))), n, s);
        *second = Some(PatternDirection {
            dir: Some(PullRef::Line(LineRef::Origin(1))),
            count: n,
            spacing: s,
            ..PatternDirection::new()
        });
    }
    part.add_pattern(p).unwrap();
    part
}
