//! Speed budgets of typical operations (`docs/PERF.md`): each case runs a
//! few times and its median must stay within its budget. A new feature
//! adds its case here; a case over budget means looking for a faster way,
//! not raising the number.
//!
//! The budgets are for the test profile (our crate at opt-level 1,
//! dependencies at 3); release builds are faster.
//!
//! **Resource log** (owner, 2026-10-26): every case also records what its
//! median run used and what the machine had — CPU time of this process (and
//! so the cores it kept busy), peak and growth of its memory, the machine's
//! CPU load over the run and how much of it came from other programs — in the
//! table and in `target/perf-log/perf-<unix time>.jsonl` (first line: the
//! machine: CPU, cores, RAM total / free, OS). A budget missed while other
//! programs kept the machine busy says so (`docs/PERF.md`, "Resource log").

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use cadcraft3d::kernel::{Point3, Real};
use cadcraft3d::part::blend::{edge_ref, tangent_chain};
use cadcraft3d::part::{
    BlendFeature, EdgeRef, ExtentDirection, ExtrudeFeature, Operation, PartDocument, ProfileRef,
    SketchOptions, SketchPlacement,
};

/// A coil of a Ø2 circle at radius 10 about Z (5 mm pitch): `turns`,
/// closed ends or not; with `rod`, a triangle cut 6 turns into a Ø20 rod.
fn coil_part(turns: Real, closed: bool, rod: bool) -> PartDocument {
    use cadcraft3d::part::work::LineRef;
    use cadcraft3d::part::{CoilAxis, CoilFeature, OriginPlane};
    use cadcraft3d::sketch::Point2;
    let o = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let mut part = PartDocument::default();
    if rod {
        let k = part
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        part.sketches[k]
            .sketch
            .add_circle(Point2::new(0.0, 0.0), 10.0)
            .unwrap();
        let r = part.sketches[k].sketch.regions();
        let pr = vec![ProfileRef::of(&r[0], r[0].interior_point())];
        part.add_extrude(k, ExtrudeFeature::new(pr, 30.0)).unwrap();
    }
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &o)
        .unwrap();
    let sk = &mut part.sketches[k].sketch;
    if rod {
        let a = sk.add_point(Point2::new(10.5, 4.0));
        let b = sk.add_point(Point2::new(9.0, 5.0));
        let c = sk.add_point(Point2::new(10.5, 6.0));
        sk.add_line_between(a, b).unwrap();
        sk.add_line_between(b, c).unwrap();
        sk.add_line_between(c, a).unwrap();
    } else {
        sk.add_circle(Point2::new(10.0, 0.0), 1.0).unwrap();
    }
    let r = sk.regions();
    let pr = vec![ProfileRef::of(&r[0], r[0].interior_point())];
    let mut c = CoilFeature::new(pr, CoilAxis::Line(LineRef::Origin(2)));
    (c.pitch, c.revolutions) = (if rod { 3.0 } else { 5.0 }, turns);
    c.start.closed = closed;
    c.end.closed = closed;
    if rod {
        c.operation = Operation::Cut;
    }
    part.add_coil(k, c).unwrap();
    part
}

/// An open box 60 × 40 × 20 (2 mm walls) with a web network (3 webs) or
/// one web with two bosses, sketched on the rim plane.
fn rib_part(network: bool) -> PartDocument {
    use cadcraft3d::part::{OriginPlane, PlaneRef, RibFeature, WorkDef, WorkFeature, WorkPlaneDef};
    use cadcraft3d::sketch::Point2;
    let o = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let mut part = PartDocument::default();
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    part.sketches[k]
        .sketch
        .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(60.0, 40.0))
        .unwrap();
    let r = part.sketches[k].sketch.regions();
    let pr = vec![ProfileRef::of(&r[0], r[0].interior_point())];
    part.add_extrude(k, ExtrudeFeature::new(pr, 20.0)).unwrap();
    let wp = part
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: 20.0,
        })))
        .unwrap();
    let on = SketchPlacement {
        plane: PlaneRef::Work(wp),
        ..Default::default()
    };
    let k = part.create_sketch(on.clone(), &o).unwrap();
    part.sketches[k]
        .sketch
        .add_rectangle_two_point(Point2::new(2.0, 2.0), Point2::new(58.0, 38.0))
        .unwrap();
    let r = part.sketches[k].sketch.regions();
    let pr = vec![ProfileRef::of(&r[0], r[0].interior_point())];
    let mut cut = ExtrudeFeature::new(pr, 18.0);
    cut.operation = Operation::Cut;
    cut.direction = ExtentDirection::Flipped;
    part.add_extrude(k, cut).unwrap();
    let k = part.create_sketch(on, &o).unwrap();
    let sk = &mut part.sketches[k].sketch;
    let mut lines = vec![sk.add_line(Point2::new(2.0, 20.0), Point2::new(58.0, 20.0))];
    let mut web = if network {
        lines.push(sk.add_line(Point2::new(20.0, 2.0), Point2::new(20.0, 38.0)));
        lines.push(sk.add_line(Point2::new(40.0, 2.0), Point2::new(40.0, 38.0)));
        RibFeature::new(lines, 2.0)
    } else {
        let a = sk.add_point(Point2::new(20.0, 20.0));
        let b = sk.add_point(Point2::new(40.0, 20.0));
        let mut w = RibFeature::new(lines, 2.0);
        w.boss.centers = vec![a, b];
        w
    };
    web.extend = true;
    part.add_rib(k, web).unwrap();
    part
}

/// What one run used and what the machine was doing meanwhile.
#[derive(Clone, Copy, Debug, Default)]
struct Usage {
    /// CPU time of this process (all threads), ms.
    cpu_ms: f64,
    /// Highest resident memory of this process during the run, MB.
    peak_mb: f64,
    /// Resident memory when the run started, MB.
    start_mb: f64,
    /// The whole machine's CPU load over the run (all cores), %.
    machine_pct: f64,
    /// The part of it this process did not cause (other programs), %.
    others_pct: f64,
}

/// The usage of the last median run (taken by [`Rows::push`]).
static LAST: Mutex<Option<Usage>> = Mutex::new(None);

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// This process's CPU time (ms) and resident memory (bytes) now.
fn own(sys: &mut System, pid: Pid) -> (f64, u64) {
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        false,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
    sys.process(pid)
        .map_or((0.0, 0), |p| (p.accumulated_cpu_time() as f64, p.memory()))
}

/// Runs `f` once and measures it: wall time (ms) and [`Usage`]. Memory is
/// sampled every 5 ms on a thread of its own (its peak), the machine's load
/// is the average between the refreshes before and after the run.
fn measured(f: &mut impl FnMut()) -> (f64, Usage) {
    let Ok(pid) = sysinfo::get_current_pid() else {
        let t0 = Instant::now();
        f();
        return (t0.elapsed().as_secs_f64() * 1000.0, Usage::default());
    };
    let mut sys = System::new();
    sys.refresh_cpu_usage();
    let (cpu0, mem0) = own(&mut sys, pid);
    let stop = Arc::new(AtomicBool::new(false));
    let peak = Arc::new(Mutex::new(mem0));
    let sampler = {
        let (stop, peak) = (stop.clone(), peak.clone());
        std::thread::spawn(move || {
            let mut s = System::new();
            while !stop.load(Ordering::Relaxed) {
                let (_, m) = own(&mut s, pid);
                if let Ok(mut p) = peak.lock() {
                    *p = (*p).max(m);
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        })
    };
    let t0 = Instant::now();
    f();
    let wall = t0.elapsed().as_secs_f64() * 1000.0;
    stop.store(true, Ordering::Relaxed);
    let _ = sampler.join();
    sys.refresh_cpu_usage();
    let (cpu1, mem1) = own(&mut sys, pid);
    let cores = sys.cpus().len().max(1) as f64;
    let machine = f64::from(sys.global_cpu_usage());
    let cpu_ms = (cpu1 - cpu0).max(0.0);
    // This process's share of the machine over the run.
    let mine = if wall > 0.0 {
        100.0 * cpu_ms / (wall * cores)
    } else {
        0.0
    };
    let peak = peak.lock().map_or(mem1, |p| (*p).max(mem1));
    (
        wall,
        Usage {
            cpu_ms,
            peak_mb: mb(peak),
            start_mb: mb(mem0),
            machine_pct: machine,
            others_pct: (machine - mine).max(0.0),
        },
    )
}

/// The machine the budgets ran on (the log's first line).
fn machine() -> String {
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();
    let brand = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_owned())
        .unwrap_or_default();
    format!(
        "{{\"machine\":{{\"cpu\":{:?},\"logical_cores\":{},\"physical_cores\":{},\"ram_total_mb\":{:.0},\"ram_free_mb\":{:.0},\"os\":{:?},\"arch\":{:?}}}}}",
        brand,
        sys.cpus().len(),
        System::physical_core_count().unwrap_or(0),
        mb(sys.total_memory()),
        mb(sys.available_memory()),
        System::long_os_version().unwrap_or_default(),
        System::cpu_arch(),
    )
}

/// The budget table: (case, budget ms, median ms, what the median run used).
#[derive(Default)]
struct Rows<'a>(Vec<(&'a str, f64, f64, Option<Usage>)>);

impl<'a> Rows<'a> {
    /// A case; its usage is the median run's (from [`median_ms`]).
    fn push(&mut self, (case, budget, ms): (&'a str, f64, f64)) {
        let usage = LAST.lock().ok().and_then(|mut u| u.take());
        // As it goes: a case that never ends is the one after the last line (`--nocapture`).
        eprintln!("{case}: {ms:.1} ms (budget {budget:.0})");
        self.0.push((case, budget, ms, usage));
    }
}

/// Budgets of the Face Draft Symmetric and Shell Rounded Corners cases (ms).
const BUDGET_SYMMETRIC_DRAFT: f64 = 700.0;
/// Project Cut Edges of a 60 × 60 plate with 36 holes (docs/PERF.md).
const BUDGET_CUT_EDGES: f64 = 60.0;
/// Project Geometry of that plate's top face, every loop.
const BUDGET_PROJECT_FACE: f64 = 60.0;
const BUDGET_ROUNDED_SHELL: f64 = 400.0;
const BUDGET_COMBINE: f64 = 300.0;
const BUDGET_SPLIT: f64 = 500.0;
/// Analyze Interference of 20 overlapping 36-hole plates: 19 BSP
/// intersections of 10k-triangle meshes on the cores (24 cores 0.29 s, one
/// thread 2.4 s).
const BUDGET_INTERFERENCE: f64 = 1000.0;
/// Placing a pattern's copies runs after every solve and drag step, so it
/// must stay well inside a frame.
const BUDGET_PATTERN_PLACE: f64 = 16.0;
/// One kernel call (`split_body`, the section through four rounds at an
/// angle) is ~0.8 s; classifying the parts by volume added 1.4 s (removed).
const BUDGET_SPLIT_INCLINED: f64 = 1500.0;

/// Median wall time (ms) of `runs` calls; the median run's [`Usage`] is
/// kept for the table.
fn median_ms(runs: usize, mut f: impl FnMut()) -> f64 {
    let mut t: Vec<(f64, Usage)> = (0..runs).map(|_| measured(&mut f)).collect();
    t.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (ms, usage) = t[t.len() / 2];
    if let Ok(mut last) = LAST.lock() {
        *last = Some(usage);
    }
    ms
}

/// `ms` within `budget`, or budgets are off (`CADCRAFT3D_NO_BUDGETS=1`: shared CI runners have
/// no stable timing; the results are still checked).
fn within(ms: f64, budget: f64) -> bool {
    ms < budget || std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some()
}

/// Box with 8 fillets r5.
fn box_with_rounds() -> PartDocument {
    let (a, b, h, r) = (40.0, 30.0, 20.0, 5.0);
    let mut part = PartDocument::with_box("Box1", [a, b, h]).unwrap();
    let f = |x: &str, y: &str, hint: [Real; 3]| EdgeRef {
        faces: [format!("Box1:{x}"), format!("Box1:{y}")],
        hint,
    };
    part.add_blend(BlendFeature::fillet(
        vec![
            f("Front", "Right", [a, 0.0, h / 2.0]),
            f("Right", "Back", [a, b, h / 2.0]),
            f("Back", "Left", [0.0, b, h / 2.0]),
            f("Left", "Front", [0.0, 0.0, h / 2.0]),
            f("Bottom", "Front", [a / 2.0, 0.0, 0.0]),
            f("Bottom", "Right", [a, b / 2.0, 0.0]),
            f("Bottom", "Back", [a / 2.0, b, 0.0]),
            f("Bottom", "Left", [0.0, b / 2.0, 0.0]),
        ],
        r,
    ))
    .unwrap();
    part
}

/// The edges round the top of [`box_with_rounds`].
fn top_chain(part: &PartDocument) -> Vec<EdgeRef> {
    let top = part
        .body
        .edges()
        .find(|(e, _)| {
            edge_ref(&part.body, *e).is_some_and(|x| {
                x.faces.contains(&"Box1:Top".to_owned())
                    && x.faces.contains(&"Box1:Front".to_owned())
            })
        })
        .map(|(e, _)| e)
        .unwrap();
    tangent_chain(&part.body, top)
}

/// The fillet/chamfer acceptance part: box, 8 fillets r5, top-loop chamfer 2.
fn rounded_box() -> PartDocument {
    let mut part = box_with_rounds();
    let chain = top_chain(&part);
    part.add_blend(BlendFeature::chamfer(chain, 2.0)).unwrap();
    part
}

/// A 40 mm cube with a 32×32 pocket 36 deep (4 mm walls).
fn hollow() -> PartDocument {
    let s = 40.0;
    let mut part = PartDocument::with_box("Box1", [s, s, s]).unwrap();
    let opts = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = part
        .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
        .unwrap();
    let plane = part.sketches[i].sketch.plane.clone();
    let a = plane.project(&Point3::new(4.0, 4.0, s));
    let b = plane.project(&Point3::new(36.0, 36.0, s));
    let sk = &mut part.sketches[i].sketch;
    sk.add_rectangle_two_point(a, b).unwrap();
    let r = sk.regions();
    let pocket = r.iter().find(|x| x.holes.is_empty()).unwrap();
    let mut ex = ExtrudeFeature::new(vec![ProfileRef::of(pocket, pocket.interior_point())], 36.0);
    ex.direction = ExtentDirection::Flipped;
    ex.operation = Operation::Cut;
    part.add_extrude(i, ex).unwrap();
    part
}

/// The hollow box's edges below the rim (outer and inner).
fn below_rim(part: &PartDocument) -> Vec<EdgeRef> {
    part.body
        .edges()
        .filter_map(|(e, _)| edge_ref(&part.body, e))
        .filter(|r| r.hint[2] < 40.0 - 1e-6)
        .collect()
}

/// A box with one round feature on its top at (x, y): a through hole
/// (`cut`) or a boss `h` high (`Extrusion1`).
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

/// A rectangular pattern of `Extrusion1`, n1 × n2 at `s` along X and Y.
fn pattern_grid(n1: u32, n2: u32, s: Real) -> cadcraft3d::part::PatternFeature {
    use cadcraft3d::part::{LineRef, PatternDirection, PatternFeature, PatternKind, PullRef};
    let mut p = PatternFeature::rectangular();
    p.features = vec!["Extrusion1".into()];
    if let PatternKind::Rectangular { first, second } = &mut p.kind {
        (first.dir, first.count, first.spacing) = (Some(PullRef::Line(LineRef::Origin(0))), n1, s);
        *second = Some(PatternDirection {
            dir: Some(PullRef::Line(LineRef::Origin(1))),
            count: n2,
            spacing: s,
            ..PatternDirection::new()
        });
    }
    p
}

/// A 30-feature part: a box, 15 blocks (New Solid) side by side and a
/// hole cut into each of the first 14 (Cut limited to its block).
fn blocks_30() -> PartDocument {
    use cadcraft3d::part::OriginPlane;
    use cadcraft3d::sketch::Point2;
    let mut part = PartDocument::with_box("Box1", [10.0, 10.0, 5.0]).unwrap();
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let xy = || SketchPlacement::on_origin_plane(OriginPlane::XY);
    for k in 0..15 {
        let x0 = 20.0 + 20.0 * k as Real;
        let j = part.create_sketch(xy(), &opts).unwrap();
        part.sketches[j]
            .sketch
            .add_rectangle_two_point(Point2::new(x0, 0.0), Point2::new(x0 + 10.0, 10.0))
            .unwrap();
        let rg = part.sketches[j].sketch.regions();
        let mut ex = ExtrudeFeature::new(vec![ProfileRef::of(&rg[0], rg[0].interior_point())], 5.0);
        ex.operation = Operation::NewSolid;
        let block = part.add_extrude(j, ex).unwrap();
        if k == 14 {
            break;
        }
        let j = part.create_sketch(xy(), &opts).unwrap();
        let c = part.sketches[j]
            .sketch
            .plane
            .project(&Point3::new(x0 + 5.0, 5.0, 0.0));
        part.sketches[j].sketch.add_circle(c, 2.0).unwrap();
        let rg = part.sketches[j].sketch.regions();
        let mut ex = ExtrudeFeature::new(vec![ProfileRef::of(&rg[0], rg[0].interior_point())], 1.0);
        ex.operation = Operation::Cut;
        ex.extent = cadcraft3d::part::Extent::ThroughAll;
        ex.solids = vec![block];
        part.add_extrude(j, ex).unwrap();
    }
    part
}

/// Sweep / Loft cases (`docs/spec/5.1-sweep.md`, `5.2-loft.md`): a profile
/// on XY and a path on XZ, or sections on planes parallel to XY.
fn sweep_part(twist_deg: Real, square: bool) -> PartDocument {
    use cadcraft3d::part::{OriginPlane, PathRef, SweepFeature};
    use cadcraft3d::sketch::Point2;
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let mut part = PartDocument::default();
    let a = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    if square {
        part.sketches[a]
            .sketch
            .add_rectangle_two_point(Point2::new(-5.0, -5.0), Point2::new(5.0, 5.0))
            .unwrap();
    } else {
        part.sketches[a]
            .sketch
            .add_circle(Point2::new(0.0, 0.0), 4.0)
            .unwrap();
    }
    let b = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &o)
        .unwrap();
    {
        let s = &mut part.sketches[b].sketch;
        if square {
            s.add_line(Point2::new(0.0, 0.0), Point2::new(0.0, 40.0));
        } else {
            let c = s.add_point(Point2::new(30.0, 0.0));
            let t = s.add_point(Point2::new(30.0, 30.0));
            let z = s.add_point(Point2::new(0.0, 0.0));
            s.add_arc(c, t, z).unwrap();
        }
    }
    let r = part.sketches[a].sketch.regions();
    let path = PathRef::Sketch {
        sketch: part.sketches[b].id.clone(),
        curves: part.sketches[b]
            .sketch
            .entities()
            .map(|(id, _)| id)
            .collect(),
    };
    let mut def = SweepFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], path);
    def.twist = twist_deg.to_radians();
    part.add_sweep(a, def).unwrap();
    part
}

/// The owner's session (2026-10-20): a circle R17.72 on XY along an
/// interpolation spline on YZ (a sweep along points, smooth B-spline walls).
fn sweep_spline_part() -> PartDocument {
    use cadcraft3d::part::{OriginPlane, PathRef, SweepFeature};
    use cadcraft3d::sketch::Point2;
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let mut part = PartDocument::default();
    let a = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    part.sketches[a]
        .sketch
        .add_circle(Point2::new(0.0, 0.0), 17.72)
        .unwrap();
    let b = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::YZ), &o)
        .unwrap();
    {
        let s = &mut part.sketches[b].sketch;
        let ids = [(0.0, 0.0), (0.0, 16.73), (9.20, 44.53), (36.42, 80.02)]
            .iter()
            .map(|(x, y)| s.add_point(Point2::new(*x, *y)))
            .collect();
        s.add_interp_spline(ids).unwrap();
    }
    let r = part.sketches[a].sketch.regions();
    let path = PathRef::Sketch {
        sketch: part.sketches[b].id.clone(),
        curves: part.sketches[b]
            .sketch
            .entities()
            .map(|(id, _)| id)
            .collect(),
    };
    let def = SweepFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], path);
    part.add_sweep(a, def).unwrap();
    part
}

fn loft_part(n: usize) -> PartDocument {
    use cadcraft3d::part::{
        LoftFeature, LoftSection, OriginPlane, PlaneRef, WorkDef, WorkFeature, WorkPlaneDef,
    };
    use cadcraft3d::sketch::Point2;
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let mut part = PartDocument::default();
    let mut secs = Vec::new();
    for k in 0..n {
        let placement = if k == 0 {
            SketchPlacement::on_origin_plane(OriginPlane::XY)
        } else {
            let wp = part
                .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                    base: PlaneRef::Origin(OriginPlane::XY),
                    distance: 15.0 * k as Real,
                })))
                .unwrap();
            SketchPlacement {
                plane: PlaneRef::Work(wp),
                ..Default::default()
            }
        };
        let i = part.create_sketch(placement, &o).unwrap();
        let sk = &mut part.sketches[i].sketch;
        if k % 2 == 0 {
            sk.add_rectangle_two_point(Point2::new(-10.0, -10.0), Point2::new(10.0, 10.0))
                .unwrap();
        } else {
            sk.add_circle(Point2::new(0.0, 0.0), 9.0).unwrap();
        }
        let r = sk.regions();
        secs.push(LoftSection::Profile {
            sketch: part.sketches[i].id.clone(),
            profile: ProfileRef::of(&r[0], r[0].interior_point()),
        });
    }
    part.add_loft(LoftFeature::new(secs)).unwrap();
    part
}

/// Guided lofts (`docs/spec/5.2-loft.md`): `rails` a Ø20 bottle on two arc
/// rails, `center` a Ø10 circle along a quarter arc R50, `area` an area loft
/// of squares 20 → 40 over 100 mm, `direction` two squares with a 60° start,
/// `ring` a closed loop of six circles.
fn loft_guided_part(kind: &str) -> PartDocument {
    use cadcraft3d::kernel::Vector3;
    use cadcraft3d::part::{
        ConditionKind, LineRef, LoftCondition, LoftFeature, LoftGuide, LoftSection, OriginPlane,
        PathRef, PlaneRef, WorkDef, WorkFeature, WorkPlaneDef,
    };
    use cadcraft3d::sketch::Point2;
    let o = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let mut part = PartDocument::default();
    let on = |part: &mut PartDocument, plane: PlaneRef| -> usize {
        part.create_sketch(
            SketchPlacement {
                plane,
                ..Default::default()
            },
            &o,
        )
        .unwrap()
    };
    let height = |part: &mut PartDocument, z: Real| -> PlaneRef {
        if z == 0.0 {
            return PlaneRef::Origin(OriginPlane::XY);
        }
        PlaneRef::Work(
            part.add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                base: PlaneRef::Origin(OriginPlane::XY),
                distance: z,
            })))
            .unwrap(),
        )
    };
    let through_z = |part: &mut PartDocument, theta: Real| -> PlaneRef {
        let want = Vector3::new(theta.cos(), theta.sin(), 0.0);
        if want.y.abs() < 1e-12 {
            return PlaneRef::Origin(OriginPlane::XZ);
        }
        for angle in [theta, -theta] {
            let wp = part
                .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Angle {
                    base: PlaneRef::Origin(OriginPlane::XZ),
                    axis: LineRef::Origin(2),
                    angle,
                })))
                .unwrap();
            if part.work.planes[&wp].normal.dot(&want).abs() < 1e-9 {
                return PlaneRef::Work(wp);
            }
        }
        panic!("no plane");
    };
    let uv = |part: &PartDocument, k: usize, q: Point3| {
        let c = part.sketches[k].sketch.plane.project(&q);
        Point2::new(c.x, c.y)
    };
    // An arc on sketch k from a to b about centre c (model points), CCW
    // or not.
    let arc = |part: &mut PartDocument, k: usize, c: Point3, a: Point3, b: Point3, ccw: bool| {
        let (c, a, b) = (uv(part, k, c), uv(part, k, a), uv(part, k, b));
        let s = &mut part.sketches[k].sketch;
        let (pc, pa, pb) = (s.add_point(c), s.add_point(a), s.add_point(b));
        let e = if ccw {
            s.add_arc(pc, pa, pb)
        } else {
            s.add_arc(pc, pb, pa)
        }
        .unwrap();
        PathRef::Sketch {
            sketch: part.sketches[k].id.clone(),
            curves: vec![e],
        }
    };
    let section = |part: &PartDocument, k: usize| {
        let r = part.sketches[k].sketch.regions();
        LoftSection::Profile {
            sketch: part.sketches[k].id.clone(),
            profile: ProfileRef::of(&r[0], r[0].interior_point()),
        }
    };
    let square = |part: &mut PartDocument, k: usize, w: Real| {
        part.sketches[k]
            .sketch
            .add_rectangle_two_point(
                Point2::new(-w / 2.0, -w / 2.0),
                Point2::new(w / 2.0, w / 2.0),
            )
            .unwrap();
    };
    let def = match kind {
        "rails" => {
            let mut ks = Vec::new();
            for z in [0.0, 100.0] {
                let pl = height(&mut part, z);
                let k = on(&mut part, pl);
                part.sketches[k]
                    .sketch
                    .add_circle(Point2::new(0.0, 0.0), 10.0)
                    .unwrap();
                ks.push(k);
            }
            let xz = on(&mut part, PlaneRef::Origin(OriginPlane::XZ));
            // Arcs through (±10, 0), (±20, 50), (±10, 100): centres (∓110, 50).
            let r1 = arc(
                &mut part,
                xz,
                Point3::new(-110.0, 0.0, 50.0),
                Point3::new(10.0, 0.0, 0.0),
                Point3::new(10.0, 0.0, 100.0),
                true,
            );
            let r2 = arc(
                &mut part,
                xz,
                Point3::new(110.0, 0.0, 50.0),
                Point3::new(-10.0, 0.0, 0.0),
                Point3::new(-10.0, 0.0, 100.0),
                false,
            );
            let mut d = LoftFeature::new(ks.iter().map(|&k| section(&part, k)).collect());
            d.rails = vec![r1, r2];
            d
        }
        "center" => {
            let mut ks = Vec::new();
            for theta in [0.0, std::f64::consts::FRAC_PI_2] {
                let pl = through_z(&mut part, theta);
                let k = on(&mut part, pl);
                let c = uv(
                    &part,
                    k,
                    Point3::new(50.0 * theta.cos(), 50.0 * theta.sin(), 0.0),
                );
                part.sketches[k].sketch.add_circle(c, 5.0).unwrap();
                ks.push(k);
            }
            let xy = on(&mut part, PlaneRef::Origin(OriginPlane::XY));
            let c = arc(
                &mut part,
                xy,
                Point3::origin(),
                Point3::new(50.0, 0.0, 0.0),
                Point3::new(0.0, 50.0, 0.0),
                true,
            );
            let mut d = LoftFeature::new(ks.iter().map(|&k| section(&part, k)).collect());
            d.guide = LoftGuide::CenterLine;
            d.center_line = Some(c);
            d
        }
        "smooth" => {
            // A 20 mm box's top joined to a 14 mm square 30 mm above, Smooth (G2) at the box.
            part = PartDocument::with_box("Box1", [20.0, 20.0, 10.0]).unwrap();
            let pl = height(&mut part, 40.0);
            let k = on(&mut part, pl);
            part.sketches[k]
                .sketch
                .add_rectangle_two_point(Point2::new(3.0, 3.0), Point2::new(17.0, 17.0))
                .unwrap();
            let mut d = LoftFeature::new(vec![
                LoftSection::FaceLoop(cadcraft3d::part::FaceRef {
                    face: "Box1:Top".into(),
                    hint: [10.0, 10.0, 10.0],
                }),
                section(&part, k),
            ]);
            d.operation = cadcraft3d::part::Operation::Join;
            d.conditions = vec![LoftCondition {
                kind: ConditionKind::Smooth,
                angle: std::f64::consts::FRAC_PI_2,
                weight: 1.0,
                plane: None,
            }];
            d
        }
        "area" | "direction" => {
            let mut ks = Vec::new();
            for (z, w) in [
                (0.0, 20.0),
                (100.0, if kind == "area" { 40.0 } else { 20.0 }),
            ] {
                let pl = height(&mut part, z);
                let k = on(&mut part, pl);
                square(&mut part, k, w);
                ks.push(k);
            }
            let mut d = LoftFeature::new(ks.iter().map(|&k| section(&part, k)).collect());
            if kind == "area" {
                let xz = on(&mut part, PlaneRef::Origin(OriginPlane::XZ));
                let (a, b) = (
                    uv(&part, xz, Point3::origin()),
                    uv(&part, xz, Point3::new(0.0, 0.0, 100.0)),
                );
                let e = part.sketches[xz].sketch.add_line(a, b);
                d.guide = LoftGuide::AreaLoft;
                d.center_line = Some(PathRef::Sketch {
                    sketch: part.sketches[xz].id.clone(),
                    curves: vec![e],
                });
            } else {
                d.conditions = vec![LoftCondition {
                    kind: ConditionKind::Direction,
                    angle: 60f64.to_radians(),
                    weight: 0.5,
                    plane: None,
                }];
            }
            d
        }
        _ => {
            let mut ks = Vec::new();
            for i in 0..6 {
                let theta = std::f64::consts::TAU * i as Real / 6.0;
                let pl = through_z(&mut part, theta);
                let k = on(&mut part, pl);
                let c = uv(
                    &part,
                    k,
                    Point3::new(40.0 * theta.cos(), 40.0 * theta.sin(), 0.0),
                );
                part.sketches[k].sketch.add_circle(c, 5.0).unwrap();
                ks.push(k);
            }
            let mut d = LoftFeature::new(ks.iter().map(|&k| section(&part, k)).collect());
            d.closed_loop = true;
            d
        }
    };
    part.add_loft(def).unwrap();
    part
}

/// Project Geometry: `n` circles on XY projected (as circles) into a
/// sketch on a work plane 20 above, then (`sweep`) the owner's case: a Ø8
/// circle swept along a spline between two projected centres.
fn links_part(n: usize, sweep: bool) -> PartDocument {
    use cadcraft3d::part::{
        OriginPlane, PathRef, PlaneRef, SketchGeo, SweepFeature, WorkDef, WorkFeature, WorkPlaneDef,
    };
    use cadcraft3d::sketch::{Constraint, Entity, Point2};
    let o = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let mut part = PartDocument::default();
    let a = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    for k in 0..n {
        let (x, y) = ((k % 20) as Real * 10.0, (k / 20) as Real * 10.0);
        part.sketches[a]
            .sketch
            .add_circle(Point2::new(x, y), 4.0)
            .unwrap();
    }
    let wp = part
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: if sweep { 55.0 } else { 20.0 },
        })))
        .unwrap();
    let on_wp = SketchPlacement {
        plane: PlaneRef::Work(wp),
        ..Default::default()
    };
    let b = part.create_sketch(on_wp, &o).unwrap();
    let id = part.sketches[a].id.clone();
    if !sweep {
        let circles: Vec<_> = part.sketches[a].sketch.entities().map(|(e, _)| e).collect();
        for e in circles {
            part.project_sketch_geometry(b, &id, SketchGeo::Curve { entity: e }, false)
                .unwrap();
        }
        part.regenerate().unwrap();
        return part;
    }
    part.sketches[b]
        .sketch
        .add_circle(Point2::new(0.0, 30.0), 4.0)
        .unwrap();
    let c = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::YZ), &o)
        .unwrap();
    let center = |p: &PartDocument, k: usize| {
        p.sketches[k]
            .sketch
            .entities()
            .find_map(|(_, e)| match e {
                Entity::Circle { center, .. } => Some(*center),
                _ => None,
            })
            .unwrap()
    };
    let (ca, cb) = (center(&part, a), center(&part, b));
    let idb = part.sketches[b].id.clone();
    let ka = part
        .project_sketch_geometry(c, &id, SketchGeo::Point { point: ca }, false)
        .unwrap();
    let kb = part
        .project_sketch_geometry(c, &idb, SketchGeo::Point { point: cb }, false)
        .unwrap();
    let (pa, pb) = (
        part.sketches[c].links[ka].points[0],
        part.sketches[c].links[kb].points[0],
    );
    let sk = &mut part.sketches[c].sketch;
    let mid = sk.add_point(Point2::new(4.0, 30.0));
    sk.add_constraint(Constraint::Fix {
        point: mid,
        at: Point2::new(4.0, 30.0),
    })
    .unwrap();
    let spline = sk.add_interp_spline(vec![pa, mid, pb]).unwrap();
    // Only the first circle (n = 1) is the profile.
    let r = part.sketches[a].sketch.regions();
    let pr = vec![ProfileRef::of(&r[0], r[0].interior_point())];
    let path = PathRef::Sketch {
        sketch: part.sketches[c].id.clone(),
        curves: vec![spline],
    };
    part.add_sweep(a, SweepFeature::new(pr, path)).unwrap();
    part
}

/// Hidden line removal of three views of a 100-hole plate (ms).
const BUDGET_HLR: f64 = 400.0;

/// The rim teeth case (ms).
const RIM_TEETH_BUDGET: f64 = 1500.0;

#[test]
fn speed_budgets() {
    // Shared CI runners have no stable timing (`CADCRAFT3D_NO_BUDGETS=1`).
    if std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some() {
        return;
    }
    // (case, budget ms, median ms, usage)
    let mut rows = Rows::default();

    // Frame Analysis: a grid of 312 beams, static and 8 modes.
    {
        use cadcraft3d::analysis::beam::{Beam, BeamMaterial, BeamSection, Load, Model, V3};
        let n = 12;
        let at = |i: usize, j: usize| i * (n + 1) + j;
        let section = BeamSection {
            area: 421.0,
            iu: 9.32e4,
            iv: 9.32e4,
            j: 15.7e4,
            wu: 4.66e3,
            wv: 4.66e3,
            wt: 7.0e3,
            au: 210.0,
            av: 210.0,
        };
        let material = BeamMaterial {
            e: 210_000.0,
            g: 81_000.0,
            rho: 7.85e-9,
        };
        let mut m = Model::default();
        for i in 0..=n {
            for j in 0..=n {
                m.nodes
                    .push(V3::new(i as f64 * 500.0, j as f64 * 500.0, 0.0));
            }
        }
        let beam = |start, end, u| Beam {
            start,
            end,
            u,
            section,
            material,
            release_start: [false; 6],
            release_end: [false; 6],
        };
        for i in 0..=n {
            for j in 0..n {
                m.beams.push(beam(at(i, j), at(i, j + 1), V3::x()));
                m.beams.push(beam(at(j, i), at(j + 1, i), V3::y()));
            }
        }
        for c in [at(0, 0), at(0, n), at(n, 0), at(n, n)] {
            m.held.push((c, [true; 6]));
        }
        m.loads.push(Load::Node {
            node: at(n / 2, n / 2),
            force: V3::new(0.0, 0.0, -1000.0),
            moment: V3::zeros(),
        });
        // Recognize Relationships' Find on 300 blocks side by side (spec 7.7c).
        {
            use cadcraft3d::assembly::recognize::{Options, recognize};
            use cadcraft3d::assembly::tree::Linked;
            use cadcraft3d::document::{
                AssemblyDocument, DocRef, DocumentData, DocumentId, Project,
            };
            let mut p = Project::new("grid");
            let part = PartDocument::with_box("Box1", [20.0, 20.0, 10.0]).unwrap();
            let id = p.add_document("Block", DocumentData::Part(part));
            let mut a = AssemblyDocument::default();
            for i in 0..15 {
                for j in 0..20 {
                    let t = cadcraft3d::kernel::Transform3::translation(
                        20.0 * i as Real,
                        20.0 * j as Real,
                        0.0,
                    );
                    a.place(DocRef::local(id), "Block", t, i == 0 && j == 0);
                }
            }
            let top = DocRef::local(DocumentId::new_random());
            let linked = Linked::new();
            let mut n = 0;
            let ms = median_ms(3, || {
                n = recognize(&p, &linked, top, &a, &Options::default())
                    .proposals
                    .len();
            });
            assert!(n >= 299, "every block related: {n}");
            rows.push((
                "assembly: Recognize Relationships' Find on 300 blocks side by side",
                150.0,
                ms,
            ));
        }
        // Recognize Relationships' Find on a STEP import: 60 bolted joints (lower plate, upper
        // plate, bolt, nut; 240 components) written as one STEP assembly and imported, curved
        // parts meshed as the importer meshes them (spec 7.7c).
        {
            use cadcraft3d::assembly::import::step_project;
            use cadcraft3d::assembly::recognize::{Options, recognize};
            use cadcraft3d::assembly::tree::Linked;
            use cadcraft3d::document::{DocRef, DocumentData, Project};
            use cadcraft3d::kernel::exact::{StepProduct, step_bodies, step_text};
            use cadcraft3d::part::primitive::add_primitive;
            use cadcraft3d::part::{
                ExtentDirection, ExtrudeFeature, Operation, OriginPlane, PlaneRef,
                PrimitiveFeature, PrimitiveKind, SketchPlacement,
            };
            use cadcraft3d::sketch::Point2;
            let xy = || SketchPlacement::on_origin_plane(OriginPlane::XY);
            let on = |face: &str| SketchPlacement {
                plane: PlaneRef::Face(face.into()),
                ..Default::default()
            };
            let at0 = || [Point2::new(0.0, 0.0)];
            // A block 2a × 2b × h with a hole of radius r through its centre.
            let block = |a: Real, b: Real, h: Real, r: Real| {
                let mut part = PartDocument::default();
                let f = PrimitiveFeature::extrude(&part, h);
                add_primitive(
                    &mut part,
                    PrimitiveKind::Box,
                    xy(),
                    &[at0()[0], Point2::new(a, b)],
                    f,
                )
                .unwrap();
                let mut e = ExtrudeFeature::new(Vec::new(), h + 2.0);
                e.operation = Operation::Cut;
                e.direction = ExtentDirection::Flipped;
                add_primitive(
                    &mut part,
                    PrimitiveKind::Cylinder,
                    on("Extrusion1:End"),
                    &[at0()[0], Point2::new(r, 0.0)],
                    PrimitiveFeature::Extrude(e),
                )
                .unwrap();
                part
            };
            // A bolt: a head of radius 7 and height 5, a shank of radius 4 and length 21.
            let bolt = || {
                let mut part = PartDocument::default();
                let f = PrimitiveFeature::extrude(&part, 5.0);
                add_primitive(
                    &mut part,
                    PrimitiveKind::Cylinder,
                    xy(),
                    &[at0()[0], Point2::new(7.0, 0.0)],
                    f,
                )
                .unwrap();
                let mut e = ExtrudeFeature::new(Vec::new(), 21.0);
                e.operation = Operation::Join;
                add_primitive(
                    &mut part,
                    PrimitiveKind::Cylinder,
                    on("Extrusion1:Start"),
                    &[at0()[0], Point2::new(4.0, 0.0)],
                    PrimitiveFeature::Extrude(e),
                )
                .unwrap();
                part
            };
            let mut parts = [
                block(20.0, 20.0, 10.0, 4.0),
                block(20.0, 20.0, 6.0, 4.0),
                bolt(),
                block(7.0, 7.0, 5.0, 4.0),
            ];
            let mut solids = Vec::new();
            for p in &mut parts {
                p.regenerate().unwrap();
                solids.extend(p.exact_bodies.0.iter().cloned());
            }
            let text = step_text(&solids, "Bolted").unwrap();
            let mut read = step_bodies(&text, "Import1").unwrap();
            let mut children = Vec::new();
            for k in 0..60 {
                let (x, y) = (100.0 * (k % 10) as Real, 100.0 * (k / 10) as Real);
                for (b, (name, z)) in [
                    ("Lower", 0.0),
                    ("Upper", 10.0),
                    ("Bolt", 16.0),
                    ("Nut", -5.0),
                ]
                .into_iter()
                .enumerate()
                {
                    children.push(StepProduct {
                        name: format!("{name}{k}"),
                        transform: nalgebra::Matrix4::new_translation(&nalgebra::Vector3::new(
                            x, y, z,
                        )),
                        bodies: vec![b],
                        children: Vec::new(),
                    });
                }
            }
            read.tree = vec![StepProduct {
                name: "Bolted".into(),
                transform: nalgebra::Matrix4::identity(),
                bodies: Vec::new(),
                children,
            }];
            let mut p = Project::new("bolted");
            let made = step_project(&read, &text, "bolted.step", &mut p).unwrap();
            p.rebuild_unmeshed_parts();
            let top = made.top.unwrap();
            let Some(DocumentData::Assembly(a)) = p.document(top).map(|d| d.data.clone()) else {
                panic!("no assembly");
            };
            let linked = Linked::new();
            let mut n = 0;
            let ms = median_ms(3, || {
                n = recognize(&p, &linked, DocRef::local(top), &a, &Options::default())
                    .proposals
                    .len();
            });
            assert!(n >= 180, "every bolt, plate and nut related: {n}");
            rows.push((
                "assembly: Recognize Relationships' Find on a STEP import of 240 bolted components",
                150.0,
                ms,
            ));
        }
        rows.push((
            "frame analysis: static run of a grid of 312 beams",
            100.0,
            median_ms(5, || {
                m.solve_static(21).unwrap();
            }),
        ));
        rows.push((
            "frame analysis: the 8 lowest modes of a grid of 312 beams",
            2000.0,
            median_ms(3, || {
                m.solve_modes(8, 4).unwrap();
            }),
        ));
    }
    // A bent member: the section swept along a line, an arc and a line.
    {
        use cadcraft3d::part::frame::{Library, MemberPiece};
        let lib = Library::builtin();
        let s = lib
            .find("Square hollow section (EN 10219)", "40x40x3")
            .unwrap();
        let path = [
            MemberPiece::Line {
                a: [0.0, 0.0, 0.0],
                b: [0.0, 0.0, 200.0],
            },
            MemberPiece::Arc {
                a: [0.0, 0.0, 200.0],
                center: [150.0, 0.0, 200.0],
                axis: [0.0, 1.0, 0.0],
                angle: std::f64::consts::FRAC_PI_2,
            },
            MemberPiece::Line {
                a: [150.0, 0.0, 350.0],
                b: [250.0, 0.0, 350.0],
            },
        ];
        rows.push((
            "frame: a bent SHS 40x40x3 member (line, arc, line)",
            200.0,
            median_ms(3, || {
                s.member_part_path(&path, None).unwrap();
            }),
        ));
    }

    // Selection: filtering, resolving and ordering 10k candidates under the
    // cursor (Select Other over a dense faceted part) stays far below a frame.
    {
        use cadcraft3d::command::selection::{
            Candidate, Category, Filter, Priority, filter_candidates,
        };
        let cands: Vec<Candidate> = (0..10_000)
            .map(|i| Candidate {
                cat: Category::ALL[i % Category::ALL.len()],
                dist: ((i * 7919) % 1000) as f32,
                surface: i % 5 == 0,
            })
            .collect();
        let mut f = Filter::all();
        f.set(Category::Edge, false);
        rows.push((
            "selection: filter + order 10k candidates (x10)",
            20.0,
            median_ms(5, || {
                for p in [Priority::FacesEdges, Priority::Features] {
                    for _ in 0..5 {
                        let r = filter_candidates(&cands, p, f);
                        assert!(!r.is_empty());
                    }
                }
            }),
        ));
    }

    // Part completion (2026-11-10, spec 1.10 / 2.3 / 2.9): also alone in
    // `part_completion_within_budget`.
    part_completion_rows(&mut rows);
    // Kernel update 5 (2026-12-08): also alone in `kernel_update5_within_budget`.
    kernel_update5_rows(&mut rows);

    // Plastic parts: a grill with ribs, four thread bosses, a rule fillet (no cache hits).
    {
        use cadcraft3d::part::blend::edge_ref;
        use cadcraft3d::part::plastic::boss::BossOp;
        use cadcraft3d::part::plastic::grill::{GrillCurves, GrillOp};
        use cadcraft3d::part::plastic::lip::LipOp;
        use cadcraft3d::part::plastic::rest::RestOp;
        use cadcraft3d::part::plastic::rule_fillet::{FilletRule, RuleFilletOp, RuleRow};
        use cadcraft3d::part::plastic::snap_fit::SnapFitOp;
        use cadcraft3d::part::work::WorkPlaneDef;
        use cadcraft3d::part::{
            BodyOp, BodyOpFeature, ExtrudeFeature, OriginPlane, PlaneRef, ProfileRef,
            SketchOptions, SketchPlacement, WorkDef, WorkFeature,
        };
        let opts = SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..Default::default()
        };
        let sketch_at = |p: &mut PartDocument, z: f64| {
            let wp = p
                .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                    base: PlaneRef::Origin(OriginPlane::XY),
                    distance: z,
                })))
                .unwrap();
            p.create_sketch(
                SketchPlacement {
                    plane: PlaneRef::Work(wp),
                    ..Default::default()
                },
                &opts,
            )
            .unwrap()
        };
        let mut grill = PartDocument::with_box("Box1", [200.0, 100.0, 3.0]).unwrap();
        let i = sketch_at(&mut grill, -5.0);
        let sk = &mut grill.sketches[i].sketch;
        sk.add_rectangle_two_point(
            nalgebra::Point2::new(20.0, 20.0),
            nalgebra::Point2::new(180.0, 80.0),
        )
        .unwrap();
        let ribs: Vec<_> = (1..16)
            .map(|k| {
                let x = 20.0 + 10.0 * k as f64;
                sk.add_line(
                    nalgebra::Point2::new(x, 10.0),
                    nalgebra::Point2::new(x, 90.0),
                )
            })
            .collect();
        let id = grill.sketches[i].id.clone();
        let mut op = GrillOp::new(id.clone());
        op.ribs = Some(GrillCurves {
            sketch: id,
            curves: ribs,
            thickness: 1.5,
            height: 2.0,
            top_offset: 0.0,
            bottom_offset: 0.0,
        });
        grill
            .add_body_op(BodyOpFeature::new(BodyOp::Grill(op)))
            .unwrap();
        rows.push((
            "Grill: 15 ribs on a plate, regenerate",
            1000.0,
            median_ms(3, || {
                let mut c = grill.clone();
                c.build_cache = Default::default();
                c.regenerate().unwrap();
            }),
        ));
        let mut boss = PartDocument::with_box("Box1", [200.0, 100.0, 3.0]).unwrap();
        let i = sketch_at(&mut boss, 20.0);
        for (x, y) in [(30.0, 25.0), (170.0, 25.0), (30.0, 75.0), (170.0, 75.0)] {
            boss.sketches[i]
                .sketch
                .add_center_point(nalgebra::Point2::new(x, y));
        }
        let op = BossOp::new(boss.sketches[i].id.clone());
        boss.add_body_op(BodyOpFeature::new(BodyOp::Boss(op)))
            .unwrap();
        rows.push((
            "Boss: 4 thread bosses on a plate, regenerate",
            300.0,
            median_ms(3, || {
                let mut c = boss.clone();
                c.build_cache = Default::default();
                c.regenerate().unwrap();
            }),
        ));
        let timed = |p: &PartDocument| {
            median_ms(3, || {
                let mut c = p.clone();
                c.build_cache = Default::default();
                c.regenerate().unwrap();
            })
        };
        let p2 = nalgebra::Point2::new;
        let mut rest = PartDocument::with_box("Box1", [200.0, 100.0, 3.0]).unwrap();
        let i = sketch_at(&mut rest, 8.0);
        rest.sketches[i]
            .sketch
            .add_rectangle_two_point(p2(40.0, 20.0), p2(60.0, 40.0))
            .unwrap();
        let op = RestOp::new(rest.sketches[i].id.clone(), 1.0);
        rest.add_body_op(BodyOpFeature::new(BodyOp::Rest(op)))
            .unwrap();
        rows.push(("Rest: on a plate, regenerate", 200.0, timed(&rest)));
        // Shaft generator: 12 stepped sections with chamfers, fillets and grooves.
        let shaft = {
            use cadcraft3d::design::shaft::{EdgeFeature, RingGroove, Section, ShaftDesign};
            let mut d = ShaftDesign::default();
            for k in 0..12 {
                let dia = 30.0 + 4.0 * Real::from(k.min(11 - k));
                let mut s = Section::cylinder(dia, 25.0);
                s.start = EdgeFeature::Fillet(0.8);
                s.grooves.push(RingGroove {
                    at: 10.0,
                    width: 1.2,
                    depth: 0.6,
                    relief: false,
                });
                d.sections.push(s);
            }
            d.sections[0].start = EdgeFeature::Chamfer(1.0);
            d.sections[11].end = EdgeFeature::Chamfer(1.0);
            cadcraft3d::design::shaft::part(&d).unwrap()
        };
        rows.push(("Shaft: 12 sections, regenerate", 100.0, timed(&shaft)));
        // The starter shaft with two keyways and a bore at each end (Extrude Cuts).
        let keyed = {
            use cadcraft3d::design::shaft::{Bore, ShaftDesign};
            let mut d = ShaftDesign::starter();
            d.sections[1].keyway = Some(45.0);
            d.sections[3].keyway = Some(45.0);
            d.bore_left = Some(Bore {
                d: 10.0,
                depth: 30.0,
            });
            d.bore_right = Some(Bore {
                d: 10.0,
                depth: 20.0,
            });
            cadcraft3d::design::shaft::part(&d).unwrap()
        };
        rows.push((
            "Shaft: 2 keyways and 2 bores, regenerate",
            1500.0,
            timed(&keyed),
        ));
        // A 40-tooth spur gear: its tooth outline as arcs, one extrusion.
        let gear = {
            use cadcraft3d::design::gear::GearPair;
            let pair = GearPair::default();
            let g = pair.geometry().unwrap();
            cadcraft3d::design::gear_model::gear_part(&pair, &g, 1, 20.0).unwrap()
        };
        rows.push(("Spur gear: 40 teeth, regenerate", 1500.0, timed(&gear)));
        // A gear with a hub groove in its bore (Key's hub, no Boolean) and the
        // same groove cut into a plain gear through a UCS (Extrude Cut).
        let (keyed_gear, cut_gear) = {
            use cadcraft3d::design::gear::GearPair;
            let pair = GearPair::default();
            let g = pair.geometry().unwrap();
            let k = cadcraft3d::design::key::size_for(20.0).unwrap();
            let a = cadcraft3d::design::gear_model::gear_part_keyed(
                &pair,
                &g,
                1,
                20.0,
                Some((k.b, k.t2)),
            )
            .unwrap();
            let mut b = cadcraft3d::design::gear_model::gear_part(&pair, &g, 1, 20.0).unwrap();
            b.regenerate().unwrap();
            cadcraft3d::design::gear_model::cut_hub_groove(
                &mut b,
                &cadcraft3d::kernel::Transform3::identity(),
                10.0,
                k.b,
                k.t2,
            )
            .unwrap();
            (a, b)
        };
        rows.push((
            "Spur gear: 40 teeth with a hub groove, regenerate",
            1500.0,
            timed(&keyed_gear),
        ));
        rows.push((
            "Spur gear: hub groove cut through a UCS, regenerate",
            2500.0,
            timed(&cut_gear),
        ));
        // A compression spring: 8 coils of Ø2 wire, one Coil (Key / spring generators).
        let spring = {
            use cadcraft3d::design::spring::{Ends, G_SPRING_STEEL, Spring};
            cadcraft3d::design::gear_model::spring_part(&Spring {
                wire: 2.0,
                mean_diameter: 18.0,
                active: 6.0,
                free_length: 50.0,
                ends: Ends::Closed,
                g: G_SPRING_STEEL,
            })
            .unwrap()
        };
        rows.push((
            "Compression spring: 8 coils, regenerate",
            1500.0,
            timed(&spring),
        ));
        // The generator's model: closed and ground ends, transitions, the wire's
        // surface as a mesh body (Compression Spring OK).
        let spring_ends = {
            use cadcraft3d::design::spring_model::{End, SpringModel, spring_part};
            spring_part(&SpringModel {
                wire: 2.0,
                mean_diameter: 18.0,
                active: 6.0,
                free_length: 50.0,
                ends: [End::default(); 2],
            })
            .unwrap()
        };
        rows.push((
            "Compression spring with ground ends: mesh body, regenerate",
            200.0,
            timed(&spring_ends),
        ));
        // Teeth as deep as a revolved rim's chamfer, the first on the revolve's seam, and a
        // circular pattern of 24: the kernel made the tooth's Cut invalid and the part was
        // rebuilt faceted at every regeneration (owner, 2026-11-12).
        let teeth = {
            use common::rim::{Blend, Case, Teeth, build};
            build(Case {
                blend: Blend::Chamfer,
                size: 2.0,
                depth: 2.0,
                from_top: true,
                through: true,
                teeth: Teeth::Pattern(24),
            })
            .unwrap()
        };
        rows.push((
            "Rim teeth: 24 as deep as the chamfer, one on the seam, regenerate",
            RIM_TEETH_BUDGET,
            timed(&teeth),
        ));
        let mut snap = PartDocument::with_box("Box1", [200.0, 100.0, 3.0]).unwrap();
        let i = sketch_at(&mut snap, 3.0);
        for (x, y) in [(30.0, 25.0), (170.0, 25.0), (30.0, 75.0), (170.0, 75.0)] {
            snap.sketches[i].sketch.add_center_point(p2(x, y));
        }
        let op = SnapFitOp::new(snap.sketches[i].id.clone());
        snap.add_body_op(BodyOpFeature::new(BodyOp::SnapFit(op)))
            .unwrap();
        rows.push((
            "Snap Fit: 4 hooks on a plate, regenerate",
            200.0,
            timed(&snap),
        ));
        let mut post = PartDocument::with_box("Box1", [200.0, 100.0, 3.0]).unwrap();
        let i = sketch_at(&mut post, 3.0);
        post.sketches[i]
            .sketch
            .add_circle(p2(50.0, 30.0), 3.0)
            .unwrap();
        let r: Vec<ProfileRef> = post.sketches[i]
            .sketch
            .regions()
            .iter()
            .map(|r| ProfileRef::of(r, r.interior_point()))
            .collect();
        let mut ex = ExtrudeFeature::new(r, 10.0);
        ex.operation = cadcraft3d::part::Operation::Join;
        let id = post.add_extrude(i, ex).unwrap();
        let op = RuleFilletOp {
            rows: vec![RuleRow::features(vec![id], FilletRule::AllEdges, 1.0)],
            exclude_faces: Vec::new(),
            remove_merged: false,
        };
        post.add_body_op(BodyOpFeature::new(BodyOp::RuleFillet(op)))
            .unwrap();
        rows.push((
            "Rule Fillet: a post's edges, regenerate",
            200.0,
            timed(&post),
        ));
        let mut ring = PartDocument::default();
        let i = ring
            .create_sketch(
                SketchPlacement {
                    plane: PlaneRef::Origin(OriginPlane::XY),
                    ..Default::default()
                },
                &opts,
            )
            .unwrap();
        let sk = &mut ring.sketches[i].sketch;
        sk.add_rectangle_two_point(p2(0.0, 0.0), p2(100.0, 60.0))
            .unwrap();
        sk.add_rectangle_two_point(p2(3.0, 3.0), p2(97.0, 57.0))
            .unwrap();
        let r: Vec<ProfileRef> = sk
            .regions()
            .iter()
            .filter(|r| !r.holes.is_empty())
            .map(|r| ProfileRef::of(r, r.interior_point()))
            .collect();
        let mut ex = ExtrudeFeature::new(r, 10.0);
        ex.operation = cadcraft3d::part::Operation::NewSolid;
        ring.add_extrude(i, ex).unwrap();
        let body = ring.body.clone();
        let inner: Vec<_> = body
            .visible_edges()
            .into_iter()
            .filter(|&e| {
                body.sample_edge(e, &Default::default()).is_ok_and(|q| {
                    q.iter().all(|v| {
                        (v.z - 10.0).abs() < 1e-6
                            && v.x > 2.0
                            && v.x < 98.0
                            && v.y > 2.0
                            && v.y < 58.0
                    })
                })
            })
            .filter_map(|e| edge_ref(&body, e))
            .collect();
        let mut op = LipOp::new(inner, 1.0, 1.0);
        op.pull = Some(cadcraft3d::part::work::LineRef::Origin(2));
        ring.add_body_op(BodyOpFeature::new(BodyOp::Lip(op)))
            .unwrap();
        rows.push((
            "Lip: a closed rim of 4 edges, regenerate",
            100.0,
            timed(&ring),
        ));
    }

    // Emboss: 12 pads on a plate, one feature (a timed clone: no cache hits).
    {
        use cadcraft3d::part::emboss::EmbossOp;
        use cadcraft3d::part::{BodyOp, BodyOpFeature, SketchOptions, SketchPlacement};
        let mut p = PartDocument::with_box("Box1", [200.0, 100.0, 20.0]).unwrap();
        let opts = SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..Default::default()
        };
        let i = p
            .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
            .unwrap();
        let plane = p.sketches[i].sketch.plane.clone();
        let uv = |x: f64, y: f64| plane.project(&Point3::new(x, y, 20.0));
        for k in 0..12 {
            let x = 10.0 + 15.0 * k as f64;
            let (a, b) = (uv(x, 20.0), uv(x + 10.0, 80.0));
            p.sketches[i].sketch.add_rectangle_two_point(a, b).unwrap();
        }
        let id = p.sketches[i].id.clone();
        p.add_body_op(BodyOpFeature::new(BodyOp::Emboss(EmbossOp::new(id, 2.0))))
            .unwrap();
        rows.push((
            "Emboss: 12 pads on a plate, regenerate",
            500.0,
            median_ms(3, || {
                let mut c = p.clone();
                c.build_cache = Default::default();
                c.regenerate().unwrap();
            }),
        ));
    }

    // A word extruded from a plate (Arial where it is installed: CI has only the fixture's font).
    if cadcraft3d::sketch::fonts::installed("Arial") {
        use cadcraft3d::part::{
            ExtrudeFeature, Operation, ProfileRef, SketchOptions, SketchPlacement,
        };
        use cadcraft3d::sketch::fonts::LoadedFont;
        use cadcraft3d::sketch::text::TextSpec;
        let font = LoadedFont::find("Arial", false, false).unwrap();
        let mut p = PartDocument::with_box("Box1", [100.0, 60.0, 20.0]).unwrap();
        let opts = SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..Default::default()
        };
        let i = p
            .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
            .unwrap();
        let plane = p.sketches[i].sketch.plane.clone();
        let at = plane.project(&Point3::new(8.0, 45.0, 20.0));
        p.sketches[i]
            .sketch
            .add_text(at, 0.0, TextSpec::new("Text Ab1", "Arial", 12.0), &font)
            .unwrap();
        let r: Vec<ProfileRef> = p.sketches[i]
            .sketch
            .regions()
            .iter()
            .map(|r| ProfileRef::of(r, r.interior_point()))
            .collect();
        let mut ex = ExtrudeFeature::new(r, 2.0);
        ex.operation = Operation::Join;
        p.add_extrude(i, ex).unwrap();
        rows.push((
            "text: a word of 7 letters joined to a plate, regenerate",
            6000.0,
            median_ms(3, || {
                let mut c = p.clone();
                c.build_cache = Default::default();
                c.regenerate().unwrap();
            }),
        ));
    }

    // Emboss on a curved face and wrapped round it.
    {
        use cadcraft3d::part::emboss::{EmbossKind, EmbossOp};
        use cadcraft3d::part::shell::FaceRef;
        use cadcraft3d::part::work::WorkPlaneDef;
        use cadcraft3d::part::{
            BodyOp, BodyOpFeature, ExtrudeFeature, Operation, OriginPlane, PlaneRef, ProfileRef,
            SketchOptions, SketchPlacement, WorkDef, WorkFeature,
        };
        let opts = SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..Default::default()
        };
        let mut p = PartDocument::default();
        let i = p
            .create_sketch(
                SketchPlacement {
                    plane: PlaneRef::Origin(OriginPlane::XY),
                    ..Default::default()
                },
                &opts,
            )
            .unwrap();
        let sk = &mut p.sketches[i].sketch;
        sk.add_circle(nalgebra::Point2::new(0.0, 0.0), 20.0)
            .unwrap();
        let r: Vec<ProfileRef> = sk
            .regions()
            .iter()
            .map(|r| ProfileRef::of(r, r.interior_point()))
            .collect();
        let mut ex = ExtrudeFeature::new(r, 60.0);
        ex.operation = Operation::NewSolid;
        p.add_extrude(i, ex).unwrap();
        let wp = p
            .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                base: PlaneRef::Origin(OriginPlane::XZ),
                distance: -25.0,
            })))
            .unwrap();
        let i = p
            .create_sketch(
                SketchPlacement {
                    plane: PlaneRef::Work(wp),
                    ..Default::default()
                },
                &opts,
            )
            .unwrap();
        let plane = p.sketches[i].sketch.plane.clone();
        let uv = |x: f64, z: f64| plane.project(&Point3::new(x, 25.0, z));
        let (a, b) = (uv(-5.0, 20.0), uv(5.0, 40.0));
        p.sketches[i].sketch.add_rectangle_two_point(a, b).unwrap();
        let id = p.sketches[i].id.clone();
        let wall = p
            .body
            .faces()
            .find(|(_, f)| {
                matches!(
                    p.body.surface(f.surface),
                    Some(cadcraft3d::kernel::Surface::Cylinder(_))
                )
            })
            .and_then(|(_, f)| f.name.clone())
            .unwrap();
        for (name, budget, wrap) in [
            ("Emboss: a pad on a cylinder, projected", 3000.0, false),
            ("Emboss: a pad wrapped round a cylinder", 1500.0, true),
        ] {
            let mut op = EmbossOp::new(id.clone(), 2.0);
            op.style = EmbossKind::EmbossFromFace;
            if wrap {
                op.wrap = Some(FaceRef {
                    face: wall.clone(),
                    hint: [0.0, 20.0, 30.0],
                });
            } else {
                // Towards the cylinder.
                if plane.normal.y > 0.0 {
                    op.side = cadcraft3d::part::emboss::EmbossSide::Direction2;
                }
            }
            let mut q = p.clone();
            q.add_body_op(BodyOpFeature::new(BodyOp::Emboss(op)))
                .unwrap();
            rows.push((
                name,
                budget,
                median_ms(3, || {
                    let mut c = q.clone();
                    c.build_cache = Default::default();
                    c.regenerate().unwrap();
                }),
            ));
        }
    }

    let rb = rounded_box();
    rows.push((
        "regenerate the rounded box (box, 8 fillets, chamfer chain)",
        400.0,
        median_ms(3, || {
            let mut p = rb.clone();
            p.build_cache = Default::default(); // measure the build, not the cache
            p.regenerate().unwrap();
            assert!(p.exact);
        }),
    ));

    // A general Boolean over rounds: most of it was evaluating search grids (`presearch_grid`).
    let rounds = box_with_rounds();
    let chain = top_chain(&rounds);
    rows.push((
        "a chamfer wider than the rounds of a box's top (one ring cut, a general Boolean)",
        300.0,
        median_ms(3, || {
            let mut p = rounds.clone();
            p.build_cache = Default::default();
            p.add_blend(BlendFeature::chamfer(chain.clone(), 7.0))
                .unwrap();
            assert!(p.exact && p.feature_health.is_empty());
        }),
    ));

    rows.push((
        "build the hollow box (box, sketch on face, cut)",
        50.0,
        median_ms(3, || {
            let _ = hollow();
        }),
    ));

    let h = hollow();
    let e = below_rim(&h);
    rows.push((
        "fillet r2 of the hollow box's 20 edges below the rim",
        600.0,
        median_ms(3, || {
            let mut p = h.clone();
            p.build_cache = Default::default();
            p.add_blend(BlendFeature::fillet(e.clone(), 2.0)).unwrap();
        }),
    ));
    rows.push((
        "chamfer 2 of the same edges (wedge fallback)",
        1200.0,
        median_ms(3, || {
            let mut p = h.clone();
            p.build_cache = Default::default();
            p.add_blend(BlendFeature::chamfer(e.clone(), 2.0)).unwrap();
        }),
    ));

    // Select Tangencies (double click) on the filleted pocket: every inner
    // face (walls, rounds, bottom).
    let mut filleted = h.clone();
    filleted
        .add_blend(BlendFeature::fillet(e.clone(), 2.0))
        .unwrap();
    let wall = filleted
        .body
        .faces()
        .find(|(_, f)| {
            f.name
                .as_deref()
                .is_some_and(|n| n.starts_with("Extrusion1:Side"))
        })
        .map(|(id, _)| id)
        .unwrap();
    rows.push((
        "Select Tangencies on the filleted pocket's wall",
        50.0,
        median_ms(3, || {
            let faces = cadcraft3d::part::select::tangent_faces(&filleted.body, wall);
            assert!(faces.len() > 10, "{}", faces.len());
        }),
    ));

    // File > Export of the filleted hollow box: STL, STEP, GLB.
    for f in cadcraft3d::part::export::ExportFormat::ALL {
        rows.push((
            match f {
                cadcraft3d::part::export::ExportFormat::Stl => {
                    "export STL of the filleted hollow box"
                }
                cadcraft3d::part::export::ExportFormat::Step => {
                    "export STEP of the filleted hollow box"
                }
                cadcraft3d::part::export::ExportFormat::Glb => {
                    "export GLB of the filleted hollow box"
                }
                cadcraft3d::part::export::ExportFormat::Iges => {
                    "export IGES of the filleted hollow box"
                }
                cadcraft3d::part::export::ExportFormat::ThreeMf => {
                    "export 3MF of the filleted hollow box"
                }
            },
            200.0,
            median_ms(3, || {
                let b = cadcraft3d::part::export::export_bytes(&filleted, "Hollow", f).unwrap();
                assert!(b.len() > 1000);
            }),
        ));
    }

    // Export Face As of the filleted hollow box's planar faces (on the
    // main thread at the menu click: within a pick's budget, rule 20).
    {
        let planar: Vec<String> = filleted
            .body
            .faces()
            .filter(|(id, _)| {
                filleted
                    .body
                    .face_plane(*id)
                    .is_some_and(|p| p.normal.z.abs() > 1.0 - 1e-9)
            })
            .filter_map(|(_, f)| f.name.clone())
            .collect();
        assert!(!planar.is_empty());
        rows.push((
            "Export Face As (DXF + SVG) of the filleted hollow box's flat faces",
            50.0,
            median_ms(3, || {
                use cadcraft3d::part::face_export::{self, FaceFormat};
                let o = face_export::outline(&filleted.body, &planar).unwrap();
                assert!(face_export::text(&o, FaceFormat::Dxf).len() > 100);
                assert!(face_export::text(&o, FaceFormat::Svg).len() > 100);
            }),
        ));
    }

    // Materials: Physical Properties (mass, COG, inertia) and the face
    // appearances the viewport and the exports resolve.
    {
        let mut styled = filleted.clone();
        let lib = cadcraft3d::materials::builtin();
        styled.set_material(Some("Steel S235"), lib).unwrap();
        styled
            .set_appearance(
                &cadcraft3d::part::appearance::LookTarget::Feature("Extrusion1".into()),
                Some("ABS - Red"),
                lib,
            )
            .unwrap();
        rows.push((
            "Physical Properties of the filleted hollow box (Low)",
            100.0,
            median_ms(3, || {
                let p = cadcraft3d::part::physical::physical_properties(
                    &styled,
                    cadcraft3d::part::physical::Accuracy::Low,
                )
                .unwrap();
                assert!(p.total.mass > 0.0);
            }),
        ));
        rows.push((
            "resolve every face's appearance of the filleted hollow box",
            20.0,
            median_ms(3, || {
                let looks = cadcraft3d::part::appearance::Resolver::new(&styled).face_looks();
                assert!(looks.len() > 10);
            }),
        ));
    }

    // Select Mode Solid (All Rounds): every edge of the filleted pocket
    // classified convex / concave.
    rows.push((
        "All Rounds: classify the filleted hollow box's edges",
        100.0,
        median_ms(3, || {
            let r = cadcraft3d::part::select::solid_edges(
                &filleted.body,
                None,
                cadcraft3d::part::select::SolidEdges::Rounds,
            );
            assert!(!r.is_empty());
        }),
    ));

    // A sketch pattern dialog rebuilds its preview on a sketch copy; a
    // 10 × 10 grid of a rectangle must stay interactive.
    let mut grid = cadcraft3d::sketch::Sketch::default();
    let axis_x = grid.add_line(
        cadcraft3d::sketch::Point2::new(0.0, -5.0),
        cadcraft3d::sketch::Point2::new(10.0, -5.0),
    );
    let axis_y = grid.add_line(
        cadcraft3d::sketch::Point2::new(-5.0, 0.0),
        cadcraft3d::sketch::Point2::new(-5.0, 10.0),
    );
    let rect = grid
        .add_rectangle_two_point(
            cadcraft3d::sketch::Point2::new(0.0, 0.0),
            cadcraft3d::sketch::Point2::new(4.0, 6.0),
        )
        .unwrap();
    let dir = |line, spacing| cadcraft3d::sketch::PatternDirection {
        line,
        flip: false,
        count: 10,
        spacing,
        fitted: false,
    };
    rows.push((
        "sketch pattern preview: 10 x 10 rectangles",
        150.0,
        median_ms(3, || {
            let mut sk = grid.clone();
            sk.rectangular_pattern(&rect.entities, dir(axis_x, 8.0), Some(dir(axis_y, 10.0)))
                .unwrap();
            sk.solve().unwrap();
            assert_eq!(sk.patterns().next().unwrap().1.instances.len(), 99);
        }),
    ));

    let mut solved = grid.clone();
    solved
        .rectangular_pattern(&rect.entities, dir(axis_x, 8.0), Some(dir(axis_y, 10.0)))
        .unwrap();
    solved.solve().unwrap();
    rows.push((
        "sketch DOF analysis (glyphs, colours) of the 10 x 10 pattern",
        100.0,
        median_ms(3, || {
            let _ = solved.dof_analysis();
        }),
    ));

    // Dragging: a corner of the original moves, all 99 copies follow.
    let corner = rect.points[2];
    rows.push((
        "sketch drag step in the 10 x 10 pattern (solve after a move)",
        50.0,
        median_ms(3, || {
            let mut sk = solved.clone();
            let q = sk.point(corner).unwrap().position;
            sk.move_point(corner, q + cadcraft3d::sketch::Vector2::new(0.5, 0.3))
                .unwrap();
            sk.solve().unwrap();
        }),
    ));

    // A size changes with 60 points dimensioned from the moved corner: they
    // go with it (the first solve keeps their directions).
    let (mut sides, width) = {
        use cadcraft3d::sketch::{Constraint, Point2};
        let mut sk = cadcraft3d::sketch::Sketch::default();
        let r = sk
            .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 50.0))
            .unwrap();
        let (a, b) = (r.points[0], r.points[1]);
        sk.set_fixed(a, true).unwrap();
        let width = sk
            .add_constraint(Constraint::HorizontalDistance { a, b, value: 100.0 })
            .unwrap();
        let corner = sk.point(b).unwrap().position;
        for k in 0..60 {
            let t = f64::from(k) * 0.1;
            let p = sk.add_point(Point2::new(50.0 + t, 10.0 + t));
            let value = (sk.point(p).unwrap().position - corner).norm();
            sk.add_constraint(Constraint::Distance { a: p, b, value })
                .unwrap();
        }
        sk.solve().unwrap();
        (sk, width)
    };
    sides.set_dimension(width, 60.0).unwrap();
    rows.push((
        "sketch: a size changed, 60 points dimensioned from the moved corner keep their side",
        50.0,
        median_ms(3, || {
            let mut sk = sides.clone();
            sk.solve_keeping_sides().unwrap();
        }),
    ));

    // Shell of the rounded box (8 fillets and the chamfer chain before
    // it), the chamfered top removed: walls follow the rounds.
    rows.push((
        "shell 1.5 of the rounded box, top removed (add_shell)",
        600.0,
        median_ms(3, || {
            let mut p = rb.clone();
            p.build_cache = Default::default();
            let top = p.body.find_face("Box1:Top").unwrap();
            let mut def = cadcraft3d::part::ShellFeature::new(1.5);
            def.remove
                .push(cadcraft3d::part::shell::face_ref(&p.body, top, None).unwrap());
            p.add_shell(def).unwrap();
        }),
    ));

    // Thicken/Offset of the rounded box's top face (after the 8 fillets and
    // the chamfer chain): a 3 mm slab joined; then the same face offset into
    // a surface body.
    for (case, surface) in [
        (
            "thicken 3 the rounded box's top face (Join, add_body_op)",
            false,
        ),
        (
            "offset the rounded box's top face into a surface (add_body_op)",
            true,
        ),
    ] {
        rows.push((
            case,
            400.0,
            median_ms(3, || {
                use cadcraft3d::part::{BodyOp, BodyOpFeature, ThickenOp, ThickenOutput};
                let mut p = rb.clone();
                p.build_cache = Default::default();
                let top = p.body.find_face("Box1:Top").unwrap();
                let mut t = ThickenOp::new();
                t.faces
                    .push(cadcraft3d::part::shell::face_ref(&p.body, top, None).unwrap());
                t.distance = 3.0;
                t.automatic_face_chain = false;
                if surface {
                    t.output = ThickenOutput::Surface;
                }
                p.add_body_op(BodyOpFeature::new(BodyOp::Thicken(t)))
                    .unwrap();
            }),
        ));
    }

    // Copy Object of every face of the rounded box: into one solid, and into
    // surface bodies (the faces sorted into contiguous sets first).
    for (case, output) in [
        (
            "copy object: every face of the rounded box into a solid (add_body_op)",
            cadcraft3d::part::copy_object::CopyOutput::Solid,
        ),
        (
            "copy object: every face of the rounded box into surfaces (add_body_op)",
            cadcraft3d::part::copy_object::CopyOutput::Surface,
        ),
    ] {
        rows.push((
            case,
            800.0,
            median_ms(3, || {
                use cadcraft3d::part::copy_object::CopyObjectOp;
                use cadcraft3d::part::{BodyOp, BodyOpFeature};
                let mut p = rb.clone();
                p.build_cache = Default::default();
                let faces = p
                    .body
                    .faces()
                    .filter_map(|(f, _)| cadcraft3d::part::shell::face_ref(&p.body, f, None))
                    .collect();
                let op = CopyObjectOp {
                    faces,
                    output,
                    ..Default::default()
                };
                p.add_body_op(BodyOpFeature::new(BodyOp::CopyObject(op)))
                    .unwrap();
            }),
        ));
    }

    // Import: the rounded box written to STEP and read back as a base feature. Each run's text
    // differs by trailing blank lines, so the reader's cache of recent files never answers.
    {
        use cadcraft3d::part::import::ImportOp;
        use cadcraft3d::part::{BodyOp, BodyOpFeature};
        let text = cadcraft3d::kernel::exact::step_text(&rb.exact_bodies.0, "Box").unwrap();
        let mut k = 0;
        rows.push((
            "import: the rounded box from STEP (add_body_op)",
            60.0,
            median_ms(3, || {
                k += 1;
                let t = format!(
                    "{text}{}",
                    "
"
                    .repeat(k)
                );
                let mut p = cadcraft3d::part::PartDocument::default();
                p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
                    "b.step", t,
                ))))
                .unwrap();
            }),
        ));
    }

    // Mesh import (spec 7.7a 3.14): a binary STL of a sphere in 100 000 triangles, converted to
    // the embedded OBJ text and brought in as a mesh body.
    {
        use cadcraft3d::part::import::{ImportOp, mesh_text};
        use cadcraft3d::part::{BodyOp, BodyOpFeature};
        let (nu, nv) = (250usize, 200usize);
        let at = |i: usize, j: usize| {
            let (u, v) = (
                i as f64 / nu as f64 * std::f64::consts::TAU,
                j as f64 / nv as f64 * std::f64::consts::PI,
            );
            [
                (50.0 * v.sin() * u.cos()) as f32,
                (50.0 * v.sin() * u.sin()) as f32,
                (50.0 * v.cos()) as f32,
            ]
        };
        let mut tris: Vec<[[f32; 3]; 3]> = Vec::new();
        for j in 0..nv {
            for i in 0..nu {
                let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                tris.push([a, c, b]);
                tris.push([a, d, c]);
            }
        }
        let mut stl = vec![0u8; 80];
        stl.extend_from_slice(&(tris.len() as u32).to_le_bytes());
        for t in &tris {
            stl.extend_from_slice(&[0u8; 12]);
            for p in t {
                for v in p {
                    stl.extend_from_slice(&v.to_le_bytes());
                }
            }
            stl.extend_from_slice(&[0u8; 2]);
        }
        rows.push((
            "import: a binary STL of 100 000 triangles as a mesh body",
            1000.0,
            median_ms(3, || {
                let text = mesh_text(&stl, "sphere.stl", 1.0).unwrap();
                let mut p = cadcraft3d::part::PartDocument::default();
                p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
                    "sphere.stl",
                    text,
                ))))
                .unwrap();
            }),
        ));
    }

    // Frames: a member on each of the 12 edges of a box skeleton (each a part of the design file,
    // the section extruded by its length), then a solve that has nothing to change.
    {
        use cadcraft3d::assembly::GeomRef;
        use cadcraft3d::assembly::frame::{InsertOptions, Skeleton, insert, solve};
        use cadcraft3d::assembly::tree::Linked;
        use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentData, Project};
        use cadcraft3d::kernel::{TessellationOptions, Transform3};
        let mut base = Project::new("Frame");
        let sk = PartDocument::with_box("Box1", [400.0, 300.0, 200.0]).unwrap();
        let edges: Vec<Skeleton> = sk
            .body
            .edges()
            .filter_map(|(id, _)| {
                let pts = sk
                    .body
                    .sample_edge(id, &TessellationOptions::default())
                    .ok()?;
                let f = sk.body.edge_faces(id);
                let name = |k: usize| sk.body.face(f[k]).and_then(|x| x.name.clone());
                let m = cadcraft3d::kernel::Point3::from(
                    (pts[0].coords + pts[pts.len() - 1].coords) / 2.0,
                );
                Some(Skeleton::Edge(GeomRef::Edge {
                    occurrence: 1,
                    sub: Vec::new(),
                    edge: EdgeRef {
                        faces: [name(0)?, name(1)?],
                        hint: [m.x, m.y, m.z],
                    },
                }))
            })
            .collect();
        assert_eq!(edges.len(), 12);
        let skd = base.add_document("Skeleton", DocumentData::Part(sk));
        let mut a = AssemblyDocument::default();
        a.place(
            DocRef::local(skd),
            "Skeleton:1",
            Transform3::identity(),
            true,
        );
        let aid = base.add_document("Frame", DocumentData::Assembly(a));
        let o = InsertOptions {
            family: "Square hollow section (EN 10219)".into(),
            size: "40x40x3".into(),
            material: Some("Steel S235".into()),
            orientation: Default::default(),
            corners: Default::default(),
            layout: Default::default(),
            appearance: None,
            appearance_to_part: false,
        };
        let lib = cadcraft3d::part::frame::Library::builtin();
        // Miter of the four top edges' members: 8 end cuts (Trim Solid each), rebuilt in parallel.
        let top: Vec<Skeleton> = edges
            .iter()
            .filter(|e| matches!(e, Skeleton::Edge(GeomRef::Edge { edge, .. }) if (edge.hint[2] - 200.0).abs() < 1e-6))
            .cloned()
            .collect();
        assert_eq!(top.len(), 4);
        // The frame as a subassembly (spec 6.1 §3.6a): nothing moved, the check
        // that runs after every solve of the parent.
        {
            use cadcraft3d::assembly::frame_sub::{self, Target};
            let mut p = base.clone();
            let linked = Linked::new();
            let (frame, doc) = frame_sub::new_frame_assembly(&mut p, aid, "Frame0001").unwrap();
            let t = Target {
                top: aid,
                frame,
                doc,
                skeleton: "Skeleton0001",
            };
            let down: Vec<Skeleton> = edges
                .iter()
                .map(|e| frame_sub::skeleton_down(&mut p, &linked, t, e).unwrap())
                .collect();
            insert(&mut p, &linked, doc, &down, &o, lib, None).unwrap();
            rows.push((
                "frame: a frame assembly of 12 members follows, nothing moved",
                20.0,
                median_ms(5, || {
                    let s = frame_sub::follow(&mut p, &linked, aid).unwrap();
                    assert_eq!(s.moved, 0);
                }),
            ));
            // Refresh with an unchanged table: every member compared, nothing rebuilt.
            rows.push((
                "frame: Refresh of a 12-member frame, table unchanged",
                5.0,
                median_ms(5, || {
                    let done = cadcraft3d::assembly::frame::refresh(&mut p, &linked, doc, &[], lib)
                        .unwrap();
                    assert!(done.is_empty());
                }),
            ));
            // Change of all 12 members' material (spec 6.1 §3.3): every part rebuilt once.
            {
                let ids: Vec<u32> = match p.document(doc).map(|d| &d.data) {
                    Some(DocumentData::Assembly(a)) => {
                        a.frames[0].members.iter().map(|m| m.occurrence).collect()
                    }
                    _ => panic!("no frame assembly"),
                };
                let mut alu = o.clone();
                alu.material = Some("Aluminium 6061-T6".into());
                rows.push((
                    "frame: Change of the material of 12 members",
                    400.0,
                    median_ms(3, || {
                        let mut q = p.clone();
                        cadcraft3d::assembly::frame::change_keeping(
                            &mut q, &linked, doc, &ids, &alu, &o, lib,
                        )
                        .unwrap();
                    }),
                ));
            }
            // The browser's overlap warning (spec 6.1 §3.1a): every member's line.
            rows.push((
                "frame: overlapping members of a 12-member frame",
                5.0,
                median_ms(5, || {
                    let f = match p.document(doc).map(|d| &d.data) {
                        Some(DocumentData::Assembly(a)) => a,
                        _ => panic!("no frame assembly"),
                    };
                    let pairs = cadcraft3d::assembly::frame::overlapping_members(&p, &linked, f);
                    assert!(pairs.is_empty());
                }),
            ));
            // The skeleton placed in a variant: the reference follows it, the
            // members are rebuilt to its lines (a box 400 long becomes 600).
            let sk = match p.document(aid).map(|d| &d.data) {
                Some(DocumentData::Assembly(a)) => a.occurrences[0].component.document,
                _ => panic!("no assembly"),
            };
            let v = match p.document_mut(sk).map(|d| &mut d.data) {
                Some(DocumentData::Part(part)) => {
                    let name = part
                        .parameter_table()
                        .into_iter()
                        .find(|r| (r.value - 400.0).abs() < 1e-9)
                        .map(|r| r.name)
                        .unwrap();
                    let v = part.new_variant();
                    part.set_parameter_expr(&name, "600 mm").unwrap();
                    part.variants_sync();
                    part.activate_variant(cadcraft3d::part::variants::PRIMARY)
                        .unwrap();
                    v
                }
                _ => panic!("no skeleton part"),
            };
            rows.push((
                "frame: 12 members follow the skeleton's variant (and back)",
                400.0,
                median_ms(3, || {
                    for chosen in [Some(v), None] {
                        if let Some(DocumentData::Assembly(a)) =
                            p.document_mut(aid).map(|d| &mut d.data)
                        {
                            a.occurrences[0].component.variant = chosen;
                        }
                        let with = cadcraft3d::assembly::tree::with_variants(&p, &linked);
                        frame_sub::follow(&mut p, &with, aid).unwrap();
                        let s = frame_sub::follow(&mut p, &with, aid).unwrap();
                        assert!(s.sick.is_empty(), "{:?}", s.sick);
                    }
                }),
            ));
        }
        // Remove Overlapping Members over a large frame: 1000 lines, a third
        // of the first 750 doubled by a shorter one on them.
        {
            use cadcraft3d::assembly::frame::{overlap_drops, overlapping_pairs};
            use cadcraft3d::kernel::Point3;
            let mut lines = Vec::new();
            for k in 0..750u32 {
                let (x, y) = (Real::from(k % 25) * 100.0, Real::from(k / 25) * 100.0);
                lines.push((k, (Point3::new(x, y, 0.0), Point3::new(x, y + 100.0, 0.0))));
                if k % 3 == 0 {
                    let short = (Point3::new(x, y + 50.0, 0.0), Point3::new(x, y + 90.0, 0.0));
                    lines.push((10_000 + k, short));
                }
            }
            assert_eq!(lines.len(), 1000);
            let all: Vec<_> = lines.iter().map(|(_, l)| Some(*l)).collect();
            rows.push((
                "frame: overlap check and drops of 1000 member lines",
                20.0,
                median_ms(5, || {
                    assert_eq!(overlapping_pairs(&lines).len(), 250);
                    assert_eq!(overlap_drops(&all, 0).len(), 250);
                }),
            ));
        }
        rows.push((
            "frame: miter the 4 SHS 40x40x3 members of a rectangle (8 cuts)",
            300.0,
            median_ms(3, || {
                let mut p = base.clone();
                let (_, occs) = insert(&mut p, &Linked::new(), aid, &top, &o, lib, None).unwrap();
                let a = match p.document(aid).map(|d| &d.data) {
                    Some(DocumentData::Assembly(a)) => a.clone(),
                    _ => panic!("no assembly"),
                };
                let pairs =
                    cadcraft3d::assembly::frame::meeting_pairs(&p, &Linked::new(), &a, &occs);
                assert_eq!(pairs.len(), 4);
                let s = cadcraft3d::assembly::frame::add_miter(
                    &mut p,
                    &Linked::new(),
                    aid,
                    &pairs,
                    0.0,
                    Default::default(),
                )
                .unwrap();
                assert!(s.sick.is_empty(), "{:?}", s.sick);
            }),
        ));
        // Notch: each of the 4 uprights notched by the top member along X at its corner
        // (4 extruded cuts of the SHS outline, rebuilt in parallel).
        rows.push((
            "frame: notch the 4 SHS 40x40x3 uprights of a box frame by its top members",
            3000.0,
            median_ms(3, || {
                use cadcraft3d::assembly::frame::{Treatment, add_treatments};
                let mut p = base.clone();
                let (_, occs) = insert(&mut p, &Linked::new(), aid, &edges, &o, lib, None).unwrap();
                let hint = |k: usize| match &edges[k] {
                    Skeleton::Edge(GeomRef::Edge { edge, .. }) => edge.hint,
                    _ => panic!("not an edge"),
                };
                let mut ts = Vec::new();
                for u in (0..edges.len()).filter(|&k| (hint(k)[2] - 100.0).abs() < 1e-6) {
                    let by = (0..edges.len())
                        .find(|&k| {
                            let h = hint(k);
                            (h[2] - 200.0).abs() < 1e-6
                                && (h[1] - hint(u)[1]).abs() < 1e-6
                                && (h[0] - 200.0).abs() < 1e-6
                        })
                        .unwrap();
                    ts.push(Treatment::Notch {
                        notched: occs[u],
                        by: occs[by],
                        offset: 0.0,
                    });
                }
                assert_eq!(ts.len(), 4);
                let s = add_treatments(&mut p, &Linked::new(), aid, ts).unwrap();
                assert!(s.sick.is_empty(), "{:?}", s.sick);
            }),
        ));
        // A frame from the solid: all 12 edges Inside, corners of three (column through, 16 Corner Joints).
        rows.push((
            "frame: box frame from the solid, Inside, 16 corner joints",
            400.0,
            median_ms(3, || {
                let mut p = base.clone();
                let mut o = o.clone();
                o.layout = cadcraft3d::assembly::frame::Layout {
                    side: cadcraft3d::assembly::frame::Side::Inside,
                    level: Default::default(),
                };
                o.corners.kind = cadcraft3d::assembly::frame::CornerType::Miter;
                let (_, occs) = insert(&mut p, &Linked::new(), aid, &edges, &o, lib, None).unwrap();
                assert_eq!(occs.len(), 12);
            }),
        ));
        rows.push((
            "frame: 12 SHS 40x40x3 members on a box skeleton + solve",
            400.0,
            median_ms(3, || {
                let mut p = base.clone();
                let (_, occs) = insert(&mut p, &Linked::new(), aid, &edges, &o, lib, None).unwrap();
                assert_eq!(occs.len(), 12);
                assert_eq!(solve(&mut p, &Linked::new(), aid).unwrap().moved, 0);
            }),
        ));
    }

    // Loft between edges: the owner's two trimmed spline surfaces bridged by a ruled surface.
    {
        use cadcraft3d::document::{DocumentData, Project};
        use cadcraft3d::part::surface_op::SurfEdge;
        use cadcraft3d::part::{LoftFeature, LoftSection, Output};
        let pr = Project::load(std::path::Path::new(
            "tests/data/surface_test_owner.3dcadcraft",
        ))
        .unwrap();
        let mut owner = pr
            .documents()
            .iter()
            .find_map(|d| match &d.data {
                DocumentData::Part(p) => Some(p.clone()),
                _ => None,
            })
            .unwrap();
        owner.regenerate().unwrap();
        // The trimmed edges (points measured on them in the owner's file).
        let def = {
            let mut d = LoftFeature::new(vec![
                LoftSection::Edges(vec![SurfEdge {
                    face: "Extrusion2:Side:1v1:0".into(),
                    hint: [67.5970430256771, -2.458149506572493, 70.00566486113327],
                }]),
                LoftSection::Edges(vec![SurfEdge {
                    face: "Extrusion4:Side:2v1:0".into(),
                    hint: [67.57014137001036, 0.21164937845599746, 35.32154111065427],
                }]),
            ]);
            d.output = Output::Surface;
            d
        };
        rows.push((
            "loft between edges: the owner's two trimmed surfaces bridged (add_loft)",
            500.0,
            // The steps before the loft are cache hits; each run has its own copy of the cache,
            // so the loft itself is built every time.
            median_ms(3, || {
                let mut p = owner.clone();
                p.build_cache = owner.build_cache.detached();
                p.add_loft(def.clone()).unwrap();
            }),
        ));
    }

    // Freeform (spec 5.5): a 16 × 16 cage with points pulled (Edit Form rebuilds on every drag
    // step, so this is the drag's frame budget).
    {
        use cadcraft3d::part::freeform::FreeformOp;
        use cadcraft3d::part::{BodyOp, BodyOpFeature, OriginPlane, PlaneRef};
        let mut op = FreeformOp::plane(PlaneRef::Origin(OriginPlane::XY), 200.0, 200.0);
        op.length_faces = 16;
        op.width_faces = 16;
        for k in 3..14 {
            op.set_offset(k, 8, [0.0, 0.0, (k as f64 - 8.0).abs() * 3.0]);
        }
        rows.push((
            "freeform: a 16 x 16 cage with 11 points pulled (add_body_op)",
            150.0,
            median_ms(5, || {
                let mut p = PartDocument::default();
                p.add_body_op(BodyOpFeature::new(BodyOp::Freeform(op.clone())))
                    .unwrap();
            }),
        ));
    }

    // Bounded Trim (spec 5.4a T2) on the owner's Surface_test_4: the upper wave holed by the
    // rectangle tube of four walls, the lower one by the closed rectangle of Sketch4.
    {
        use cadcraft3d::document::{DocumentData, Project};
        use cadcraft3d::part::surface_op::{TrimOp, TrimTool};
        use cadcraft3d::part::{BodyOp, BodyOpFeature};
        let pr = Project::load(std::path::Path::new(
            "tests/data/surface_test4_owner.3dcadcraft",
        ))
        .unwrap();
        let mut owner = pr
            .documents()
            .iter()
            .find_map(|d| match &d.data {
                DocumentData::Part(p) => Some(p.clone()),
                _ => None,
            })
            .unwrap();
        owner.regenerate().unwrap();
        // A point of each surface far from the tube's axis: the outer piece, kept by Invert.
        let far = |name: &str| -> [f64; 3] {
            let s = owner
                .exact_bodies
                .0
                .iter()
                .find(|s| s.name.as_deref() == Some(name))
                .unwrap();
            let q = s
                .triangles()
                .unwrap()
                .into_iter()
                .flatten()
                .max_by(|a, b| a.coords.xy().norm().total_cmp(&b.coords.xy().norm()))
                .unwrap();
            [q.x, q.y, q.z]
        };
        let sketch4 = owner
            .sketches
            .iter()
            .find(|s| s.name.starts_with("Sketch4"))
            .unwrap()
            .id
            .clone();
        let ops = [
            ("Extrusion2", TrimTool::Surface("Extrusion6".into())),
            ("Extrusion4", TrimTool::Sketch(sketch4)),
        ]
        .map(|(s, tool)| TrimOp {
            surface: s.into(),
            tool,
            remove: far(s),
            more: Vec::new(),
            invert: true,
        });
        rows.push((
            "trim: the owner's waves holed by a tube of 4 walls and a sketch rectangle (2 × add_body_op)",
            1500.0,
            median_ms(3, || {
                let mut p = owner.clone();
                p.build_cache = owner.build_cache.detached();
                for o in &ops {
                    p.add_body_op(BodyOpFeature::new(BodyOp::Trim(o.clone())))
                        .unwrap();
                }
                assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
            }),
        ));
    }

    // Loft between two whole surfaces (the owner's Surface_test_3 before its hole) with Output
    // Solid: one bridge per pair of sides, sewn with the two surfaces into a solid.
    {
        use cadcraft3d::document::{DocumentData, Project};
        use cadcraft3d::part::surface_op::SurfEdge;
        use cadcraft3d::part::{LoftFeature, LoftSection, Output};
        let pr = Project::load(std::path::Path::new(
            "tests/data/surface_test3_owner.3dcadcraft",
        ))
        .unwrap();
        let mut two = pr
            .documents()
            .iter()
            .find_map(|d| match &d.data {
                DocumentData::Part(p) => Some(p.clone()),
                _ => None,
            })
            .unwrap();
        two.features.truncate(5);
        two.eop = None;
        two.regenerate().unwrap();
        let opts = cadcraft3d::kernel::TessellationOptions::default();
        let boundary = |name: &str| {
            let mut out = Vec::new();
            for f in cadcraft3d::part::select::faces_of_body(&two.body, name) {
                let face = two.body.face(f).unwrap();
                for lp in std::iter::once(&face.outer).chain(&face.inner) {
                    for ce in &lp.coedges {
                        if two.body.edge_faces(ce.edge).len() == 1 {
                            let pts = two.body.sample_edge(ce.edge, &opts).unwrap();
                            let m = cadcraft3d::part::select::polyline_middle(&pts).unwrap();
                            out.push(SurfEdge {
                                face: face.name.clone().unwrap(),
                                hint: [m.x, m.y, m.z],
                            });
                        }
                    }
                }
            }
            out
        };
        let mut def = LoftFeature::new(vec![
            LoftSection::Edges(boundary("Extrusion2")),
            LoftSection::Edges(boundary("Extrusion4")),
        ]);
        def.output = Output::Solid;
        rows.push((
            "loft between two whole surfaces, Output Solid (add_loft)",
            5000.0,
            median_ms(3, || {
                let mut p = two.clone();
                p.build_cache = two.build_cache.detached();
                p.add_loft(def.clone()).unwrap();
            }),
        ));
        // The same with the Tangent condition at both surfaces: cubic bridges (~1.5 s, most of it
        // their display mesh; it was 4 s when each point's direction was searched from scratch
        // and "faces out" re-meshed the solid).
        let mut tangent = def.clone();
        let t = cadcraft3d::part::LoftCondition {
            kind: cadcraft3d::part::ConditionKind::Tangent,
            ..Default::default()
        };
        tangent.conditions = vec![t.clone(), t];
        rows.push((
            "loft between two whole surfaces, Tangent to both, Output Solid (add_loft)",
            2500.0,
            median_ms(3, || {
                let mut p = two.clone();
                p.build_cache = two.build_cache.detached();
                p.add_loft(tangent.clone()).unwrap();
                assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
            }),
        ));
    }

    // Face Draft of a box's sides and vertical rounds (one tangent chain
    // from the front), fixed plane XY.
    let mut vertical_rounds = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let corner = |x: Real, w: Real| x.abs() < 1e-6 || (x - w).abs() < 1e-6;
    let vertical: Vec<EdgeRef> = vertical_rounds
        .body
        .edges()
        .filter_map(|(e, _)| edge_ref(&vertical_rounds.body, e))
        .filter(|r| corner(r.hint[0], 40.0) && corner(r.hint[1], 30.0))
        .collect();
    vertical_rounds
        .add_blend(BlendFeature::fillet(vertical, 5.0))
        .unwrap();
    rows.push((
        "face draft 3° of a box's sides and vertical rounds (add_draft)",
        200.0,
        median_ms(3, || {
            let mut p = vertical_rounds.clone();
            p.build_cache = Default::default();
            let mut def = cadcraft3d::part::DraftFeature::new(3f64.to_radians());
            def.draft_type = cadcraft3d::part::DraftType::FixedPlane;
            def.plane = Some(cadcraft3d::part::PlaneRef::Origin(
                cadcraft3d::part::OriginPlane::XY,
            ));
            let front = p.body.find_face("Box1:Front").unwrap();
            let body = p.body.clone();
            def.toggle(&body, front, None);
            p.add_draft(def).unwrap();
        }),
    ));

    // Symmetric Face Draft (split by the plane, both halves drafted, joined
    // again) of the same box's sides and rounds about z = 10.
    let mut mid = vertical_rounds.clone();
    let wp = mid
        .add_work(cadcraft3d::part::WorkFeature::new(
            cadcraft3d::part::WorkDef::Plane(cadcraft3d::part::WorkPlaneDef::Offset {
                base: cadcraft3d::part::PlaneRef::Origin(cadcraft3d::part::OriginPlane::XY),
                distance: 10.0,
            }),
        ))
        .unwrap();
    rows.push((
        "face draft 3° symmetric about z = 10, sides and rounds",
        BUDGET_SYMMETRIC_DRAFT,
        median_ms(3, || {
            let mut p = mid.clone();
            p.build_cache = Default::default();
            let mut def = cadcraft3d::part::DraftFeature::new(3f64.to_radians());
            def.draft_type = cadcraft3d::part::DraftType::FixedPlane;
            def.plane = Some(cadcraft3d::part::PlaneRef::Work(wp.clone()));
            def.extent = cadcraft3d::part::DraftExtent::Symmetric;
            let front = p.body.find_face("Box1:Front").unwrap();
            let body = p.body.clone();
            def.toggle(&body, front, None);
            p.add_draft(def).unwrap();
        }),
    ));

    // Combine: a box and a cylinder sunk 10 into it as a second body, cut;
    // Split Solid of a filleted box by a plane at an angle.
    let two_bodies = {
        let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).unwrap();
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
            .project(&Point3::new(30.0, 20.0, 20.0));
        part.sketches[j].sketch.add_circle(c, 8.0).unwrap();
        let rg = part.sketches[j].sketch.regions();
        let mut ex =
            ExtrudeFeature::new(vec![ProfileRef::of(&rg[0], rg[0].interior_point())], 10.0);
        ex.direction = ExtentDirection::Flipped;
        let tool = part.add_extrude(j, ex).unwrap();
        (part, tool)
    };
    rows.push((
        "combine: cut a cylinder body out of a box body (add_combine)",
        BUDGET_COMBINE,
        median_ms(3, || {
            let mut p = two_bodies.0.clone();
            p.build_cache = Default::default();
            let mut c = cadcraft3d::part::CombineFeature::new();
            c.base = "Box1".into();
            c.tools = vec![two_bodies.1.clone()];
            c.operation = Operation::Cut;
            p.add_combine(c).unwrap();
        }),
    ));
    let mut tilted = vertical_rounds.clone();
    let tw = tilted
        .add_work(cadcraft3d::part::WorkFeature::new(
            cadcraft3d::part::WorkDef::Plane(cadcraft3d::part::WorkPlaneDef::Angle {
                base: cadcraft3d::part::PlaneRef::Origin(cadcraft3d::part::OriginPlane::YZ),
                axis: cadcraft3d::part::LineRef::Origin(1),
                angle: 0.3,
            }),
        ))
        .unwrap();
    rows.push((
        "split solid of a box with rounds by a plane at an angle (add_split)",
        BUDGET_SPLIT_INCLINED,
        median_ms(3, || {
            let mut p = tilted.clone();
            p.build_cache = Default::default();
            let mut s =
                cadcraft3d::part::SplitFeature::new(cadcraft3d::part::SplitMethod::SplitSolid);
            s.tool = Some(cadcraft3d::part::SplitToolRef::Plane(
                cadcraft3d::part::PlaneRef::Work(tw.clone()),
            ));
            p.add_split(s).unwrap();
        }),
    ));
    rows.push((
        "split face: all faces of a box with rounds by a plane (add_split)",
        BUDGET_SPLIT,
        median_ms(3, || {
            let mut p = mid.clone();
            p.build_cache = Default::default();
            let mut s =
                cadcraft3d::part::SplitFeature::new(cadcraft3d::part::SplitMethod::SplitFace);
            s.tool = Some(cadcraft3d::part::SplitToolRef::Plane(
                cadcraft3d::part::PlaneRef::Work(wp.clone()),
            ));
            s.all_faces = true;
            p.add_split(s).unwrap();
        }),
    ));

    // Split Solid of a box by an extruded arc surface, and by an open
    // spline (prism of its front side).
    let (by_surface, by_spline) = {
        use cadcraft3d::sketch::Point2;
        let opts = SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..Default::default()
        };
        let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).unwrap();
        let j = part
            .create_sketch(
                SketchPlacement::on_origin_plane(cadcraft3d::part::OriginPlane::XY),
                &opts,
            )
            .unwrap();
        let sk = &mut part.sketches[j].sketch;
        let c = sk.add_point(Point2::new(30.0, -60.0));
        let a = sk.add_point(Point2::new(
            30.0 + 90.0 * 1.0f64.cos(),
            -60.0 + 90.0 * 1.0f64.sin(),
        ));
        let b = sk.add_point(Point2::new(
            30.0 + 90.0 * 2.1f64.cos(),
            -60.0 + 90.0 * 2.1f64.sin(),
        ));
        let arc = sk.add_arc(c, a, b).unwrap();
        let mut ex = ExtrudeFeature::new(Vec::new(), 60.0);
        ex.direction = ExtentDirection::Symmetric;
        ex.output = cadcraft3d::part::Output::Surface;
        ex.operation = Operation::NewSolid;
        ex.open = Some(cadcraft3d::part::OpenProfile {
            curves: vec![arc],
            flip: false,
            match_shape: false,
        });
        let srf = part.add_extrude(j, ex).unwrap();
        let mut s = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).unwrap();
        let k = s
            .create_sketch(
                SketchPlacement::on_origin_plane(cadcraft3d::part::OriginPlane::XY),
                &opts,
            )
            .unwrap();
        let sk = &mut s.sketches[k].sketch;
        let ids = [(-10.0, 5.0), (20.0, 5.0), (40.0, 35.0), (70.0, 35.0)]
            .iter()
            .map(|q| sk.add_point(Point2::new(q.0, q.1)))
            .collect();
        sk.add_spline(ids).unwrap();
        let sid = s.sketches[k].id.clone();
        ((part, srf), (s, sid))
    };
    rows.push((
        "split solid of a box by an extruded arc surface (add_split)",
        BUDGET_SPLIT,
        median_ms(3, || {
            let mut p = by_surface.0.clone();
            p.build_cache = Default::default();
            let mut s =
                cadcraft3d::part::SplitFeature::new(cadcraft3d::part::SplitMethod::SplitSolid);
            s.tool = Some(cadcraft3d::part::SplitToolRef::Surface(
                by_surface.1.clone(),
            ));
            p.add_split(s).unwrap();
        }),
    ));
    rows.push((
        "split solid of a box by an open spline (add_split)",
        BUDGET_SPLIT,
        median_ms(3, || {
            let mut p = by_spline.0.clone();
            p.build_cache = Default::default();
            let mut s =
                cadcraft3d::part::SplitFeature::new(cadcraft3d::part::SplitMethod::SplitSolid);
            s.tool = Some(cadcraft3d::part::SplitToolRef::Sketch(by_spline.1.clone()));
            p.add_split(s).unwrap();
        }),
    ));

    // Shell with Rounded Corners (outside: the offset's convex edges
    // rounded) of a box open at the top.
    rows.push((
        "shell 2 outside, rounded corners, box open at the top",
        BUDGET_ROUNDED_SHELL,
        median_ms(3, || {
            let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
            let top = p.body.find_face("Box1:Top").unwrap();
            let mut def = cadcraft3d::part::ShellFeature::new(2.0);
            def.direction = cadcraft3d::part::ShellDirection::Outside;
            def.corners = cadcraft3d::part::ShellCorners::Rounded;
            def.remove
                .push(cadcraft3d::part::shell::face_ref(&p.body, top, None).unwrap());
            p.add_shell(def).unwrap();
        }),
    ));

    // Patterns: the whole part is rebuilt (empty cache), so the time is
    // the box, the source feature and the pattern.
    let holed = box_with_circle([60.0, 60.0, 6.0], 5.0, 5.0, 2.0, true, 1.0);
    rows.push((
        "rectangular pattern 6×6 of a hole on a plate (add_pattern)",
        2500.0,
        median_ms(3, || {
            let mut p = holed.clone();
            p.build_cache = Default::default();
            p.add_pattern(pattern_grid(6, 6, 10.0)).unwrap();
        }),
    ));
    // Preview picture written on every save (docs/spec/0.6-files.md §3.0a):
    // tessellation + software render + PNG of a part with 36 holes.
    let mut holes36 = holed.clone();
    holes36.add_pattern(pattern_grid(6, 6, 10.0)).unwrap();
    rows.push((
        "preview picture of a plate with 36 holes (save thumbnail)",
        150.0,
        median_ms(3, || {
            let png = cadcraft3d::part::thumbnail::part_png(
                &holes36,
                cadcraft3d::part::thumbnail::iso_view(),
            );
            assert!(png.is_some_and(|b| b.len() > 1000));
        }),
    ));
    // Delete Face with Heal of every hole wall of the 36-hole plate: the
    // plate comes back whole.
    {
        use cadcraft3d::part::body_op::DeleteFaceOp;
        use cadcraft3d::part::{BodyOp, BodyOpFeature};
        let plate_id = holes36.features[0].id().to_owned();
        let walls: Vec<_> = holes36
            .body
            .faces()
            .filter(|(_, f)| {
                f.name
                    .as_deref()
                    .is_some_and(|n| !n.starts_with(&format!("{plate_id}:")))
            })
            .filter_map(|(id, _)| cadcraft3d::part::shell::face_ref(&holes36.body, id, None))
            .collect();
        assert!(walls.len() >= 36, "{} hole walls", walls.len());
        // Only the Delete Face step is timed: each run gets its own cache,
        // warmed with the plate and its holes first.
        let mut times: Vec<f64> = (0..3)
            .map(|_| {
                let mut p = holes36.clone();
                p.build_cache = Default::default();
                p.regenerate().unwrap();
                let mut d = DeleteFaceOp::new();
                d.faces = walls.clone();
                d.heal = true;
                let t = std::time::Instant::now();
                p.add_body_op(BodyOpFeature::new(BodyOp::DeleteFace(d)))
                    .unwrap();
                let ms = t.elapsed().as_secs_f64() * 1e3;
                assert_eq!(p.body.faces().count(), 6);
                ms
            })
            .collect();
        times.sort_by(f64::total_cmp);
        rows.push((
            "delete face with heal of 36 hole walls (add_body_op)",
            300.0,
            times[1],
        ));
    }
    // Project Cut Edges through the 36-hole plate (a sketch at half its
    // thickness: the outline and 36 circles) and Project Geometry of its
    // whole top face (the same loops, linked).
    {
        use cadcraft3d::part::{
            OriginPlane, PlaneRef, SketchOptions, SketchPlacement, WorkDef, WorkFeature,
            WorkPlaneDef,
        };
        let mut p = holes36.clone();
        let wp = p
            .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                base: PlaneRef::Origin(OriginPlane::XY),
                distance: 3.0,
            })))
            .unwrap();
        let o = SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..Default::default()
        };
        let pl = SketchPlacement {
            plane: PlaneRef::Work(wp),
            ..SketchPlacement::on_origin_plane(OriginPlane::XY)
        };
        let j = p.create_sketch(pl, &o).unwrap();
        rows.push((
            "project cut edges of a plate with 36 holes",
            BUDGET_CUT_EDGES,
            median_ms(3, || {
                let mut q = p.clone();
                let c = q.project_cut_edges(j).unwrap();
                assert!(c.len() >= 40, "{} curves", c.len());
            }),
        ));
        let top = p
            .body
            .faces()
            .find(|(_, f)| {
                f.mesh
                    .as_ref()
                    .is_some_and(|m| m.positions.iter().all(|q| (q.z - 6.0).abs() < 1e-6))
            })
            .and_then(|(_, f)| f.name.clone())
            .unwrap();
        rows.push((
            "project geometry of a face with 36 holes (all its loops)",
            BUDGET_PROJECT_FACE,
            median_ms(3, || {
                let mut q = p.clone();
                let c = q.project_face(j, &top, false).unwrap();
                assert!(c.len() >= 40, "{} curves", c.len());
            }),
        ));
    }
    rows.push((
        "preview picture of the rounded box (curved faces)",
        100.0,
        median_ms(3, || {
            let png =
                cadcraft3d::part::thumbnail::part_png(&rb, cadcraft3d::part::thumbnail::iso_view());
            assert!(png.is_some());
        }),
    ));
    let bossed = box_with_circle([200.0, 200.0, 5.0], 10.0, 10.0, 1.5, false, 3.0);
    rows.push((
        "rectangular pattern 10×10 of a joined boss (SolidCraft #2076)",
        3000.0,
        median_ms(3, || {
            let mut p = bossed.clone();
            p.build_cache = Default::default();
            p.add_pattern(pattern_grid(10, 10, 20.0)).unwrap();
        }),
    ));
    // Large patterns (docs/PERF.md, log: "patterns with thousands of copies"): the whole part
    // is rebuilt (empty cache; the plate and its hole take milliseconds),
    // plus the preview's edge polylines (what the dialog waits for; OK
    // reuses the preview's part).
    for (n, budget) in [(32u32, 3000.0), (71, 15000.0)] {
        let side = 5.0 * n as Real;
        let base = box_with_circle([side, side, 3.0], 2.5, 2.5, 1.0, true, 1.0);
        let runs = if n > 50 { 1 } else { 3 };
        rows.push((
            if n == 32 {
                "rectangular pattern 32×32 = 1024 holes + preview edges"
            } else {
                "rectangular pattern 71×71 = 5041 holes + preview edges"
            },
            budget,
            median_ms(runs, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                let id = p.add_pattern(pattern_grid(n, n, 5.0)).unwrap();
                let o = cadcraft3d::kernel::TessellationOptions::default();
                let lines = p
                    .body
                    .feature_edges(&id)
                    .into_iter()
                    .filter_map(|e| p.body.sample_edge(e, &o).ok())
                    .count();
                // Every hole's edges: its two circles, one edge each.
                assert!(
                    p.exact && lines >= 2 * (n * n) as usize - 2,
                    "{lines} lines"
                );
            }),
        ));
    }
    let mut patterned = holed.clone();
    patterned.add_pattern(pattern_grid(6, 6, 10.0)).unwrap();
    // Measure (0.10): the heaviest pair — the 36-hole body against a point
    // above it and against its own top face (triangles × triangles).
    {
        use cadcraft3d::part::measure::{Target, measure};
        let body = patterned.body.clone();
        rows.push((
            "measure: 36-hole plate body vs. its top face (closest pair)",
            300.0,
            median_ms(3, || {
                let m = measure(
                    &body,
                    &[Target::Body("Box1".into()), Target::Face("Box1:Top".into())],
                )
                .unwrap();
                assert!(m.distance.is_some());
            }),
        ));
    }
    rows.push((
        "mirror the 36-hole plate as a solid, Join across its right face",
        1500.0,
        {
            use cadcraft3d::part::{PatternFeature, PatternKind, PlaneRef};
            // The steps before the mirror come from a fresh cache filled
            // outside the timing: only the mirror is measured.
            let mut t: Vec<f64> = (0..3)
                .map(|_| {
                    let mut p = patterned.clone();
                    p.build_cache = Default::default();
                    p.regenerate().unwrap();
                    let mut m = PatternFeature::mirror();
                    m.solid_mode = true;
                    m.kind = PatternKind::Mirror {
                        plane: Some(PlaneRef::Face("Box1:Right".into())),
                    };
                    let t0 = Instant::now();
                    p.add_pattern(m).unwrap();
                    t0.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            t.sort_by(f64::total_cmp);
            t[1]
        },
    ));
    // The Preset row's model work in one frame (list with built-ins and the
    // asterisk check), 100 frames.
    {
        use cadcraft3d::presets::{CommandPresets, PresetData};
        let mut presets = CommandPresets::new("Fillet");
        for k in 0..20 {
            presets
                .create(
                    &format!("R{k}"),
                    BlendFeature::fillet(Vec::new(), k as Real).capture(),
                )
                .unwrap();
        }
        let def = BlendFeature::fillet(Vec::new(), 3.0);
        rows.push((
            "preset row: 100 frames of list + modified check (20 presets)",
            30.0,
            median_ms(3, || {
                for _ in 0..100 {
                    let data = presets.clone();
                    let list = data.list();
                    let p = data.find("R7").unwrap();
                    assert!(list.len() > 20);
                    assert!(def.differs_from(&p.settings));
                }
            }),
        ));
    }
    // Hole: 36 counterbored M5 holes in one feature (two Booleans: the seats,
    // then the bores; a stepped tool per hole took 43 s), and one
    // modeled M8 thread 10 deep (faceted zone only).
    let plate = PartDocument::with_box("Box1", [100.0, 100.0, 10.0]).unwrap();
    rows.push((
        "hole: 36 counterbored Ø5.5 holes in one feature (add_hole)",
        2500.0,
        median_ms(3, || {
            use cadcraft3d::part::{HoleCenter, HoleFeature, HoleSpec, SeatType, Termination};
            let mut p = plate.clone();
            p.build_cache = Default::default();
            let pts: Vec<Point3> = (0..36)
                .map(|i| {
                    Point3::new(
                        10.0 + 16.0 * (i % 6) as Real,
                        10.0 + 16.0 * (i / 6) as Real,
                        10.0,
                    )
                })
                .collect();
            let (k, ids) = p.create_hole_sketch("Box1:Top", &pts).unwrap();
            let mut s = HoleSpec::simple(5.5, 10.0);
            s.termination = Termination::ThroughAll;
            s.seat = SeatType::Counterbore;
            s.seat_diameter = 10.0;
            s.seat_depth = 5.4;
            let mut def = HoleFeature::new(s);
            def.sketch = p.sketches[k].id.clone();
            def.centers = ids.into_iter().map(HoleCenter::Point).collect();
            p.add_hole(def).unwrap();
        }),
    ));
    // Countersinks at both ends: a ray per hole finds where it leaves the
    // plate. 90° on faces square to the hole: each bore rim's faces edited
    // after the bores (`sk::chamfer_loops`; cone tools through the general
    // Boolean: 6 holes 2.3 s, 36 holes ~40 s; the kernel's chamfer 0.95 s).
    rows.push((
        "hole: 6 holes chamfered at both ends (countersink + far side)",
        200.0,
        median_ms(3, || {
            use cadcraft3d::part::{HoleCenter, HoleFeature, HoleSpec, SeatType, Termination};
            let mut p = plate.clone();
            p.build_cache = Default::default();
            let pts: Vec<Point3> = (0..6)
                .map(|i| Point3::new(10.0 + 16.0 * i as Real, 10.0, 10.0))
                .collect();
            let (k, ids) = p.create_hole_sketch("Box1:Top", &pts).unwrap();
            let mut s = HoleSpec::simple(5.5, 10.0);
            s.termination = Termination::ThroughAll;
            s.seat = SeatType::Countersink;
            s.csink_diameter = 7.0;
            s.far_csink = true;
            let mut def = HoleFeature::new(s);
            def.sketch = p.sketches[k].id.clone();
            def.centers = ids.into_iter().map(HoleCenter::Point).collect();
            p.add_hole(def).unwrap();
            assert!(p.feature_health.is_empty());
        }),
    ));
    rows.push((
        "hole: 36 countersunk 90° Ø5.5 holes in one feature (rim chamfers)",
        1500.0,
        median_ms(3, || {
            use cadcraft3d::part::{HoleCenter, HoleFeature, HoleSpec, SeatType, Termination};
            let mut p = plate.clone();
            p.build_cache = Default::default();
            let pts: Vec<Point3> = (0..36)
                .map(|i| {
                    Point3::new(
                        10.0 + 16.0 * (i % 6) as Real,
                        10.0 + 16.0 * (i / 6) as Real,
                        10.0,
                    )
                })
                .collect();
            let (k, ids) = p.create_hole_sketch("Box1:Top", &pts).unwrap();
            let mut s = HoleSpec::simple(5.5, 10.0);
            s.termination = Termination::ThroughAll;
            s.seat = SeatType::Countersink;
            s.csink_diameter = 11.0;
            let mut def = HoleFeature::new(s);
            def.sketch = p.sketches[k].id.clone();
            def.centers = ids.into_iter().map(HoleCenter::Point).collect();
            p.add_hole(def).unwrap();
            assert!(p.feature_health.is_empty());
        }),
    ));
    // Cross-part references (spec 3.10 §3.3, T3): Update after the base
    // moved — 20 parts, each with a cylinder sketched on the base's top
    // face, get their new copies and regenerate.
    {
        use cadcraft3d::assembly::context::{current, update};
        use cadcraft3d::assembly::tree::Linked;
        use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentData, Project};
        use cadcraft3d::kernel::Transform3;
        use cadcraft3d::part::context::{ContextRef, ContextSource};
        use cadcraft3d::part::{PlaneRef, ProfileRef};
        let mut project = Project::new("Context");
        let base = PartDocument::with_box("Box1", [200.0, 200.0, 10.0]).unwrap();
        let b = project.add_document("Base", DocumentData::Part(base));
        let mut asm = AssemblyDocument::default();
        asm.place(DocRef::local(b), "Base", Transform3::identity(), true);
        let mut parts = Vec::new();
        for k in 0..20 {
            let d =
                project.add_document(format!("P{k}"), DocumentData::Part(PartDocument::default()));
            let t = Transform3::translation((k % 5) as f64 * 40.0, (k / 5) as f64 * 40.0, 10.0);
            asm.place(DocRef::local(d), "P", t, false);
            parts.push(d);
        }
        let aid = project.add_document("Top", DocumentData::Assembly(asm.clone()));
        for (k, &d) in parts.iter().enumerate() {
            let source = ContextSource {
                vertex: None,
                assembly: aid,
                target: vec![k as u32 + 2],
                path: vec![1],
                face: "Box1:Top".into(),
                edge: None,
                hint: [100.0, 100.0, 10.0],
                label: "Base:1 face".into(),
            };
            let geom = current(&project, &Linked::new(), &asm, &source).unwrap();
            if let Some(DocumentData::Part(p)) = project.document_mut(d).map(|x| &mut x.data) {
                let id = p.add_context(ContextRef {
                    id: String::new(),
                    source,
                    geom,
                });
                let placement = SketchPlacement {
                    plane: PlaneRef::Context(id),
                    ..Default::default()
                };
                let i = p.create_sketch(placement, &Default::default()).unwrap();
                p.sketches[i]
                    .sketch
                    .add_circle(cadcraft3d::sketch::Point2::new(10.0, 10.0), 5.0)
                    .unwrap();
                let r = p.sketches[i].sketch.regions();
                p.add_extrude(
                    i,
                    ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 8.0),
                )
                .unwrap();
            }
        }
        let mut z = 0.0;
        rows.push((
            "assembly: Update of 20 parts sketched on a moved base (cross-part references)",
            300.0,
            median_ms(3, || {
                z += 1.0;
                if let Some(DocumentData::Assembly(a)) =
                    project.document_mut(aid).map(|x| &mut x.data)
                {
                    a.find_mut(1).unwrap().transform = Transform3::translation(0.0, 0.0, z);
                }
                let r = update(&mut project, &Linked::new(), aid);
                assert_eq!(r.changed.len(), 20);
            }),
        ));
    }

    // Cross-part edges (spec 3.10 §3.3, revision 47): a gasket whose sketch
    // projects a 200 mm flange's outline and its 16 bolt-hole rims; the
    // flange moves and Update re-reads every edge, projects and rebuilds.
    {
        use cadcraft3d::assembly::context::{current, update};
        use cadcraft3d::assembly::tree::Linked;
        use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentData, Project};
        use cadcraft3d::kernel::{TessellationOptions, Transform3};
        use cadcraft3d::part::context::{ContextRef, ContextSource};
        use cadcraft3d::part::{Extent, OriginPlane, ProfileRef};
        let o = SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..Default::default()
        };
        let mut flange = PartDocument::with_box("Box1", [200.0, 200.0, 10.0]).unwrap();
        let j = flange
            .create_sketch(SketchPlacement::on_face("Box1:Top"), &o)
            .unwrap();
        let plane = flange.sketches[j].sketch.plane.clone();
        for k in 0..16 {
            let (x, y) = (
                20.0 + 160.0 * (k % 4) as Real / 3.0,
                20.0 + 160.0 * (k / 4) as Real / 3.0,
            );
            let c = plane.project(&Point3::new(x, y, 10.0));
            flange.sketches[j].sketch.add_circle(c, 5.0).unwrap();
        }
        let rg = flange.sketches[j].sketch.regions();
        let holes: Vec<ProfileRef> = rg
            .iter()
            .filter(|r| r.area() < 100.0)
            .map(|r| ProfileRef::of(r, r.interior_point()))
            .collect();
        let mut cut = ExtrudeFeature::new(holes, 1.0);
        cut.operation = Operation::Cut;
        cut.extent = Extent::ThroughAll;
        cut.direction = ExtentDirection::Flipped;
        flange.add_extrude(j, cut).unwrap();
        let opts = TessellationOptions::default();
        let ids: Vec<_> = flange.body.edges().map(|(e, _)| e).collect();
        let edges: Vec<_> = ids
            .into_iter()
            .filter(|e| {
                flange
                    .body
                    .sample_edge(*e, &opts)
                    .is_ok_and(|s| s.iter().all(|q| (q.z - 10.0).abs() < 1e-6))
            })
            .filter_map(|e| edge_ref(&flange.body, e))
            .collect();
        let mut project = Project::new("Gasket");
        let f = project.add_document("Flange", DocumentData::Part(flange));
        let g = project.add_document("Gasket", DocumentData::Part(PartDocument::default()));
        let mut asm = AssemblyDocument::default();
        asm.place(DocRef::local(f), "Flange", Transform3::identity(), true);
        asm.place(
            DocRef::local(g),
            "Gasket",
            Transform3::translation(0.0, 0.0, 10.0),
            false,
        );
        let aid = project.add_document("Top", DocumentData::Assembly(asm.clone()));
        let refs: Vec<ContextRef> = edges
            .iter()
            .map(|e| {
                let source = ContextSource {
                    vertex: None,
                    assembly: aid,
                    target: vec![2],
                    path: vec![1],
                    face: e.faces[0].clone(),
                    edge: Some(e.clone()),
                    hint: e.hint,
                    label: "Flange:1 edge".into(),
                };
                let geom = current(&project, &Linked::new(), &asm, &source).unwrap();
                ContextRef {
                    id: String::new(),
                    source,
                    geom,
                }
            })
            .collect();
        let n = refs.len();
        if let Some(DocumentData::Part(p)) = project.document_mut(g).map(|x| &mut x.data) {
            let i = p
                .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
                .unwrap();
            for c in refs {
                p.project_context_edge(i, c, false).unwrap();
            }
            let rg = p.sketches[i].sketch.regions();
            let r = rg
                .iter()
                .max_by(|a, b| a.area().total_cmp(&b.area()))
                .unwrap();
            p.add_extrude(
                i,
                ExtrudeFeature::new(vec![ProfileRef::of(r, r.interior_point())], 2.0),
            )
            .unwrap();
        }
        // The same outline as one click: Project Geometry of the flange's
        // whole top face (every edge of its 17 loops, one reference each).
        let top = ContextSource {
            vertex: None,
            assembly: aid,
            target: vec![2],
            path: vec![1],
            face: "Box1:Top".into(),
            edge: None,
            hint: [100.0, 100.0, 10.0],
            label: "Flange:1 face".into(),
        };
        let gasket = match project.document(g).map(|x| &x.data) {
            Some(DocumentData::Part(p)) => p.clone(),
            _ => PartDocument::default(),
        };
        rows.push((
            "assembly: Project Geometry of a flange's whole face with 16 holes (cross-part)",
            100.0,
            median_ms(3, || {
                let edges = cadcraft3d::assembly::context::face_outline(
                    &project,
                    &Linked::new(),
                    &asm,
                    &top,
                )
                .unwrap();
                let mut p = gasket.clone();
                let i = p
                    .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
                    .unwrap();
                assert_eq!(p.project_context_edges(i, edges, false).unwrap().len(), n);
            }),
        ));
        let mut x = 0.0;
        rows.push((
            "assembly: Update of a gasket projecting a flange's outline and 16 hole rims (cross-part edges)",
            300.0,
            median_ms(3, || {
                x += 1.0;
                if let Some(DocumentData::Assembly(a)) =
                    project.document_mut(aid).map(|y| &mut y.data)
                {
                    a.find_mut(1).unwrap().transform = Transform3::translation(x, 0.0, 0.0);
                }
                let r = update(&mut project, &Linked::new(), aid);
                assert_eq!(r.changed.len(), 1, "{n} edges: {r:?}");
            }),
        ));
    }

    // Adaptivity (spec 3.10 §3.4): a plate whose length is free in its
    // adaptive sketch, mated to two walls 100 mm apart while it is 80 long —
    // the joint solve of its size and place (a regeneration per unknown and
    // step), then the rigid solve with the new part.
    {
        use cadcraft3d::assembly::adapt;
        use cadcraft3d::assembly::relation::{self, Constraint, ConstraintKind, GeomRef};
        use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentId};
        use cadcraft3d::kernel::Transform3;
        use cadcraft3d::part::OriginPlane;
        use cadcraft3d::sketch::{Constraint as SkCon, Point2};
        let mut plate = PartDocument::default();
        let opts = SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..Default::default()
        };
        let i = plate
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts)
            .unwrap();
        let sk = &mut plate.sketches[i].sketch;
        let sh = sk
            .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(80.0, 30.0))
            .unwrap();
        sk.set_fixed(sh.points[0], true).unwrap();
        sk.add_constraint(SkCon::VerticalDistance {
            a: sh.points[1],
            b: sh.points[2],
            value: 30.0,
        })
        .unwrap();
        let rg = sk.regions();
        plate
            .add_extrude(
                i,
                ExtrudeFeature::new(vec![ProfileRef::of(&rg[0], rg[0].interior_point())], 5.0),
            )
            .unwrap();
        let sid = plate.sketches[i].id.clone();
        plate.set_adaptive(&sid, true);
        let wall = PartDocument::with_box("Box1", [10.0, 50.0, 50.0]).unwrap();
        let face_at = |part: &PartDocument, o: u32, x: Real| {
            let (name, hint) = part
                .body
                .faces()
                .find_map(|(_, f)| {
                    let m = f.mesh.as_ref()?;
                    let q = *m.positions.first()?;
                    m.positions
                        .iter()
                        .all(|p| (p.x - x).abs() < 1e-6)
                        .then(|| (f.name.clone().unwrap_or_default(), [q.x, q.y, q.z]))
                })
                .unwrap();
            GeomRef::Face {
                occurrence: o,
                sub: Vec::new(),
                name,
                hint,
            }
        };
        let mut asm = AssemblyDocument::default();
        let ids = [(); 3].map(|_| DocumentId::new_random());
        let a = asm.place(DocRef::local(ids[0]), "WallA", Transform3::identity(), true);
        let b = asm.place(
            DocRef::local(ids[1]),
            "WallB",
            Transform3::translation(110.0, 0.0, 0.0),
            true,
        );
        let p = asm.place(
            DocRef::local(ids[2]),
            "Plate",
            Transform3::translation(20.0, 5.0, 10.0),
            false,
        );
        asm.add_constraint(Constraint::new(
            ConstraintKind::Mate,
            face_at(&plate, p, 0.0),
            face_at(&wall, a, 10.0),
        ));
        asm.add_constraint(Constraint::new(
            ConstraintKind::Mate,
            face_at(&plate, p, 80.0),
            face_at(&wall, b, 0.0),
        ));
        let local = |r: &GeomRef| relation::resolve_in(&wall, r);
        rows.push((
            "assembly: adaptive plate stretched between two walls (joint solve of size and place)",
            50.0,
            median_ms(3, || {
                let r = adapt::adapt(&asm, p, &plate, &local).unwrap().unwrap();
                assert!(r.solved.converged);
            }),
        ));
        // One step of a drag (every mouse move): the plate fitted, wall B
        // freed and pulled 20 mm out, the plate stretching with it.
        let fitted = adapt::adapt(&asm, p, &plate, &local).unwrap().unwrap();
        let mut dragged = asm.clone();
        for (id, t) in &fitted.solved.transforms {
            dragged.find_mut(*id).unwrap().transform = *t;
        }
        dragged.find_mut(b).unwrap().grounded = false;
        let drag = cadcraft3d::assembly::Drag {
            occurrence: b,
            inside: None,
            local: Point3::new(5.0, 25.0, 25.0),
            target: Point3::new(135.0, 25.0, 25.0),
        };
        rows.push((
            "assembly: adaptive plate stretched while its wall is dragged (one drag step)",
            30.0,
            median_ms(3, || {
                let r = adapt::adapt_dragged(&dragged, p, &fitted.part, &local, &drag)
                    .unwrap()
                    .unwrap();
                assert!(r.solved.converged);
            }),
        ));
    }

    // Dragging inside a flexible subassembly (spec 3.1a S5): one drag step
    // (every mouse move) of a delta robot's effector, the robot placed
    // flexible in a top assembly (10 components, 9 joints, flattened).
    {
        use cadcraft3d::assembly::mechanisms::{self, EFFECTOR_CENTRE};
        use cadcraft3d::document::{AssemblyDocument, DocRef};
        use cadcraft3d::kernel::{Transform3, Vector3};
        let mut p = cadcraft3d::document::Project::new("Perf");
        let ids = mechanisms::delta(&mut p).unwrap();
        let mut top = AssemblyDocument::default();
        let d = top.place(
            DocRef::local(ids.doc),
            "Delta",
            Transform3::identity(),
            true,
        );
        top.find_mut(d).unwrap().flexible = true;
        let start = mechanisms::placement(&p, &top, d, &[ids.effector]).unwrap() * EFFECTOR_CENTRE;
        let drag = cadcraft3d::assembly::Drag {
            occurrence: d,
            inside: Some(ids.effector),
            local: EFFECTOR_CENTRE,
            target: start + Vector3::new(2.0, 0.0, -2.0),
        };
        rows.push((
            "assembly: drag step of a delta robot inside a flexible subassembly",
            30.0,
            median_ms(5, || {
                let s = mechanisms::solve_in(&p, &top, Some(&drag));
                assert!(s.converged);
            }),
        ));
    }

    // Assembly work features (spec 3.10 T0): Update of the hidden tools
    // part's cross-part references after a component moved — four work
    // planes on faces of a base, regenerated (every solve outside a drag
    // ends in it).
    {
        use cadcraft3d::assembly::{context, features, tree::Linked};
        use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentData};
        use cadcraft3d::kernel::Transform3;
        use cadcraft3d::part::context::{ContextRef, ContextSource};
        use cadcraft3d::part::{PlaneRef, WorkDef, WorkFeature, WorkPlaneDef};
        let mut p = cadcraft3d::document::Project::new("Perf");
        let base = p.add_document(
            "Base",
            DocumentData::Part(PartDocument::with_box("Box1", [100.0, 60.0, 20.0]).unwrap()),
        );
        let mut a = AssemblyDocument::default();
        let b = a.place(DocRef::local(base), "Base", Transform3::identity(), true);
        let asm = p.add_document("Top", DocumentData::Assembly(a));
        let (occ, tools) = features::ensure_tools(&mut p, asm).unwrap();
        let linked = Linked::new();
        for (face, hint) in [
            ("Box1:Top", [50.0, 30.0, 20.0]),
            ("Box1:Bottom", [50.0, 30.0, 0.0]),
            ("Box1:Front", [50.0, 0.0, 10.0]),
            ("Box1:Back", [50.0, 60.0, 10.0]),
        ] {
            let source = ContextSource {
                vertex: None,
                assembly: asm,
                target: vec![occ],
                path: vec![b],
                face: face.into(),
                edge: None,
                hint,
                label: format!("Base:1 {face}"),
            };
            let Some(DocumentData::Assembly(a)) = p.document(asm).map(|d| &d.data) else {
                panic!()
            };
            let geom = context::current(&p, &linked, a, &source).unwrap();
            let Some(DocumentData::Part(tp)) = p.document_mut(tools).map(|d| &mut d.data) else {
                panic!()
            };
            let id = tp.add_context(ContextRef {
                id: String::new(),
                source,
                geom,
            });
            tp.add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                base: PlaneRef::Context(id),
                distance: 5.0,
            })))
            .unwrap();
        }
        // An axis on one of its edges and a point on one of its vertices too.
        {
            use cadcraft3d::part::context::ContextGeom;
            use cadcraft3d::part::{LineRef, PointRef, WorkAxisDef, WorkPointDef};
            let Some(DocumentData::Part(bp)) = p.document(base).map(|d| &d.data) else {
                panic!()
            };
            let (e, _) = bp.body.edges().next().unwrap();
            let edge = cadcraft3d::part::blend::edge_ref(&bp.body, e).unwrap();
            let vertex = bp
                .body
                .vertices()
                .find_map(|(_, v)| v.name.clone())
                .unwrap();
            let Some(DocumentData::Assembly(a)) = p.document(asm).map(|d| &d.data) else {
                panic!()
            };
            let mut refs: Vec<(ContextSource, ContextGeom)> = Vec::new();
            for (edge, vertex) in [(Some(edge), None), (None, Some(vertex))] {
                let source = ContextSource {
                    vertex: vertex.clone(),
                    assembly: asm,
                    target: vec![occ],
                    path: vec![b],
                    face: edge.as_ref().map_or_else(
                        || vertex.clone().unwrap_or_default(),
                        |x| x.faces[0].clone(),
                    ),
                    hint: edge.as_ref().map_or([0.0; 3], |x| x.hint),
                    edge,
                    label: "Base:1".into(),
                };
                let geom = context::current(&p, &linked, a, &source).unwrap();
                refs.push((source, geom));
            }
            let Some(DocumentData::Part(tp)) = p.document_mut(tools).map(|d| &mut d.data) else {
                panic!()
            };
            for (source, geom) in refs {
                let on_point = source.vertex.is_some();
                let id = tp.add_context(ContextRef {
                    id: String::new(),
                    source,
                    geom,
                });
                let def = if on_point {
                    WorkDef::Point(WorkPointDef::OnPoint {
                        point: PointRef::Context(id),
                    })
                } else {
                    WorkDef::Axis(WorkAxisDef::OnLine {
                        line: LineRef::Context(id),
                    })
                };
                tp.add_work(WorkFeature::new(def)).unwrap();
            }
        }
        let mut z = 0.0;
        rows.push((
            "assembly: Update of four assembly work planes, an axis and a point after a component moved",
            5.0,
            median_ms(5, || {
                z += 1.0;
                if let Some(DocumentData::Assembly(a)) = p.document_mut(asm).map(|d| &mut d.data)
                    && let Some(o) = a.find_mut(b)
                {
                    o.transform = Transform3::translation(0.0, 0.0, z);
                }
                let r = context::update(&mut p, &linked, asm);
                assert!(r.changed.contains(&tools), "{:?}", r.sick);
            }),
        ));
    }

    // Derive (spec 3.10 §3.5): a plate with 36 holes derived into a new
    // part (its bodies → STEP text → read back), and an Update after the
    // source grew (text again, faces matched to keep their names).
    {
        use cadcraft3d::document::{DocRef, DocumentId};
        use cadcraft3d::part::derive::DeriveLink;
        let o = SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..Default::default()
        };
        let holed = |w: Real| {
            let mut p = PartDocument::with_box("Box1", [w, 100.0, 10.0]).unwrap();
            let j = p
                .create_sketch(SketchPlacement::on_face("Box1:Top"), &o)
                .unwrap();
            let plane = p.sketches[j].sketch.plane.clone();
            for k in 0..36 {
                let c = plane.project(&Point3::new(
                    10.0 + 16.0 * (k % 6) as Real,
                    10.0 + 16.0 * (k / 6) as Real,
                    10.0,
                ));
                p.sketches[j].sketch.add_circle(c, 3.0).unwrap();
            }
            let rg = p.sketches[j].sketch.regions();
            let holes: Vec<ProfileRef> = rg
                .iter()
                .filter(|r| r.area() < 100.0)
                .map(|r| ProfileRef::of(r, r.interior_point()))
                .collect();
            let mut cut = ExtrudeFeature::new(holes, 1.0);
            cut.operation = Operation::Cut;
            cut.extent = cadcraft3d::part::Extent::ThroughAll;
            cut.direction = ExtentDirection::Flipped;
            p.add_extrude(j, cut).unwrap();
            p
        };
        let src = holed(100.0);
        let link = DeriveLink::new(DocRef::local(DocumentId::new_random()), "Plate");
        rows.push((
            "derive: a 36-hole plate derived into a new part (bodies → STEP → read back)",
            300.0,
            median_ms(3, || {
                let mut d = PartDocument::default();
                d.add_derive(&src, link.clone()).unwrap();
            }),
        ));
        let mut d = PartDocument::default();
        d.add_derive(&src, link.clone()).unwrap();
        let grown = holed(120.0);
        rows.push((
            "derive: Update of the derived 36-hole plate after its source grew",
            400.0,
            median_ms(3, || {
                let mut x = d.clone();
                x.build_cache = Default::default();
                assert!(x.update_derive(0, &grown).unwrap());
            }),
        ));
        // Make Components (spec 3.10 §3.6): the plate as a master made a
        // placed component, then every derived part of the file updated
        // after the master grew.
        {
            use cadcraft3d::assembly::make::{self, Target};
            use cadcraft3d::document::{DocumentData, Project};
            let mut p = Project::new("Master");
            let m = p.add_document("Master", DocumentData::Part(src.clone()));
            let body: Vec<String> = src
                .exact_bodies
                .0
                .iter()
                .filter_map(|b| b.name.clone())
                .collect();
            rows.push((
                "make components: a 36-hole plate master made a placed component",
                300.0,
                median_ms(3, || {
                    let mut q = p.clone();
                    make::make_components(&mut q, m, &body, &[], Target::New("A".into())).unwrap();
                }),
            ));
            make::make_components(&mut p, m, &body, &[], Target::New("A".into())).unwrap();
            if let Some(DocumentData::Part(x)) = p.document_mut(m).map(|d| &mut d.data) {
                *x = grown.clone();
            }
            rows.push((
                "make components: the component follows the master that grew (update_derived)",
                400.0,
                median_ms(3, || {
                    let mut q = p.clone();
                    let (changed, errors) = make::update_derived(&mut q);
                    assert!(errors.is_empty() && changed.len() == 1);
                }),
            ));
        }
        // Simplify (spec 2.18, 3.11): the 36-hole plate without its holes as a model state, an
        // envelope of it, and a 10-part assembly (plates with holes) as one simplified part
        // with the holes removed and the small parts left out.
        {
            use cadcraft3d::kernel::Transform3;
            use cadcraft3d::part::derive::DeriveSource;
            use cadcraft3d::part::simplify::{Envelope, Removal, SimplifySpec};
            let no_holes = SimplifySpec {
                holes: Removal::range(8.0),
                ..Default::default()
            };
            rows.push((
                "simplify: the 36-hole plate's holes removed as a new model state",
                300.0,
                median_ms(3, || {
                    let mut p = src.clone();
                    p.build_cache = Default::default();
                    p.add_simplified_variant(no_holes.clone(), None).unwrap();
                }),
            ));
            let env = SimplifySpec {
                envelope: Envelope::All,
                ..Default::default()
            };
            rows.push((
                "simplify: an envelope round the 36-hole plate",
                300.0,
                median_ms(3, || {
                    let mut p = src.clone();
                    p.build_cache = Default::default();
                    p.add_simplify(env.clone()).unwrap();
                }),
            ));
            let tiny = PartDocument::with_box("Box1", [2.0, 2.0, 2.0]).unwrap();
            let mut parts: Vec<(&PartDocument, Transform3)> = Vec::new();
            for k in 0..5 {
                parts.push((&src, Transform3::translation(0.0, 0.0, 20.0 * k as Real)));
                parts.push((&tiny, Transform3::translation(120.0, 0.0, 20.0 * k as Real)));
            }
            let paths: Vec<Vec<u32>> = (1..=10).map(|k| vec![k]).collect();
            let spec = SimplifySpec {
                holes: Removal::all(),
                exclude_size: Some(5.0),
                ..Default::default()
            };
            rows.push((
                "simplify: a 10-part assembly into one part (holes removed, small parts left out)",
                1500.0,
                median_ms(3, || {
                    let s = DeriveSource::with_paths(parts.clone(), paths.clone());
                    let mut l = link.clone();
                    l.simplify = Some(spec.clone());
                    let mut d = PartDocument::default();
                    d.add_derive_from(&s, l).unwrap();
                    assert_eq!(d.exact_bodies.0.len(), 5);
                }),
            ));
        }
    }

    // Assembly features (spec 3.10 §3.8): a cabinet side (18 × 300 × 600)
    // cut by a tool of 2 rows × 16 shelf-pin cylinders, as one occurrence's
    // shown body (the GUI caches it per occurrence).
    {
        use cadcraft3d::assembly::features;
        use cadcraft3d::kernel::Transform3;
        use cadcraft3d::part::OriginPlane;
        let o = SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..Default::default()
        };
        let side = PartDocument::with_box("Box1", [18.0, 300.0, 600.0]).unwrap();
        let mut tp = PartDocument::default();
        let i = tp
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::YZ), &o)
            .unwrap();
        let plane = tp.sketches[i].sketch.plane.clone();
        for k in 0..32 {
            let y = if k < 16 { 37.0 } else { 263.0 };
            let z = 100.0 + 25.0 * (k % 16) as Real;
            let c = plane.project(&Point3::new(0.0, y, z));
            tp.sketches[i].sketch.add_circle(c, 2.5).unwrap();
        }
        let rg = tp.sketches[i].sketch.regions();
        let pins: Vec<ProfileRef> = rg
            .iter()
            .map(|r| ProfileRef::of(r, r.interior_point()))
            .collect();
        let mut e = ExtrudeFeature::new(pins, 1000.0);
        e.direction = ExtentDirection::Symmetric;
        tp.add_extrude(i, e).unwrap();
        let tools = features::tools(&tp);
        let at = Transform3::translation(418.0, 0.0, 0.0);
        rows.push((
            "assembly features: a cabinet side cut by 32 shelf-pin tools (one occurrence)",
            300.0,
            median_ms(3, || {
                assert!(features::cut(&side, &at, &tools).unwrap().is_some());
            }),
        ));
    }

    // External / Internal Components (spec 0.9a §6b): rays from the six sides on
    // a worker thread, 100 occurrences of a box in a 10 × 10 grid.
    {
        use cadcraft3d::assembly::PickMesh;
        use cadcraft3d::assembly::select::{RayPart, exposure};
        use cadcraft3d::kernel::{Transform3, Vector3};
        use std::sync::Arc;
        let mut part = PartDocument::with_box("Box1", [10.0, 10.0, 10.0]).unwrap();
        part.regenerate().unwrap();
        let mesh = Arc::new(PickMesh::of(&part));
        let parts: Vec<RayPart> = (0..100u32)
            .map(|k| {
                let at = Vector3::new(f64::from(k % 10) * 12.0, f64::from(k / 10) * 12.0, 0.0);
                RayPart {
                    top: k + 1,
                    place: Transform3::translation(at.x, at.y, at.z),
                    mesh: mesh.clone(),
                    lo: Point3::from(at),
                    hi: Point3::from(at) + Vector3::new(10.0, 10.0, 10.0),
                }
            })
            .collect();
        rows.push((
            "external components: 100 occurrences, rays from six sides (worker thread)",
            500.0,
            median_ms(3, || {
                assert_eq!(exposure(&parts, 24).len(), 100);
            }),
        ));
    }

    // Assembly picking (docs/spec/3.1, A1): the occurrence under the cursor
    // every frame — 100 occurrences of the 36-hole plate, the ray taken into
    // each occurrence's frame against the part's cached triangles.
    {
        use cadcraft3d::assembly::{self, PickMesh};
        use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentData, Project};
        use cadcraft3d::kernel::{Transform3, Vector3};
        use cadcraft3d::part::{HoleCenter, HoleFeature, HoleSpec, Termination};
        let mut p = plate.clone();
        let pts: Vec<Point3> = (0..36)
            .map(|i| {
                Point3::new(
                    10.0 + 16.0 * (i % 6) as Real,
                    10.0 + 16.0 * (i / 6) as Real,
                    10.0,
                )
            })
            .collect();
        let (k, ids) = p.create_hole_sketch("Box1:Top", &pts).unwrap();
        let mut s = HoleSpec::simple(5.5, 10.0);
        s.termination = Termination::ThroughAll;
        let mut def = HoleFeature::new(s);
        def.sketch = p.sketches[k].id.clone();
        def.centers = ids.into_iter().map(HoleCenter::Point).collect();
        p.add_hole(def).unwrap();
        let mut project = Project::new("perf");
        let part = project.add_document("Plate", DocumentData::Part(p));
        let mut asm = AssemblyDocument::default();
        for i in 0..100 {
            let t =
                Transform3::translation(110.0 * (i % 10) as Real, 110.0 * (i / 10) as Real, 0.0);
            asm.place(DocRef::local(part), "Plate", t, i == 0);
        }
        let mesh = std::sync::Arc::new(PickMesh::of(
            assembly::part_of(&project, DocRef::local(part)).unwrap(),
        ));
        rows.push((
            "assembly: pick among 100 occurrences of the 36-hole plate (one frame)",
            16.0,
            median_ms(5, || {
                let f = |_r: DocRef| Some(mesh.clone());
                let h = assembly::pick(
                    &asm,
                    &Point3::new(555.0, 555.0, 50.0),
                    &Vector3::new(0.0, 0.0, -1.0),
                    &f,
                );
                assert!(h.is_some());
            }),
        ));
    }
    // Analyze Interference (docs/spec/3.0 §3.4, AU4): 20 occurrences of the
    // 36-hole plate in a row, each 10 mm into the next — 190 pairs within
    // one set, 19 overlaps cut by the BSP CSG on the display triangles.
    {
        use cadcraft3d::assembly::interference::{self as itf, Body};
        use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentId};
        use cadcraft3d::kernel::Transform3;
        use cadcraft3d::part::{HoleCenter, HoleFeature, HoleSpec, Termination};
        let mut p = plate.clone();
        let pts: Vec<Point3> = (0..36)
            .map(|i| {
                Point3::new(
                    10.0 + 16.0 * (i % 6) as Real,
                    10.0 + 16.0 * (i / 6) as Real,
                    10.0,
                )
            })
            .collect();
        let (k, ids) = p.create_hole_sketch("Box1:Top", &pts).unwrap();
        let mut s = HoleSpec::simple(5.5, 10.0);
        s.termination = Termination::ThroughAll;
        let mut def = HoleFeature::new(s);
        def.sketch = p.sketches[k].id.clone();
        def.centers = ids.into_iter().map(HoleCenter::Point).collect();
        p.add_hole(def).unwrap();
        let local = itf::part_triangles(&p);
        let (lo, hi) = p.body.bounding_box().unwrap();
        let step = hi.x - lo.x - 10.0;
        let mut asm = AssemblyDocument::default();
        let r = DocRef::local(DocumentId::new_random());
        for i in 0..20 {
            asm.place(
                r,
                "Plate",
                Transform3::translation(step * i as Real, 0.0, 0.0),
                i == 0,
            );
        }
        let ids: Vec<u32> = asm.occurrences.iter().map(|o| o.id).collect();
        rows.push((
            "assembly: Analyze Interference, 20 overlapping 36-hole plates (190 pairs)",
            BUDGET_INTERFERENCE,
            median_ms(3, || {
                let bodies: Vec<Body> = asm
                    .occurrences
                    .iter()
                    .filter_map(|o| Body::of(o, &local))
                    .collect();
                let found = itf::analyze(&bodies, &itf::pairs(&ids, &[]));
                assert_eq!(found.len(), 19);
            }),
        ));
    }
    // Pattern Component (docs/spec/3.0 §3.7): a 30 × 30 grid of two
    // components (1798 copies) placed again after its sources moved — what
    // every drag step of a source does.
    {
        use cadcraft3d::assembly::pattern::{self, Layout};
        use cadcraft3d::assembly::relation::{ASSEMBLY, Geom, GeomRef, OriginItem};
        use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentId};
        use cadcraft3d::kernel::{Transform3, Vector3};
        let doc = DocRef {
            variant: None,
            document: DocumentId::new_random(),
            library: None,
        };
        let local = |r: &GeomRef| -> Result<Geom, String> {
            match r {
                GeomRef::Origin { item, .. } => Ok(item.geom()),
                _ => Err("origin only".into()),
            }
        };
        let axis = |item| GeomRef::Origin {
            sub: Vec::new(),
            occurrence: ASSEMBLY,
            item,
        };
        let mut asm = AssemblyDocument::default();
        let a = asm.place(doc, "Bolt", Transform3::identity(), false);
        let b = asm.place(doc, "Nut", Transform3::translation(0.0, 0.0, 5.0), false);
        let layout = Layout::Rectangular {
            column: axis(OriginItem::XAxis),
            column_flip: false,
            column_count: 30,
            column_spacing: 10.0,
            row: Some(axis(OriginItem::YAxis)),
            row_flip: false,
            row_count: 30,
            row_spacing: 10.0,
        };
        asm.add_pattern(vec![a, b], layout, &pattern::Lookup::geometry(&local))
            .unwrap();
        assert_eq!(asm.occurrences.len(), 1800);
        rows.push((
            "assembly: Pattern Component, 30 x 30 grid of 2 components placed again",
            BUDGET_PATTERN_PLACE,
            median_ms(5, || {
                for id in [a, b] {
                    if let Some(o) = asm.find_mut(id) {
                        cadcraft3d::assembly::move_by(o, Vector3::new(0.1, 0.0, 0.0));
                    }
                }
                pattern::place(&mut asm, &pattern::Lookup::geometry(&local)).unwrap();
            }),
        ));
    }
    // Pattern Component at Placements (spec 3.7a): a bolt and a nut at 400
    // picked places (the centres of 400 placed plates), placed again as after
    // a drag step: every place's frame is found from its references.
    {
        use cadcraft3d::assembly::pattern::{self, Anchor, Layout};
        use cadcraft3d::assembly::relation::{Geom, GeomRef, OriginItem};
        use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentId};
        use cadcraft3d::kernel::{Transform3, Vector3};
        let doc = DocRef {
            variant: None,
            document: DocumentId::new_random(),
            library: None,
        };
        let local = |r: &GeomRef| -> Result<Geom, String> {
            match r {
                GeomRef::Origin { item, .. } => Ok(item.geom()),
                _ => Err("origin only".into()),
            }
        };
        let mut asm = AssemblyDocument::default();
        let plates: Vec<u32> = (0..401)
            .map(|k| {
                let (x, y) = (f64::from(k % 20) * 37.0, f64::from(k / 20) * 23.0);
                asm.place(doc, "Plate", Transform3::translation(x, y, 0.0), true)
            })
            .collect();
        let at = |o: u32| Anchor {
            plane: Some(GeomRef::Origin {
                sub: Vec::new(),
                occurrence: o,
                item: OriginItem::XyPlane,
            }),
            point: GeomRef::Origin {
                sub: Vec::new(),
                occurrence: o,
                item: OriginItem::Center,
            },
            orient: None,
        };
        let a = asm.place(doc, "Bolt", Transform3::translation(0.0, 0.0, 5.0), false);
        let b = asm.place(doc, "Nut", Transform3::translation(0.0, 0.0, -3.0), false);
        let layout = Layout::Placements {
            reference: at(plates[0]),
            places: plates[1..].iter().map(|&o| at(o)).collect(),
        };
        asm.add_pattern(vec![a, b], layout, &pattern::Lookup::geometry(&local))
            .unwrap();
        assert_eq!(asm.occurrences.len(), 401 + 2 * 401);
        rows.push((
            "assembly: Pattern Component at 400 placements of 2 components placed again",
            BUDGET_PATTERN_PLACE,
            median_ms(5, || {
                for id in [a, b] {
                    if let Some(o) = asm.find_mut(id) {
                        cadcraft3d::assembly::move_by(o, Vector3::new(0.1, 0.0, 0.0));
                    }
                }
                pattern::place(&mut asm, &pattern::Lookup::geometry(&local)).unwrap();
            }),
        ));
    }
    // Assembly solver (docs/spec/3.1 §3.2, A2): a stack of 30 cubes, each
    // mated on the one below and flush on two sides (90 constraints, 174
    // unknowns), solved from scattered places.
    {
        use cadcraft3d::assembly::{self, Constraint, ConstraintKind, Geom, GeomRef};
        use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentId};
        use cadcraft3d::kernel::{Transform3, Vector3};
        let geom = |r: &GeomRef| -> Result<Geom, String> {
            let GeomRef::Face { name, .. } = r else {
                return Err("face".into());
            };
            let (p, n) = match name.as_str() {
                "Top" => (Point3::new(10.0, 10.0, 20.0), Vector3::z()),
                "Bottom" => (Point3::new(10.0, 10.0, 0.0), -Vector3::z()),
                "Left" => (Point3::new(0.0, 10.0, 10.0), -Vector3::x()),
                _ => (Point3::new(10.0, 0.0, 10.0), -Vector3::y()),
            };
            Ok(Geom::Plane { p, n })
        };
        let face = |o: u32, n: &str| GeomRef::Face {
            sub: Vec::new(),
            occurrence: o,
            name: n.into(),
            hint: [0.0; 3],
        };
        let mut asm = AssemblyDocument::default();
        let r = DocRef::local(DocumentId::new_random());
        for i in 0..30u32 {
            let k = i as Real;
            let t = Transform3::new(
                Vector3::new(7.0 * k, -3.0 * k, 25.0 * k + 4.0),
                Vector3::new(0.05 * k.sin(), 0.04, 0.1 * k.cos()),
            );
            asm.place(r, "Cube", t, i == 0);
        }
        for i in 1..30u32 {
            for (kind, a, b) in [
                (ConstraintKind::Mate, "Top", "Bottom"),
                (ConstraintKind::Flush, "Left", "Left"),
                (ConstraintKind::Flush, "Front", "Front"),
            ] {
                asm.add_constraint(Constraint {
                    id: 0,
                    name: String::new(),
                    kind,
                    a: face(i, a),
                    b: face(i + 1, b),
                    value: 0.0,
                    expr: None,
                    aligned: false,
                    suppressed: false,
                    locked: false,
                    min: None,
                    max: None,
                    resting: false,
                    plane: None,
                });
            }
        }
        // The same stack held by 29 Rotational joints with limits (A3): each
        // cube turns on the one below, 0..90°.
        let mut chain = asm.clone();
        chain.constraints.clear();
        for i in 1..30u32 {
            chain.add_constraint(Constraint {
                id: 0,
                name: String::new(),
                kind: ConstraintKind::Rotational,
                a: face(i, "Top"),
                b: face(i + 1, "Bottom"),
                value: 0.0,
                expr: None,
                aligned: false,
                suppressed: false,
                locked: false,
                min: Some(0.0),
                max: Some(std::f64::consts::FRAC_PI_2),
                resting: false,
                plane: None,
            });
        }
        rows.push((
            "assembly: 29 Rotational joints with limits (a turning stack)",
            50.0,
            median_ms(3, || {
                let s = assembly::solve(&chain, &geom, None);
                assert!(s.converged, "{}", s.residual);
            }),
        ));
        rows.push((
            "assembly: solve a stack of 30 cubes (87 constraints)",
            50.0,
            median_ms(3, || {
                let s = assembly::solve(&asm, &geom, None);
                assert!(s.converged, "{}", s.residual);
                assert!(s.dof.values().all(|&d| d == 0));
            }),
        ));
    }
    // Large assemblies (the owner, 2026-10-24): a stack of N cubes, each
    // mated on the one below and flush on two sides, already solved; the
    // first Mate's offset changes by 5 mm and every cube above must follow.
    for n in [200u32, 500, 1000] {
        use cadcraft3d::assembly::{self, Constraint, ConstraintKind, Geom, GeomRef};
        use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentId};
        use cadcraft3d::kernel::{Transform3, Vector3};
        let geom = |r: &GeomRef| -> Result<Geom, String> {
            let GeomRef::Face { name, .. } = r else {
                return Err("face".into());
            };
            let (p, n) = match name.as_str() {
                "Top" => (Point3::new(10.0, 10.0, 20.0), Vector3::z()),
                "Bottom" => (Point3::new(10.0, 10.0, 0.0), -Vector3::z()),
                "Left" => (Point3::new(0.0, 10.0, 10.0), -Vector3::x()),
                _ => (Point3::new(10.0, 0.0, 10.0), -Vector3::y()),
            };
            Ok(Geom::Plane { p, n })
        };
        let face = |o: u32, n: &str| GeomRef::Face {
            sub: Vec::new(),
            occurrence: o,
            name: n.into(),
            hint: [0.0; 3],
        };
        let mut asm = AssemblyDocument::default();
        let r = DocRef::local(DocumentId::new_random());
        for i in 0..n {
            asm.place(
                r,
                "Cube",
                Transform3::translation(0.0, 0.0, 20.0 * i as Real),
                i == 0,
            );
        }
        for i in 1..n {
            for (kind, a, b) in [
                (ConstraintKind::Mate, "Top", "Bottom"),
                (ConstraintKind::Flush, "Left", "Left"),
                (ConstraintKind::Flush, "Front", "Front"),
            ] {
                asm.add_constraint(Constraint {
                    id: 0,
                    name: String::new(),
                    kind,
                    a: face(i, a),
                    b: face(i + 1, b),
                    value: 0.0,
                    expr: None,
                    aligned: false,
                    suppressed: false,
                    locked: false,
                    min: None,
                    max: None,
                    resting: false,
                    plane: None,
                });
            }
        }
        // The first Mate now 5 mm apart.
        asm.constraints[0].value = 5.0;
        let label: &'static str = match n {
            200 => "assembly: 200 stacked cubes, the first Mate changed (update)",
            500 => "assembly: 500 stacked cubes, the first Mate changed (update)",
            _ => "assembly: 1000 stacked cubes, the first Mate changed (update)",
        };
        let budget = match n {
            200 => 40.0,
            500 => 100.0,
            _ => 200.0,
        };
        rows.push((
            label,
            budget,
            median_ms(3, || {
                let s = assembly::solve(&asm, &geom, None);
                assert!(s.converged, "{}", s.residual);
                let top = s
                    .transforms
                    .iter()
                    .find(|(id, _)| *id == n)
                    .map(|x| x.1)
                    .unwrap();
                let z = (top * Point3::origin()).z;
                assert!(
                    (z - (20.0 * (n - 1) as Real + 5.0)).abs() < 1e-6,
                    "top at {z}"
                );
            }),
        ));
    }
    // Sheet metal (docs/spec/5.6, S1): a 200 × 120 Face, 2 mm, and one
    // Flange on all four of its top edges (corners closed with the rule's
    // gap), then the flat pattern.
    {
        use cadcraft3d::part::sheet_metal::SheetFlangeFeature;
        use cadcraft3d::part::{OriginPlane, ProfileRef};
        use cadcraft3d::sketch::Point2;
        let mut base = PartDocument::default();
        base.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = base
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        base.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(200.0, 120.0))
            .unwrap();
        let r = base.sketches[i].sketch.regions();
        let prof = vec![ProfileRef::of(&r[0], r[0].interior_point())];
        base.add_sheet_face(i, prof, false).unwrap();
        let picks = [
            Point3::new(100.0, 0.0, 2.0),
            Point3::new(200.0, 60.0, 2.0),
            Point3::new(100.0, 120.0, 2.0),
            Point3::new(0.0, 60.0, 2.0),
        ];
        let mut edges = Vec::new();
        let mut body = String::new();
        for p in picks {
            let (b, e) = base.sheet_edge_at(p).unwrap();
            body = b;
            edges.push(e);
        }
        rows.push((
            "sheet metal: Flange on 4 edges of a 200 x 120 Face + flat pattern",
            200.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                p.add_sheet_flange(SheetFlangeFeature::new(&body, edges.clone(), 30.0))
                    .unwrap();
                assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
                assert_eq!(p.flat_patterns()[0].bends.len(), 4);
            }),
        ));
        // The same Flange with three further bends (§3.4, Further Bends): a
        // lip, a return and a hem-like turn on every edge, 16 bends in one
        // feature, the corners of each level closed.
        let mut chain = SheetFlangeFeature::new(&body, edges.clone(), 30.0);
        for (h, a, flip) in [
            (15.0, std::f64::consts::FRAC_PI_2, true),
            (10.0, std::f64::consts::FRAC_PI_2, false),
            (6.0, 1.0, false),
        ] {
            chain.bends.push(cadcraft3d::part::sheet_metal::FlangeBend {
                height: h,
                angle: a,
                flip,
            });
        }
        rows.push((
            "sheet metal: Flange with 3 further bends on 4 edges (16 bends) + flat pattern",
            1000.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                p.add_sheet_flange(chain.clone()).unwrap();
                assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
                assert_eq!(p.flat_patterns()[0].bends.len(), 16);
            }),
        ));
    }
    // Corner Round (docs/spec/5.6 §3.2): the four corners of a 200 × 120
    // Face rounded R10 in one feature, then the flat pattern.
    {
        use cadcraft3d::part::sheet_metal::{CornerEdge, CornerSet, SheetOp, SheetOpFeature};
        use cadcraft3d::part::{OriginPlane, ProfileRef};
        use cadcraft3d::sketch::Point2;
        let mut base = PartDocument::default();
        base.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = base
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        base.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(200.0, 120.0))
            .unwrap();
        let r = base.sketches[i].sketch.regions();
        let prof = vec![ProfileRef::of(&r[0], r[0].interior_point())];
        base.add_sheet_face(i, prof, false).unwrap();
        // The four edges through the thickness (vertical, 2 mm).
        let mut corners = Vec::new();
        for (e, x) in base.body.edges() {
            let a = base.body.vertex(x.start).unwrap().point;
            let b = base.body.vertex(x.end).unwrap().point;
            if (a.x - b.x).abs() > 1e-9 || (a.y - b.y).abs() > 1e-9 {
                continue;
            }
            let mut f: Vec<String> = base
                .body
                .edge_faces(e)
                .into_iter()
                .filter_map(|f| base.body.face(f)?.name.clone())
                .collect();
            f.sort();
            let m = a + (b - a) * 0.5;
            corners.push(CornerEdge {
                faces: [f[0].clone(), f[1].clone()],
                hint: [m.x, m.y, m.z],
            });
        }
        assert_eq!(corners.len(), 4);
        let op = SheetOpFeature::new(SheetOp::CornerRound {
            body: "Face1".into(),
            sets: vec![CornerSet {
                corners,
                radius: 10.0,
            }],
        });
        rows.push((
            "sheet metal: Corner Round of 4 corners of a 200 x 120 Face + flat pattern",
            50.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                p.add_sheet_op(op.clone()).unwrap();
                assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
                assert!(p.flat_extents_of("Face1").is_some());
            }),
        ));
    }
    // Convert to Sheet Metal (docs/spec/5.6): a 200 x 120 x 60 box, Top
    // fixed, its four top edges bent into a tray.
    {
        use cadcraft3d::part::EdgeRef;
        use cadcraft3d::part::sheet_metal::SheetConvertFeature;
        use cadcraft3d::part::shell::FaceRef;
        let base = PartDocument::with_box("Box1", [200.0, 120.0, 60.0]).unwrap();
        let e = |a: &str, b: &str, hint: [f64; 3]| EdgeRef {
            faces: [a.into(), b.into()],
            hint,
        };
        let def = SheetConvertFeature {
            id: String::new(),
            name: String::new(),
            body: "Box1".into(),
            face: FaceRef {
                face: "Box1:Top".into(),
                hint: [100.0, 60.0, 60.0],
            },
            bends: vec![
                e("Box1:Top", "Box1:Front", [100.0, 0.0, 60.0]),
                e("Box1:Top", "Box1:Right", [200.0, 60.0, 60.0]),
                e("Box1:Top", "Box1:Back", [100.0, 120.0, 60.0]),
                e("Box1:Top", "Box1:Left", [0.0, 60.0, 60.0]),
            ],
            recognize: false,
        };
        rows.push((
            "sheet metal: Convert a box to a tray (4 bends) + flat pattern",
            200.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                p.add_sheet_convert(def.clone()).unwrap();
                assert_eq!(p.flat_patterns()[0].bends.len(), 4);
            }),
        ));
        // What the BOM and the Flat Pattern view ask every frame: the
        // extents (no flat solid) and the bend lines.
        let mut tray = base.clone();
        tray.add_sheet_convert(def.clone()).unwrap();
        let body = tray.sheet_models.keys().next().unwrap().clone();
        rows.push((
            "sheet metal: flat extents + bend lines of the tray (one frame)",
            2.0,
            median_ms(5, || {
                let x = tray.flat_extents().unwrap();
                assert!(x.area > 0.0);
                assert_eq!(tray.flat_bend_lines(&body).len(), 4);
            }),
        ));
    }
    // Sheet metal S2 (docs/spec/5.6): a 200 x 120 Face, a Hem on its right
    // edge, 20 round cut-outs (one Cut), a Fold along x = 140, Unfold,
    // Refold and the flat pattern's DXF.
    {
        use cadcraft3d::part::sheet_metal::{FoldLocation, SheetOp, SheetOpFeature};
        use cadcraft3d::part::{OriginPlane, ProfileRef};
        use cadcraft3d::sketch::Point2;
        let mut base = PartDocument::default();
        base.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = base
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        base.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(200.0, 120.0))
            .unwrap();
        let r = base.sketches[i].sketch.regions();
        base.add_sheet_face(i, vec![ProfileRef::of(&r[0], r[0].interior_point())], false)
            .unwrap();
        let j = base
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        for k in 0..5 {
            for l in 0..4 {
                base.sketches[j]
                    .sketch
                    .add_circle(
                        Point2::new(20.0 + 20.0 * k as f64, 20.0 + 25.0 * l as f64),
                        4.0,
                    )
                    .unwrap();
            }
        }
        let line = base.sketches[j]
            .sketch
            .add_line(Point2::new(140.0, -5.0), Point2::new(140.0, 125.0));
        let regions = base.sketches[j].sketch.regions();
        let holes: Vec<_> = regions
            .iter()
            .filter(|r| r.area() < 100.0)
            .map(|r| ProfileRef::of(r, r.interior_point()))
            .collect();
        assert_eq!(holes.len(), 20);
        let sid = base.sketches[j].id.clone();
        let (body, edge) = base.sheet_edge_at(Point3::new(200.0, 60.0, 2.0)).unwrap();
        let ops = vec![
            SheetOp::Hem {
                body: body.clone(),
                edges: vec![edge],
                length: 8.0,
                gap: None,
                flip: false,
                hem_type: Some(cadcraft3d::part::sheet_metal::HemType::Single),
                radius: None,
                angle: None,
            },
            SheetOp::Cut {
                extent: Default::default(),
                depth: 0.0,
                across: false,
                direction: None,
                to: None,
                sketch: sid.clone(),
                profiles: holes,
            },
            SheetOp::Fold {
                body: body.clone(),
                sketch: sid,
                line: cadcraft3d::part::extrude::entity_key(line),
                angle: std::f64::consts::FRAC_PI_2,
                radius: None,
                location: FoldLocation::Centerline,
                flip: false,
                flip_side: false,
            },
            SheetOp::unfold(body.clone()),
            SheetOp::refold(body.clone()),
        ];
        rows.push((
            "sheet metal: Hem, Cut of 20 holes, Fold, Unfold, Refold + DXF",
            1500.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                for op in ops.clone() {
                    p.add_sheet_op(SheetOpFeature::new(op)).unwrap();
                }
                assert!(p.flat_pattern_dxf(&body).unwrap().contains("BEND"));
            }),
        ));
    }
    // Unfold of a box (docs/spec/5.6): a 200 x 120 Face, four 60 mm flanges
    // with a 20 mm flange on each one's far edge, then Unfold. Naming each
    // face of the unfolded sheet once worked the whole flat out again per face
    // (an owner's box: 4 s); it is worked out once now.
    {
        use cadcraft3d::part::sheet_metal::{SheetFlangeFeature, SheetOp, SheetOpFeature};
        use cadcraft3d::part::{OriginPlane, ProfileRef};
        use cadcraft3d::sketch::Point2;
        let mut base = PartDocument::default();
        base.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = base
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        base.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(200.0, 120.0))
            .unwrap();
        let r = base.sketches[i].sketch.regions();
        base.add_sheet_face(i, vec![ProfileRef::of(&r[0], r[0].interior_point())], false)
            .unwrap();
        let mut edges = Vec::new();
        let mut body = String::new();
        for (x, y) in [(200.0, 60.0), (0.0, 60.0), (100.0, 0.0), (100.0, 120.0)] {
            let (b, e) = base.sheet_edge_at(Point3::new(x, y, 2.0)).unwrap();
            body = b;
            edges.push(e);
        }
        base.add_sheet_flange(SheetFlangeFeature::new(&body, edges, 60.0))
            .unwrap();
        let faces = base.body.faces().count();
        rows.push((
            "sheet metal: Unfold of a tray of four flanges (each face named once)",
            300.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                p.add_sheet_op(SheetOpFeature::new(SheetOp::unfold(body.clone())))
                    .unwrap();
                assert!(p.feature_health.is_empty() && p.body.faces().count() != faces);
            }),
        ));
    }
    // Hem types (docs/spec/5.6 §6.1c): a 200 x 120 Face, a Double hem on its
    // right edge and a Teardrop hem on its left one (four bends), then the
    // flat pattern's DXF.
    {
        use cadcraft3d::part::sheet_metal::{HemType, SheetOp, SheetOpFeature};
        use cadcraft3d::part::{OriginPlane, ProfileRef};
        use cadcraft3d::sketch::Point2;
        let mut base = PartDocument::default();
        base.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = base
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        base.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(200.0, 120.0))
            .unwrap();
        let r = base.sketches[i].sketch.regions();
        base.add_sheet_face(i, vec![ProfileRef::of(&r[0], r[0].interior_point())], false)
            .unwrap();
        let (body, right) = base.sheet_edge_at(Point3::new(200.0, 60.0, 2.0)).unwrap();
        let (_, left) = base.sheet_edge_at(Point3::new(0.0, 60.0, 2.0)).unwrap();
        let ops = vec![
            SheetOp::Hem {
                body: body.clone(),
                edges: vec![right],
                length: 12.0,
                gap: Some(1.0),
                flip: false,
                hem_type: Some(HemType::Double),
                radius: None,
                angle: None,
            },
            SheetOp::Hem {
                body: body.clone(),
                edges: vec![left],
                length: 0.0,
                gap: None,
                flip: false,
                hem_type: Some(HemType::Teardrop),
                radius: None,
                angle: Some(250f64.to_radians()),
            },
        ];
        rows.push((
            "sheet metal: Double + Teardrop hems + DXF",
            500.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                for op in ops.clone() {
                    p.add_sheet_op(SheetOpFeature::new(op)).unwrap();
                }
                assert!(p.flat_pattern_dxf(&body).unwrap().contains("BEND"));
            }),
        ));
    }
    // Bend (docs/spec/5.6 §6.1d): a 100 x 50 Face, a parallel Face 20 above
    // it, joined by a Fix Edges double bend, then the flat pattern's DXF.
    {
        use cadcraft3d::part::sheet_metal::{SheetOp, SheetOpFeature};
        use cadcraft3d::part::{
            OriginPlane, PlaneRef, ProfileRef, WorkDef, WorkFeature, WorkPlaneDef,
        };
        use cadcraft3d::sketch::Point2;
        let mut base = PartDocument::default();
        base.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let wp = base
            .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                base: PlaneRef::Origin(OriginPlane::XY),
                distance: 20.0,
            })))
            .unwrap();
        for (placement, a, b) in [
            (
                SketchPlacement::on_origin_plane(OriginPlane::XY),
                (0.0, 0.0),
                (100.0, 50.0),
            ),
            (
                SketchPlacement {
                    plane: PlaneRef::Work(wp),
                    ..Default::default()
                },
                (120.0, 0.0),
                (200.0, 50.0),
            ),
        ] {
            let i = base.create_sketch(placement, &o).unwrap();
            base.sketches[i]
                .sketch
                .add_rectangle_two_point(Point2::new(a.0, a.1), Point2::new(b.0, b.1))
                .unwrap();
            let r = base.sketches[i].sketch.regions();
            base.add_sheet_face(i, vec![ProfileRef::of(&r[0], r[0].interior_point())], false)
                .unwrap();
        }
        let (body, edge1) = base.sheet_edge_at(Point3::new(100.0, 25.0, 2.0)).unwrap();
        let (other, edge2) = base.sheet_edge_at(Point3::new(120.0, 25.0, 20.0)).unwrap();
        let op = SheetOp::Bend {
            body: body.clone(),
            edge1,
            other,
            edge2,
            double: Default::default(),
            flip_fixed: false,
            radius: None,
            aligned: false,
        };
        rows.push((
            "sheet metal: Bend of two faces (Fix Edges) + DXF",
            300.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                p.add_sheet_op(SheetOpFeature::new(op.clone())).unwrap();
                assert!(p.flat_pattern_dxf(&body).unwrap().contains("BEND"));
            }),
        ));
    }
    // Convert of an imported sheet (docs/spec/5.6 §6.1e): a tray of four
    // flanges written to STEP and imported; the conversion finds its bends.
    {
        use cadcraft3d::part::import::ImportOp;
        use cadcraft3d::part::sheet_metal::{SheetConvertFeature, SheetFlangeFeature};
        use cadcraft3d::part::shell::FaceRef;
        use cadcraft3d::part::{BodyOp, BodyOpFeature, OriginPlane, ProfileRef};
        use cadcraft3d::sketch::Point2;
        let mut src = PartDocument::default();
        src.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = src
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        src.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(200.0, 120.0))
            .unwrap();
        let r = src.sketches[i].sketch.regions();
        src.add_sheet_face(i, vec![ProfileRef::of(&r[0], r[0].interior_point())], false)
            .unwrap();
        let mut edges = Vec::new();
        let mut body = String::new();
        for (x, y) in [(200.0, 60.0), (0.0, 60.0), (100.0, 0.0), (100.0, 120.0)] {
            let (b, e) = src.sheet_edge_at(Point3::new(x, y, 2.0)).unwrap();
            body = b;
            edges.push(e);
        }
        src.add_sheet_flange(SheetFlangeFeature::new(&body, edges, 30.0))
            .unwrap();
        let text = cadcraft3d::kernel::exact::step_text(&src.exact_bodies.0, "Tray").unwrap();
        let mut base = PartDocument::default();
        base.make_sheet_metal(None);
        base.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
            "tray.step",
            text.as_str(),
        ))))
        .unwrap();
        let name = base
            .body
            .faces()
            .find_map(|(_, f)| {
                let Some(cadcraft3d::kernel::Surface::Plane(pl)) = base.body.surface(f.surface)
                else {
                    return None;
                };
                (pl.normal.z.abs() > 1.0 - 1e-9 && pl.origin.z.abs() < 1e-6)
                    .then(|| f.name.clone())
                    .flatten()
            })
            .unwrap();
        let def = SheetConvertFeature {
            id: String::new(),
            name: String::new(),
            body: base.exact_bodies.0[0].name.clone().unwrap(),
            face: FaceRef {
                face: name,
                hint: [100.0, 60.0, 0.0],
            },
            bends: Vec::new(),
            recognize: true,
        };
        rows.push((
            "sheet metal: Convert of an imported tray (4 round bends found) + flat",
            500.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                p.add_sheet_convert(def.clone()).unwrap();
                assert_eq!(p.flat_patterns()[0].bends.len(), 4);
            }),
        ));
    }
    // Rip (docs/spec/5.6 §6.1g): a closed rounded tube converted to sheet
    // metal, ripped across a face; the sheet is found again with the gap.
    {
        use cadcraft3d::part::sheet_metal::{
            RipSide, RipType, SheetConvertFeature, SheetOp, SheetOpFeature,
        };
        use cadcraft3d::part::shell::FaceRef;
        use cadcraft3d::part::{ExtrudeFeature, OriginPlane, ProfileRef};
        use cadcraft3d::sketch::Point2;
        let mut base = PartDocument::default();
        base.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = base
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        let sk = &mut base.sketches[i].sketch;
        for (x0, y0, x1, y1, r) in [(0.0, 0.0, 100.0, 60.0, 5.0), (2.0, 2.0, 98.0, 58.0, 3.0)] {
            let mut pt = |x: Real, y: Real| sk.add_point(Point2::new(x, y));
            let q = [
                pt(x0 + r, y0),
                pt(x1 - r, y0),
                pt(x1, y0 + r),
                pt(x1, y1 - r),
                pt(x1 - r, y1),
                pt(x0 + r, y1),
                pt(x0, y1 - r),
                pt(x0, y0 + r),
            ];
            let c = [
                pt(x1 - r, y0 + r),
                pt(x1 - r, y1 - r),
                pt(x0 + r, y1 - r),
                pt(x0 + r, y0 + r),
            ];
            for k in 0..4 {
                sk.add_line_between(q[2 * k], q[2 * k + 1]).unwrap();
                sk.add_arc(c[k], q[2 * k + 1], q[(2 * k + 2) % 8]).unwrap();
            }
        }
        let regions = sk.regions();
        let ring = regions
            .iter()
            .min_by(|a, b| a.area().total_cmp(&b.area()))
            .unwrap();
        base.add_extrude(
            i,
            ExtrudeFeature::new(vec![ProfileRef::of(ring, ring.interior_point())], 80.0),
        )
        .unwrap();
        let body = base.exact_bodies.0[0].name.clone().unwrap();
        let face_at = |p: &PartDocument, y: Real| {
            p.body
                .faces()
                .find_map(|(_, f)| match p.body.surface(f.surface) {
                    Some(cadcraft3d::kernel::Surface::Plane(pl))
                        if pl.normal.y.abs() > 1.0 - 1e-9 && (pl.origin.y - y).abs() < 1e-9 =>
                    {
                        f.name.clone()
                    }
                    _ => None,
                })
                .unwrap()
        };
        let back = face_at(&base, 60.0);
        base.add_sheet_convert(SheetConvertFeature {
            id: String::new(),
            name: String::new(),
            body: body.clone(),
            face: FaceRef {
                face: back,
                hint: [50.0, 60.0, 40.0],
            },
            bends: Vec::new(),
            recognize: true,
        })
        .unwrap();
        let op = SheetOpFeature::new(SheetOp::Rip {
            body,
            face: FaceRef {
                face: face_at(&base, 0.0),
                hint: [50.0, 0.0, 40.0],
            },
            rip_type: RipType::SinglePoint,
            points: vec![[50.0, 0.0, 80.0]],
            gap: None,
            side: RipSide::Default,
        });
        rows.push((
            "sheet metal: Rip of a closed tube (4 bends found again) + flat",
            300.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                p.add_sheet_op(op.clone()).unwrap();
                assert_eq!(p.flat_patterns()[0].bends.len(), 4);
            }),
        ));
    }
    // Cut To Next (docs/spec/5.6 §6.1h): a U channel cut from a work plane
    // between its walls through the farther wall, 20 rectangles.
    {
        use cadcraft3d::part::sheet_metal::{
            CutDirection, CutExtent, SheetFlangeFeature, SheetOp, SheetOpFeature,
        };
        use cadcraft3d::part::{
            OriginPlane, PlaneRef, ProfileRef, WorkDef, WorkFeature, WorkPlaneDef,
        };
        use cadcraft3d::sketch::Point2;
        let mut base = PartDocument::default();
        base.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = base
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        base.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(200.0, 60.0))
            .unwrap();
        let r = base.sketches[i].sketch.regions();
        base.add_sheet_face(i, vec![ProfileRef::of(&r[0], r[0].interior_point())], false)
            .unwrap();
        let mut edges = Vec::new();
        let mut body = String::new();
        for y in [0.0, 60.0] {
            let (b, e) = base.sheet_edge_at(Point3::new(100.0, y, 2.0)).unwrap();
            body = b;
            edges.push(e);
        }
        base.add_sheet_flange(SheetFlangeFeature::new(&body, edges, 40.0))
            .unwrap();
        let wp = base
            .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                base: PlaneRef::Origin(OriginPlane::XZ),
                distance: -25.0,
            })))
            .unwrap();
        let i = base
            .create_sketch(
                SketchPlacement {
                    plane: PlaneRef::Work(wp),
                    ..Default::default()
                },
                &o,
            )
            .unwrap();
        for k in 0..20 {
            let x = 5.0 + 9.5 * k as Real;
            base.sketches[i]
                .sketch
                .add_rectangle_two_point(Point2::new(x, 15.0), Point2::new(x + 6.0, 25.0))
                .unwrap();
        }
        let sid = base.sketches[i].id.clone();
        let profiles: Vec<ProfileRef> = base.sketches[i]
            .sketch
            .regions()
            .iter()
            .map(|r| ProfileRef::of(r, r.interior_point()))
            .collect();
        assert_eq!(profiles.len(), 20);
        let op = SheetOpFeature::new(SheetOp::Cut {
            sketch: sid,
            profiles,
            extent: CutExtent::ToNext,
            depth: 0.0,
            across: false,
            direction: Some(CutDirection::Flipped),
            to: None,
        });
        rows.push((
            "sheet metal: Cut To Next of 20 rectangles from a plane inside a channel",
            300.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                p.add_sheet_op(op.clone()).unwrap();
            }),
        ));
    }
    // Flange Between / Height To (docs/spec/5.6 §6.1i): a 100 × 60 Face, a
    // flange between two work planes up to a third.
    {
        use cadcraft3d::part::sheet_metal::{FlangeRef, FlangeWidth, SheetFlangeFeature};
        use cadcraft3d::part::{
            OriginPlane, PlaneRef, ProfileRef, WorkDef, WorkFeature, WorkPlaneDef,
        };
        use cadcraft3d::sketch::Point2;
        let mut base = PartDocument::default();
        base.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = base
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        base.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 60.0))
            .unwrap();
        let r = base.sketches[i].sketch.regions();
        base.add_sheet_face(i, vec![ProfileRef::of(&r[0], r[0].interior_point())], false)
            .unwrap();
        let plane = |base: &mut PartDocument, b: OriginPlane, d: Real| {
            base.add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                base: PlaneRef::Origin(b),
                distance: d,
            })))
            .unwrap()
        };
        let a = plane(&mut base, OriginPlane::YZ, 20.0);
        let b = plane(&mut base, OriginPlane::YZ, 70.0);
        let z = plane(&mut base, OriginPlane::XY, 30.0);
        let (body, e) = base.sheet_edge_at(Point3::new(50.0, 0.0, 2.0)).unwrap();
        let mut fl = SheetFlangeFeature::new(&body, vec![e], 10.0);
        fl.extents = FlangeWidth::Between;
        fl.from = Some(FlangeRef::Plane(PlaneRef::Work(a)));
        fl.to = Some(FlangeRef::Plane(PlaneRef::Work(b)));
        fl.height_to = Some(FlangeRef::Plane(PlaneRef::Work(z)));
        rows.push((
            "sheet metal: Flange Between two work planes, Height To a third",
            200.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                p.add_sheet_flange(fl.clone()).unwrap();
            }),
        ));
    }
    // Contour Roll (docs/spec/5.6 §6.1j): an L profile rolled 120° + its flat.
    {
        use cadcraft3d::part::OriginPlane;
        use cadcraft3d::part::extrude::entity_key;
        use cadcraft3d::part::sheet_metal::{RipSide, RollMethod, SheetOp, SheetOpFeature};
        use cadcraft3d::sketch::Point2;
        let mut base = PartDocument::default();
        base.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = base
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &o)
            .unwrap();
        let sk = &mut base.sketches[i].sketch;
        let q: Vec<_> = [(30.0, 0.0), (50.0, 0.0), (50.0, 40.0)]
            .iter()
            .map(|&(x, y)| sk.add_point(Point2::new(x, y)))
            .collect();
        sk.add_line_between(q[0], q[1]).unwrap();
        sk.add_line_between(q[1], q[2]).unwrap();
        let (a, b) = (
            sk.add_point(Point2::new(0.0, -10.0)),
            sk.add_point(Point2::new(0.0, 60.0)),
        );
        let axis = entity_key(sk.add_line_between(a, b).unwrap());
        let op = SheetOpFeature::new(SheetOp::ContourRoll {
            sketch: base.sketches[i].id.clone(),
            axis,
            angle: 120f64.to_radians(),
            side: RipSide::Default,
            direction: RipSide::Default,
            unroll: RollMethod::CentroidCylinder,
            radius: None,
        });
        rows.push((
            "sheet metal: Contour Roll of an L profile, 120° + flat",
            300.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                p.add_sheet_op(op.clone()).unwrap();
                assert_eq!(p.flat_patterns()[0].bends.len(), 1);
            }),
        ));
    }
    // Lofted Flange (docs/spec/5.6 §6.1k): a 60 × 40 rectangle to a Ø30
    // circle 50 above, Die Form, + its flat.
    {
        use cadcraft3d::part::sheet_metal::{FacetControl, RipSide, SheetOp, SheetOpFeature};
        use cadcraft3d::part::{OriginPlane, PlaneRef, WorkDef, WorkFeature, WorkPlaneDef};
        use cadcraft3d::sketch::Point2;
        let mut base = PartDocument::default();
        base.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = base
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        base.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(-30.0, -20.0), Point2::new(30.0, 20.0))
            .unwrap();
        let s1 = base.sketches[i].id.clone();
        let wp = base
            .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                base: PlaneRef::Origin(OriginPlane::XY),
                distance: 50.0,
            })))
            .unwrap();
        let j = base
            .create_sketch(
                SketchPlacement {
                    plane: PlaneRef::Work(wp),
                    ..Default::default()
                },
                &o,
            )
            .unwrap();
        let sk = &mut base.sketches[j].sketch;
        let c = sk.add_point(Point2::new(0.0, 0.0));
        let (a, b) = (
            sk.add_point(Point2::new(15.0, 0.0)),
            sk.add_point(Point2::new(-15.0, 0.0)),
        );
        sk.add_arc(c, a, b).unwrap();
        let c2 = sk.add_point(Point2::new(0.0, 0.0));
        sk.add_arc(c2, b, a).unwrap();
        let op = SheetOpFeature::new(SheetOp::LoftedFlange {
            sketch1: s1,
            sketch2: base.sketches[j].id.clone(),
            press_brake: false,
            facet: FacetControl::default(),
            side: RipSide::Default,
            radius: None,
        });
        rows.push((
            "sheet metal: Lofted Flange rectangle to circle, Die Form + flat",
            1000.0,
            median_ms(3, || {
                let mut p = base.clone();
                p.build_cache = Default::default();
                p.add_sheet_op(op.clone()).unwrap();
                assert!(p.flat_extents().is_some());
            }),
        ));
    }
    // Bill of Materials (docs/spec/3.6): 2000 occurrences of 50 parts,
    // merged by part number, as the window computes them every frame.
    {
        use cadcraft3d::assembly::bom::{self, BomView, ComponentInfo};
        use cadcraft3d::document::iprops::IProperties;
        use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentId};
        use cadcraft3d::kernel::Transform3;
        let parts: Vec<DocRef> = (0..50)
            .map(|_| DocRef::local(DocumentId::new_random()))
            .collect();
        let mut asm = AssemblyDocument::default();
        for i in 0..2000 {
            asm.place(parts[i % 50], "P", Transform3::identity(), i == 0);
        }
        let info = |r: DocRef| {
            let k = parts.iter().position(|p| *p == r).unwrap_or(0);
            let mut props = IProperties::default();
            props.set("description", &format!("Part {k}"));
            ComponentInfo {
                file_name: format!("part{k}"),
                props,
                material: None,
                missing: false,
                flat: None,
                assembly: None,
            }
        };
        rows.push((
            "bom: 2000 occurrences of 50 parts, Structured, merged (one frame)",
            16.0,
            median_ms(5, || {
                let r = bom::rows(&asm, BomView::Structured, true, &info);
                assert_eq!(r.len(), 50);
            }),
        ));
    }
    // Parameters (docs/spec/0.5): 300 user parameters chained with units
    // and if() (each follows the one before), evaluated as every rebuild
    // does.
    {
        use cadcraft3d::part::expr::Unit;
        let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
        let mut prev = p.add_user_parameter(Unit::Mm);
        p.set_parameter_expr(&prev, "10 mm").unwrap();
        for i in 0..299 {
            let n = p.add_user_parameter(if i % 3 == 0 { Unit::Cm } else { Unit::Mm });
            p.user_params.last_mut().unwrap().expr =
                format!("if({prev} > 5 mm and {prev} < 1 km, {prev} + 1 mm, 2 mm) * 1");
            prev = n;
        }
        p.evaluate_parameters();
        assert!(p.param_errors.is_empty(), "{:?}", p.param_errors);
        rows.push((
            "parameters: evaluate 300 chained equations with units and if()",
            30.0,
            median_ms(5, || p.evaluate_parameters()),
        ));
    }
    rows.push((
        "hole: tapped M8 modeled thread 10 deep (add_hole)",
        12000.0,
        median_ms(1, || {
            use cadcraft3d::part::standards::{self, Standards};
            use cadcraft3d::part::{HoleCenter, HoleFeature, HoleSpec, ThreadSpec};
            let mut p = PartDocument::with_box("Box1", [30.0, 30.0, 20.0]).unwrap();
            p.build_cache = Default::default();
            let (k, ids) = p
                .create_hole_sketch("Box1:Top", &[Point3::new(15.0, 15.0, 20.0)])
                .unwrap();
            let mut t =
                ThreadSpec::from_table(&Standards::builtin(), standards::ISO_METRIC, "M8", true)
                    .unwrap();
            t.modeled = true;
            t.full_depth = false;
            t.depth = 10.0;
            let mut def = HoleFeature::new(HoleSpec::tapped(t, 15.0));
            def.sketch = p.sketches[k].id.clone();
            def.centers = ids.into_iter().map(HoleCenter::Point).collect();
            p.add_hole(def).unwrap();
        }),
    ));
    // Thread texture (2.9): the display mesh of 100 tapped M8 holes (a 10×10
    // grid in one feature), built once per scene rebuild.
    {
        use cadcraft3d::part::standards::{self, Standards};
        use cadcraft3d::part::{HoleCenter, HoleFeature, HoleSpec, ThreadBands, ThreadSpec};
        let mut p = PartDocument::with_box("Box1", [200.0, 200.0, 20.0]).unwrap();
        let pts: Vec<Point3> = (0..100)
            .map(|i| {
                Point3::new(
                    10.0 + 20.0 * (i % 10) as Real,
                    10.0 + 20.0 * (i / 10) as Real,
                    20.0,
                )
            })
            .collect();
        let (k, ids) = p.create_hole_sketch("Box1:Top", &pts).unwrap();
        let t = ThreadSpec::from_table(&Standards::builtin(), standards::ISO_METRIC, "M8", true)
            .unwrap();
        let mut def = HoleFeature::new(HoleSpec::tapped(t, 15.0));
        def.sketch = p.sketches[k].id.clone();
        def.centers = ids.into_iter().map(HoleCenter::Point).collect();
        p.add_hole(def).unwrap();
        assert_eq!(p.cosmetic_threads.len(), 100);
        rows.push((
            "thread texture: mesh of 100 tapped M8 holes (ThreadBands::of)",
            5.0,
            median_ms(5, || {
                let b = ThreadBands::of(&p.cosmetic_threads);
                assert!(b.triangles.len() >= 100 * 32);
            }),
        ));
    }
    // The owner's session (`tests/data/m8_modeled_blind_journal.jsonl`): a
    // tapped M8 10 deep (= the thickness, 118° point) in a 283 × 136 × 10
    // plate. The plain hole took 6 s (a cap on the far face, the point in
    // the air), its modeled thread failed after 150 s (release).
    {
        use cadcraft3d::diagnostics::replay;
        use cadcraft3d::part::Feature;
        let owner = replay::part_at(
            std::path::Path::new("tests/data/m8_modeled_blind_journal.jsonl"),
            8,
        )
        .unwrap();
        let k = owner
            .features
            .iter()
            .position(|f| f.id() == "Hole1")
            .unwrap();
        rows.push((
            "hole: owner's M8 10 deep through a 283 mm plate (regenerate)",
            500.0,
            median_ms(3, || {
                let mut p = owner.clone();
                p.build_cache = Default::default();
                p.regenerate().unwrap();
                assert!(p.exact && p.feature_health.is_empty());
            }),
        ));
        rows.push((
            "hole: owner's M8 made modeled (replace_feature, slabs)",
            8000.0,
            median_ms(1, || {
                let mut p = owner.clone();
                p.build_cache = Default::default();
                let Feature::Hole(mut h) = p.features[k].clone() else {
                    panic!("Hole1 is not a hole")
                };
                h.spec.thread.as_mut().unwrap().modeled = true;
                p.replace_feature(k, Feature::Hole(h)).unwrap();
                assert!(p.exact && p.feature_health.is_empty());
            }),
        ));
    }

    // Extrude / Revolve options (2027): a Box primitive, a Cylinder
    // primitive cut To an inclined work plane, a Sphere primitive joined.
    rows.push((
        "primitives: box, cylinder cut to an inclined plane, sphere join",
        4000.0,
        median_ms(3, || {
            use cadcraft3d::part::primitive::add_primitive;
            use cadcraft3d::part::{
                Extent, ExtrudeFeature, LineRef, Operation, OriginPlane, PlaneRef,
                PrimitiveFeature, PrimitiveKind, SketchPlacement, TargetRef, WorkDef, WorkFeature,
                WorkPlaneDef,
            };
            use cadcraft3d::sketch::Point2;
            let mut p = PartDocument::default();
            let xy = || SketchPlacement::on_origin_plane(OriginPlane::XY);
            let f = PrimitiveFeature::extrude(&p, 40.0);
            add_primitive(
                &mut p,
                PrimitiveKind::Box,
                xy(),
                &[Point2::new(40.0, 30.0), Point2::new(80.0, 60.0)],
                f,
            )
            .unwrap();
            let wp = p
                .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Angle {
                    base: PlaneRef::Origin(OriginPlane::XY),
                    axis: LineRef::Origin(1),
                    angle: 0.3,
                })))
                .unwrap();
            let top = p
                .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                    base: PlaneRef::Origin(OriginPlane::XY),
                    distance: 40.0,
                })))
                .unwrap();
            let on_top = || SketchPlacement {
                plane: PlaneRef::Work(top.clone()),
                ..Default::default()
            };
            let mut e = ExtrudeFeature::new(Vec::new(), 1.0);
            e.extent = Extent::To(TargetRef::Plane(PlaneRef::Work(wp)));
            e.operation = Operation::Cut;
            add_primitive(
                &mut p,
                PrimitiveKind::Cylinder,
                on_top(),
                &[Point2::new(40.0, 30.0), Point2::new(50.0, 30.0)],
                PrimitiveFeature::Extrude(e),
            )
            .unwrap();
            add_primitive(
                &mut p,
                PrimitiveKind::Sphere,
                on_top(),
                &[Point2::new(65.0, 45.0), Point2::new(70.0, 45.0)],
                PrimitiveFeature::Revolve(Operation::Join),
            )
            .unwrap();
        }),
    ));

    // Diagnostics: 1000 user actions journaled (a checkpoint line and the
    // part's state: a delta snapshot + volume / faces / health) on the
    // rounded box.
    let dir = tempfile::tempdir().unwrap();
    let mut jp = rb.clone();
    rows.push((
        "journal 1000 actions (checkpoint + state delta, rounded box)",
        1000.0,
        median_ms(1, || {
            use cadcraft3d::diagnostics::journal::Journal;
            let mut j = Journal::create(&dir.path().join("perf-journal.jsonl")).unwrap();
            for k in 0..1000 {
                j.entry("checkpoint", "Edit", serde_json::json!({}));
                if let Some(cadcraft3d::part::Feature::Box(b)) = jp.features.first_mut() {
                    b.size[0] = 40.0 + (k % 7) as Real;
                }
                j.state("Edit", &mut jp);
            }
        }),
    ));
    // History editing (2.16): the last of 30 features moved to the top,
    // so the 28 steps after it are rebuilt (the dependency check runs over
    // all 30); then the End of Part up and back (cache hits).
    let p30 = blocks_30();
    assert_eq!(p30.features.len(), 30);
    rows.push((
        "reorder: feature 30 of 30 to the top + regenerate",
        4000.0,
        // Once: clones share the cache, a second run would hit it.
        median_ms(1, || {
            let mut p = p30.clone();
            p.move_feature(29, 1).unwrap();
            assert!(p.feature_health.is_empty() && p.exact);
        }),
    ));
    rows.push((
        "End of Part: to 15 of 30 and back to the end (cache warm)",
        300.0,
        median_ms(3, || {
            let mut p = p30.clone();
            p.set_eop(15).unwrap();
            p.set_eop(30).unwrap();
        }),
    ));

    // 30 work features on a box: 10 offset planes, 10 axes (plane x
    // origin plane), 10 points (axis x plane), each built on the previous.
    let mut wf = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    {
        use cadcraft3d::part::{
            LineRef, OriginPlane, PlaneRef, WorkAxisDef, WorkDef, WorkFeature, WorkPlaneDef,
            WorkPointDef,
        };
        let mut defs = Vec::new();
        for k in 0..10 {
            defs.push(WorkDef::Plane(WorkPlaneDef::Offset {
                base: PlaneRef::Face("Box1:Top".into()),
                distance: 2.0 + k as Real,
            }));
            defs.push(WorkDef::Axis(WorkAxisDef::TwoPlanes {
                a: PlaneRef::Work(format!("WorkPlane{}", k + 1)),
                b: PlaneRef::Origin(OriginPlane::XZ),
            }));
            defs.push(WorkDef::Point(WorkPointDef::PlaneLine {
                plane: PlaneRef::Origin(OriginPlane::YZ),
                line: LineRef::Work(format!("WorkAxis{}", k + 1)),
            }));
        }
        for d in defs {
            wf.features
                .push(cadcraft3d::part::Feature::Work(WorkFeature::new(d)));
        }
        // Ids as add_work gives them.
        let mut counts = [0; 3];
        for f in wf.features.iter_mut() {
            if let cadcraft3d::part::Feature::Work(w) = f {
                let (idp, namep) = w.def.prefix();
                let slot = match idp {
                    "WorkPlane" => 0,
                    "WorkAxis" => 1,
                    _ => 2,
                };
                counts[slot] += 1;
                w.id = format!("{idp}{}", counts[slot]);
                w.name = format!("{namep}{}", counts[slot]);
            }
        }
        wf.regenerate().unwrap();
        assert!(wf.feature_health.is_empty(), "{:?}", wf.feature_health);
        assert_eq!(wf.work.points.len(), 10);
    }
    rows.push((
        "regenerate a box with 30 work features",
        20.0,
        median_ms(5, || {
            let mut p = wf.clone();
            p.build_cache = Default::default();
            p.regenerate().unwrap();
        }),
    ));

    let links = links_part(200, false);
    assert_eq!(links.sketches[1].links.len(), 200);
    rows.push((
        "Project Geometry: regenerate 200 circles projected from a sketch",
        10.0,
        median_ms(5, || {
            let mut p = links.clone();
            p.build_cache = Default::default();
            p.regenerate().unwrap();
            assert_eq!(p.sketches[1].health, None);
        }),
    ));

    for (case, budget, part) in [
        (
            "sweep a circle along a spline between projected centres",
            400.0,
            links_part(1, true),
        ),
        (
            "sweep a circle along a quarter arc (exact sweep)",
            150.0,
            sweep_part(0.0, false),
        ),
        (
            "sweep a square 40 with a 90 deg twist (3 lofted pieces)",
            400.0,
            sweep_part(90.0, true),
        ),
        (
            "sweep a circle R17.7 along a spline (owner's session)",
            300.0,
            sweep_spline_part(),
        ),
        (
            "loft square -> circle (2 sections, ruled)",
            60.0,
            loft_part(2),
        ),
        ("loft through 4 sections (smooth)", 100.0, loft_part(4)),
        (
            "loft with 2 arc rails (Ø20 bottle, 21 stations)",
            120.0,
            loft_guided_part("rails"),
        ),
        (
            "loft along a quarter-arc centre line (Ø10)",
            120.0,
            loft_guided_part("center"),
        ),
        (
            "area loft, squares 20 -> 40 over 100 mm",
            60.0,
            loft_guided_part("area"),
        ),
        (
            "loft with a 60 deg Direction condition",
            120.0,
            loft_guided_part("direction"),
        ),
        (
            "loft Smooth (G2) from a box's top face to a square (Join)",
            400.0,
            loft_guided_part("smooth"),
        ),
        (
            "closed-loop loft of 6 circles (ring)",
            250.0,
            loft_guided_part("ring"),
        ),
        (
            "coil: Ø2 spring, 5 turns (exact helical sweep)",
            1000.0,
            coil_part(5.0, false, false),
        ),
        (
            "coil: Ø2 spring, 5 turns, closed ends (loft through stations)",
            1000.0,
            coil_part(5.0, true, false),
        ),
        (
            "coil: thread cut 6 turns into a Ø20 rod (faceted zone)",
            12000.0,
            coil_part(6.0, false, true),
        ),
        (
            "rib: network of 3 webs in an open box",
            1500.0,
            rib_part(true),
        ),
        (
            "rib: web with 2 bosses in an open box",
            1500.0,
            rib_part(false),
        ),
    ] {
        rows.push((
            case,
            budget,
            median_ms(3, || {
                let mut p = part.clone();
                p.build_cache = Default::default();
                p.regenerate().unwrap();
                assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
            }),
        ));
    }

    // Drawing views (spec 4 §6.1): hidden line removal of a plate with a
    // 10 x 10 grid of holes, seen from the front, the top and isometric
    // (meshes taken once, as the drawing's worker does per view).
    {
        use cadcraft3d::drawing::ViewOrientation;
        use cadcraft3d::drawing::hlr::{part_model, view_lines};
        let mut plate = box_with_circle([60.0, 60.0, 8.0], 3.0, 3.0, 2.0, true, 1.0);
        plate.add_pattern(pattern_grid(10, 10, 6.0)).unwrap();
        let meshes = part_model(&plate);
        rows.push((
            "drawing: HLR of a 100-hole plate, front + top + iso views",
            BUDGET_HLR,
            median_ms(3, || {
                for o in [
                    ViewOrientation::Front,
                    ViewOrientation::Top,
                    ViewOrientation::IsoTopRight,
                ] {
                    let l = view_lines(&meshes, &o.frame());
                    assert!(!l.visible.is_empty());
                }
            }),
        ));
    }

    let head = machine();
    println!("{head}");
    println!(
        "{:<62} {:>9} {:>9} {:>9} {:>5} {:>8} {:>8} {:>7}",
        "case", "budget", "median", "cpu", "cores", "peak MB", "machine", "others"
    );
    let mut over = Vec::new();
    let mut log = vec![head];
    for (case, budget, ms, u) in &rows.0 {
        let flag = if ms > budget { "  OVER" } else { "" };
        let u = u.unwrap_or_default();
        let cores = if *ms > 0.0 { u.cpu_ms / ms } else { 0.0 };
        println!(
            "{case:<62} {budget:>7.0} ms {ms:>7.1} ms {:>7.0} ms {cores:>5.1} {:>8.0} {:>7.0}% {:>6.0}%{flag}",
            u.cpu_ms, u.peak_mb, u.machine_pct, u.others_pct
        );
        log.push(format!(
            "{{\"case\":{case:?},\"budget_ms\":{budget},\"median_ms\":{ms:.3},\"cpu_ms\":{:.1},\"cores\":{cores:.2},\"peak_mb\":{:.1},\"start_mb\":{:.1},\"machine_pct\":{:.1},\"others_pct\":{:.1}}}",
            u.cpu_ms, u.peak_mb, u.start_mb, u.machine_pct, u.others_pct
        ));
        if ms > budget {
            // Other programs keeping the machine busy make a missed budget
            // suspect: the message says so.
            let busy = if u.others_pct > 25.0 {
                format!(
                    " (other programs used {:.0}% of the machine meanwhile)",
                    u.others_pct
                )
            } else {
                String::new()
            };
            over.push(format!("{case}: {ms:.0} ms > {budget:.0} ms{busy}"));
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/perf-log");
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if std::fs::create_dir_all(&dir).is_ok() {
        let file = dir.join(format!("perf-{stamp}.jsonl"));
        if std::fs::write(&file, log.join("\n") + "\n").is_ok() {
            println!("resource log: {}", file.display());
        }
    }
    assert!(over.is_empty(), "over budget:\n{}", over.join("\n"));
}

/// Part completion (2026-11-10 / 11): Sketch Driven Pattern, a pattern along
/// an arc, a sweep along a 3D sketch with bends, a revolve about a model
/// edge, the 3D sketch solver, slots and the 3D sketch's curves from faces.
fn part_completion_rows(rows: &mut Rows<'_>) {
    use cadcraft3d::part::sketch3d::Sketch3d;
    use cadcraft3d::part::{
        AxisRef, OriginPlane, PathRef, PatternFeature, PatternKind, RevolveFeature, SweepFeature,
    };
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let timed = |p: &PartDocument| {
        median_ms(3, || {
            let mut c = p.clone();
            c.build_cache = Default::default();
            c.regenerate().unwrap();
        })
    };
    // 36 holes: the hole at (10, 10) and 35 more centre points 10 mm apart.
    let mut sdp = box_with_circle([80.0, 80.0, 10.0], 10.0, 10.0, 2.0, true, 1.0);
    let k = sdp
        .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
        .unwrap();
    for i in 0..6 {
        for j in 0..6 {
            let q = sdp.sketches[k].sketch.plane.project(&Point3::new(
                10.0 + 10.0 * i as Real,
                10.0 + 10.0 * j as Real,
                10.0,
            ));
            sdp.sketches[k].sketch.add_center_point(q);
        }
    }
    let mut p = PatternFeature::sketch_driven();
    p.features = vec!["Extrusion1".into()];
    p.kind = PatternKind::Sketch {
        sketch: Some(sdp.sketches[k].id.clone()),
        base: None,
    };
    sdp.add_pattern(p).unwrap();
    rows.push((
        "Sketch Driven Pattern: 36 holes, regenerate",
        2500.0,
        timed(&sdp),
    ));
    // 12 holes along a half circle.
    let mut arc = box_with_circle([80.0, 60.0, 10.0], 10.0, 10.0, 2.0, true, 1.0);
    let k = arc
        .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
        .unwrap();
    let pl = arc.sketches[k].sketch.plane.clone();
    let at = |x: Real, y: Real| pl.project(&Point3::new(x, y, 10.0));
    let sk = &mut arc.sketches[k].sketch;
    let (c, a, b) = (
        sk.add_point(at(40.0, 10.0)),
        sk.add_point(at(10.0, 10.0)),
        sk.add_point(at(70.0, 10.0)),
    );
    let e = sk.add_arc(c, a, b).unwrap();
    let mut p = PatternFeature::rectangular();
    p.features = vec!["Extrusion1".into()];
    if let PatternKind::Rectangular { first, .. } = &mut p.kind {
        first.path = Some(PathRef::Sketch {
            sketch: arc.sketches[k].id.clone(),
            curves: vec![e],
        });
        first.count = 12;
        first.fitted = true;
        first.spacing = std::f64::consts::PI * 30.0;
    }
    arc.add_pattern(p).unwrap();
    rows.push((
        "Pattern along an arc: 12 holes, regenerate",
        1500.0,
        timed(&arc),
    ));
    // A Ø10 tube along a 3D route of four lines and three bends.
    use nalgebra::Point2;
    let mut tube = PartDocument::default();
    let mut s3 = Sketch3d::new("Sketch3D1", "3D Sketch1");
    let ids: Vec<u32> = [
        [0.0, 0.0, 0.0],
        [80.0, 0.0, 0.0],
        [80.0, 50.0, 30.0],
        [40.0, 90.0, 90.0],
        [40.0, 90.0, 200.0],
    ]
    .iter()
    .map(|p| s3.add_point(Point3::from(*p), false))
    .collect();
    for w in ids.windows(2) {
        s3.add_line(w[0], w[1]).unwrap();
    }
    for &c in &ids[1..4] {
        s3.add_bend(c, 15.0).unwrap();
    }
    tube.sketches3d.push(s3);
    let i = tube
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::YZ), &opts)
        .unwrap();
    tube.sketches[i]
        .sketch
        .add_circle(Point2::new(0.0, 0.0), 5.0)
        .unwrap();
    let rg = tube.sketches[i].sketch.regions();
    tube.add_sweep(
        i,
        SweepFeature::new(
            vec![ProfileRef::of(&rg[0], rg[0].interior_point())],
            PathRef::Sketch3d {
                sketch: "Sketch3D1".into(),
            },
        ),
    )
    .unwrap();
    rows.push((
        "Sweep along a 3D sketch: 4 lines, 3 bends, regenerate",
        800.0,
        timed(&tube),
    ));
    // A 3D sketch route of 60 lines with 59 bends and 30 Perpendicular
    // constraints: solve + path pieces (per edit in the panel).
    {
        use cadcraft3d::part::sketch3d::Constraint3;
        let mut s = Sketch3d::new("Sketch3D1", "3D Sketch1");
        let ids: Vec<u32> = (0..61)
            .map(|k| {
                let t = k as Real;
                s.add_point(
                    Point3::new(40.0 * t, 25.0 * (t * 0.7).sin(), 30.0 * (t * 0.3).cos()),
                    k == 0,
                )
            })
            .collect();
        let lines: Vec<u32> = ids
            .windows(2)
            .map(|w| s.add_line(w[0], w[1]).unwrap())
            .collect();
        for &c in &ids[1..60] {
            s.add_bend(c, 3.0).unwrap();
        }
        let cons: Vec<Constraint3> = (0..30)
            .map(|k| Constraint3::Perpendicular(lines[2 * k], lines[2 * k + 1]))
            .collect();
        rows.push((
            "3D sketch: 60 lines, 59 bends, 30 constraints: solve + pieces",
            250.0,
            median_ms(3, || {
                let mut c = s.clone();
                c.constraints = cons.clone();
                c.solve().unwrap();
                let _ = c.pieces();
            }),
        ));
    }
    // A ring revolved about a box's vertical edge, joined.
    let mut rev = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let b = &rev.body;
    let edge = b
        .edges()
        .find_map(|(id, e)| {
            let d = b.edge_direction(id)?.normalize();
            let (p, q) = (b.vertex(e.start)?.point, b.vertex(e.end)?.point);
            let on = |p: &Point3| (p.x - 40.0).abs() < 1e-9 && p.y.abs() < 1e-9;
            (d.z.abs() > 0.999 && on(&p) && on(&q)).then(|| e.name.clone())?
        })
        .unwrap();
    let i = rev
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts)
        .unwrap();
    rev.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(40.0, 0.0), Point2::new(50.0, 20.0))
        .unwrap();
    let rg = rev.sketches[i].sketch.regions();
    rev.add_revolve(
        i,
        RevolveFeature::new(
            vec![ProfileRef::of(&rg[0], rg[0].interior_point())],
            AxisRef::Edge(edge),
        ),
    )
    .unwrap();
    rows.push((
        "Revolve about a model edge, joined, regenerate",
        400.0,
        timed(&rev),
    ));
    slot_rows(rows);
}

/// Slots (spec 2.3 §3a): 24 round-ended slots with a counterbore on a plate,
/// and the Intersection Curve of a plane with a 36-hole plate's faces.
fn slot_rows(rows: &mut Rows<'_>) {
    use cadcraft3d::part::hole::HoleCenter;
    use cadcraft3d::part::{HoleFeature, HoleSpec, SeatType, Termination};
    let mut part = PartDocument::with_box("Box1", [200.0, 120.0, 10.0]).unwrap();
    let pts: Vec<Point3> = (0..6)
        .flat_map(|i| {
            (0..4).map(move |j| Point3::new(20.0 + 32.0 * i as Real, 15.0 + 30.0 * j as Real, 10.0))
        })
        .collect();
    let (i, ids) = part.create_hole_sketch("Box1:Top", &pts).unwrap();
    let mut s = HoleSpec::slot(6.0, 20.0);
    s.termination = Termination::ThroughAll;
    s.seat = SeatType::Counterbore;
    s.seat_diameter = 10.0;
    s.seat_depth = 3.0;
    let mut def = HoleFeature::new(s);
    def.sketch = part.sketches[i].id.clone();
    def.centers = ids.into_iter().map(HoleCenter::Point).collect();
    part.add_hole(def).unwrap();
    rows.push((
        "Slot: 24 slots with counterbores, regenerate",
        2500.0,
        median_ms(3, || {
            let mut c = part.clone();
            c.build_cache = Default::default();
            c.regenerate().unwrap();
        }),
    ));
    // Intersection Curve: the plane x = 97 through every face of the slotted plate.
    use cadcraft3d::part::sketch3d_curves as curves;
    let faces: Vec<_> = part.body.faces().map(|(f, _)| f).collect();
    let tris = curves::face_triangles(&part.body, &faces);
    let plane = cadcraft3d::kernel::Plane::new(
        Point3::new(97.0, 0.0, 0.0),
        cadcraft3d::kernel::Vector3::y(),
        cadcraft3d::kernel::Vector3::z(),
    )
    .unwrap();
    rows.push((
        "3D sketch: a plane's Intersection Curve with a slotted plate",
        50.0,
        median_ms(5, || {
            let segs = curves::plane_section(&tris, &plane);
            std::hint::black_box(curves::chain_segments(&segs, 1e-4));
        }),
    ));
    // Angled end mills: the V reaches its line (a prism and two half cones
    // glued per slot), 24 blind slots.
    let mut angled = PartDocument::with_box("Box1", [200.0, 120.0, 10.0]).unwrap();
    let (i, ids) = angled.create_hole_sketch("Box1:Top", &pts).unwrap();
    let mut s = HoleSpec::slot(6.0, 20.0);
    s.termination = Termination::Distance;
    s.depth = 5.0;
    s.drill_point = cadcraft3d::part::hole::DrillPoint::Angle;
    s.point_angle = 118f64.to_radians();
    let mut def = HoleFeature::new(s);
    def.sketch = angled.sketches[i].id.clone();
    def.centers = ids.into_iter().map(HoleCenter::Point).collect();
    angled.add_hole(def).unwrap();
    rows.push((
        "Slot: 24 blind slots with an angled end mill, regenerate",
        2500.0,
        median_ms(3, || {
            let mut c = angled.clone();
            c.build_cache = Default::default();
            c.regenerate().unwrap();
        }),
    ));
    // Associative 3D sketch curves: an Intersection Curve of the slotted
    // plate's top with the plane x = 97, computed again at each regeneration.
    use cadcraft3d::part::sketch3d::Sketch3d;
    use cadcraft3d::part::sketch3d_derived::{self as derived, CurveDef, SurfaceInput};
    let curve = CurveDef::Intersection {
        a: SurfaceInput::Faces(vec!["Box1:Top".into()]),
        b: SurfaceInput::Plane(cadcraft3d::part::PlaneRef::Origin(
            cadcraft3d::part::OriginPlane::YZ,
        )),
    };
    let vars = |_: &str| None;
    let inp = derived::Inputs {
        body: &part.body,
        works: &part.work,
        sketches: &part.sketches,
        vars: &vars,
        exact: &part.exact_bodies.0,
    };
    let lines = derived::compute(&curve, &inp, 24).unwrap();
    let pieces = derived::curve_points(lines, 24, 200.0);
    let mut s3 = Sketch3d::new("Sketch3D1", "3D Sketch1");
    s3.add_derived(curve, 24, &pieces).unwrap();
    rows.push((
        "3D sketch: an associative Intersection Curve followed on a slotted plate",
        50.0,
        median_ms(5, || {
            let mut t = s3.clone();
            std::hint::black_box(t.update_derived(&inp));
        }),
    ));
    // Silhouette Curve on the exact surfaces (rule 20: one OK): the slotted
    // plate's 48 round slot ends seen slanted, each outline line carried
    // onto n·d = 0 by Newton steps on the exact cylinders.
    let sil = CurveDef::Silhouette {
        dir: [1.0, 0.3, 0.0],
    };
    rows.push((
        "3D sketch: an exact Silhouette Curve of a slotted plate",
        150.0,
        median_ms(3, || {
            std::hint::black_box(derived::pieces(&sil, &inp, 24).unwrap());
        }),
    ));
}

/// What kernel update 5 brought into use (2026-12-08, `docs/SOLIDCRAFT.md` §7): a G2 fillet of
/// the four vertical edges of a box, and Delete Face with Heal of a turned shaft's ring groove
/// (curved neighbours) and of a blind hole picked by its wall (the floor goes with it).
fn kernel_update5_rows(rows: &mut Rows<'_>) {
    use cadcraft3d::part::body_op::{DeleteFaceOp, DeleteSelect};
    use cadcraft3d::part::{
        AxisRef, BodyOp, BodyOpFeature, Extent, FilletContinuity, OriginPlane, RevolveFeature,
    };
    use cadcraft3d::sketch::Point2;
    let opts = SketchOptions::default();
    // Times `add` on a clone of `p` with its own cache, warmed with `p` first.
    let timed = |p: &PartDocument, add: &dyn Fn(&mut PartDocument)| {
        let mut times: Vec<f64> = (0..3)
            .map(|_| {
                let mut c = p.clone();
                c.build_cache = Default::default();
                c.regenerate().unwrap();
                let t = Instant::now();
                add(&mut c);
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        times.sort_by(f64::total_cmp);
        times[1]
    };
    let heal = |p: &mut PartDocument, keep: &dyn Fn([Real; 3], &str) -> bool| {
        let faces: Vec<_> = p
            .body
            .faces()
            .filter_map(|(id, _)| cadcraft3d::part::shell::face_ref(&p.body, id, None))
            .filter(|r| keep(r.hint, &r.face))
            .collect();
        let mut d = DeleteFaceOp::new();
        d.faces = faces;
        d.select = DeleteSelect::Faces;
        d.heal = true;
        p.add_body_op(BodyOpFeature::new(BodyOp::DeleteFace(d)))
            .unwrap();
        assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    };
    // G2 fillet r 4 of the vertical edges of an 80 x 60 x 20 box.
    let bx = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    let f = |x: &str, y: &str, hint: [Real; 3]| EdgeRef {
        faces: [format!("Box1:{x}"), format!("Box1:{y}")],
        hint,
    };
    let vertical = vec![
        f("Front", "Right", [80.0, 0.0, 10.0]),
        f("Right", "Back", [80.0, 60.0, 10.0]),
        f("Back", "Left", [0.0, 60.0, 10.0]),
        f("Left", "Front", [0.0, 0.0, 10.0]),
    ];
    rows.push((
        "fillet Smooth (G2) of 4 edges of a box (add_blend)",
        1500.0,
        timed(&bx, &|c| {
            let mut b = BlendFeature::fillet(vertical.clone(), 4.0);
            b.continuity = FilletContinuity::Smooth;
            c.add_blend(b).unwrap();
            assert!(c.feature_health.is_empty(), "{:?}", c.feature_health);
        }),
    ));
    // Fillet r 4 of a box's three edges at one corner, the corner set back 8 mm.
    let corner = vec![
        f("Top", "Right", [80.0, 30.0, 20.0]),
        f("Top", "Back", [40.0, 60.0, 20.0]),
        f("Right", "Back", [80.0, 60.0, 10.0]),
    ];
    let at = bx
        .body
        .vertices()
        .map(|(v, x)| ((x.point - Point3::new(80.0, 60.0, 20.0)).norm(), v))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, v)| v)
        .unwrap();
    let setback = cadcraft3d::part::CornerSetback::of_vertex(&bx.body, at, 8.0).unwrap();
    rows.push((
        "fillet with a corner setback at a box corner (add_blend)",
        1500.0,
        timed(&bx, &|c| {
            let mut b = BlendFeature::fillet(corner.clone(), 4.0);
            b.setbacks = vec![setback.clone()];
            c.add_blend(b).unwrap();
            assert!(c.feature_health.is_empty(), "{:?}", c.feature_health);
        }),
    ));
    // A shaft r 10 x 50 with a ring groove to r 8 (z 20..25).
    let mut shaft = PartDocument::default();
    let i = shaft
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts)
        .unwrap();
    let sk = &mut shaft.sketches[i].sketch;
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 20.0),
        (8.0, 20.0),
        (8.0, 25.0),
        (10.0, 25.0),
        (10.0, 50.0),
        (0.0, 50.0),
    ];
    let ids: Vec<_> = pts
        .iter()
        .map(|&(x, y)| sk.add_point(Point2::new(x, y)))
        .collect();
    for k in 0..ids.len() {
        sk.add_line_between(ids[k], ids[(k + 1) % ids.len()])
            .unwrap();
    }
    let reg = sk.regions();
    let profiles: Vec<ProfileRef> = reg
        .iter()
        .map(|g| ProfileRef::of(g, g.interior_point()))
        .collect();
    shaft
        .add_revolve(i, RevolveFeature::new(profiles, AxisRef::Origin(2)))
        .unwrap();
    rows.push((
        "delete face with heal of a turned shaft's ring groove (add_body_op)",
        1500.0,
        timed(&shaft, &|c| {
            heal(c, &|h, _| {
                h[2] > 20.0 - 1e-6 && h[2] < 25.0 + 1e-6 && h[0].hypot(h[1]) < 10.0 - 1e-3
            })
        }),
    ));
    // A blind hole r 8, 5 deep, in an 80 x 60 x 20 box, picked by its wall alone.
    let mut blind = bx.clone();
    let k = blind
        .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
        .unwrap();
    let c = blind.sketches[k]
        .sketch
        .plane
        .project(&Point3::new(30.0, 30.0, 20.0));
    let sk = &mut blind.sketches[k].sketch;
    sk.add_circle(c, 8.0).unwrap();
    let reg = sk.regions();
    let profiles: Vec<ProfileRef> = reg
        .iter()
        .filter(|g| (g.interior_point() - c).norm() < 8.0)
        .map(|g| ProfileRef::of(g, g.interior_point()))
        .collect();
    let mut ex = ExtrudeFeature::new(profiles, 5.0);
    ex.operation = Operation::Cut;
    ex.direction = ExtentDirection::Flipped;
    ex.extent = Extent::Distance;
    blind.add_extrude(k, ex).unwrap();
    rows.push((
        "delete face with heal of a blind hole's wall, floor grown (add_body_op)",
        800.0,
        timed(&blind, &|c| {
            heal(c, &|h, n| {
                n.starts_with("Extrusion") && h[2] > 15.0 + 1e-3 && h[2] < 20.0 - 1e-3
            })
        }),
    ));
}

/// What kernel update 5 brought into use, alone (`cargo test --release --test perf kernel_update5`).
#[test]
fn kernel_update5_within_budget() {
    if std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some() {
        return;
    }
    let mut rows = Rows::default();
    kernel_update5_rows(&mut rows);
    let over: Vec<String> = rows
        .0
        .iter()
        .filter(|(_, budget, ms, _)| ms > budget)
        .map(|(case, budget, ms, _)| format!("{case}: {ms:.0} ms > {budget:.0} ms"))
        .collect();
    assert!(
        over.is_empty(),
        "over budget:
{}",
        over.join(
            "
"
        )
    );
}

/// The part completion cases alone (`cargo test --release --test perf part_completion`).
#[test]
fn part_completion_within_budget() {
    if std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some() {
        return;
    }
    let mut rows = Rows::default();
    part_completion_rows(&mut rows);
    let over: Vec<String> = rows
        .0
        .iter()
        .filter(|(_, budget, ms, _)| ms > budget)
        .map(|(case, budget, ms, _)| format!("{case}: {ms:.0} ms > {budget:.0} ms"))
        .collect();
    assert!(over.is_empty(), "over budget:\n{}", over.join("\n"));
}

/// Alias input / command search (spec 0.15 §5.1, §5.3): ranking 300
/// commands on every keystroke stays under 1 ms (the budget of a frame's
/// share; `docs/PERF.md`).
#[test]
fn command_search_per_keystroke() {
    if std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some() {
        return;
    }
    use cadcraft3d::command::matcher::{Fields, Folded, Query, rank};
    let words = [
        "Extrude",
        "Revolve",
        "Sweep",
        "Loft",
        "Point",
        "Center",
        "Two",
        "Three",
        "Arc",
        "Line",
        "Rectangle",
        "Pattern",
        "Circular",
        "Work",
        "Plane",
        "Axis",
        "Slot",
        "Spline",
        "Fillet",
        "Chamfer",
    ];
    let bg = [
        "Изтегляне",
        "Завъртане",
        "Точка",
        "Масив",
        "Равнина",
        "Дъга",
    ];
    let cmds: Vec<Folded> = (0..300)
        .map(|k| {
            let name = format!(
                "{} {} {}",
                words[k % 20],
                words[(k / 20) % 20],
                words[(k * 7) % 20]
            );
            let b = format!("{} {}", bg[k % 6], bg[(k / 6) % 6]);
            let alias = format!("{}{}", &words[k % 20][..1], k % 7);
            let tip =
                format!("{name}: pick the geometry, then set the options in Properties ({b})");
            Folded::new(&Fields {
                aliases: &[alias.as_str()],
                names: &[name.as_str(), b.as_str()],
                tip: &tip,
            })
        })
        .collect();
    let keys = [
        "e", "ex", "ext", "extr", "extru", "и", "из", "изт", "two p", "rect*", "c?rc", "zzz",
    ];
    let ms = median_ms(5, || {
        let mut hits = 0;
        for q in keys {
            let q = Query::new(q);
            let recent = [3usize, 17, 42];
            let mut r: Vec<_> = cmds
                .iter()
                .enumerate()
                .filter_map(|(k, c)| rank(&q, c, recent.iter().position(|&x| x == k)))
                .collect();
            r.sort_unstable();
            hits += r.len();
        }
        assert!(hits > 0);
    }) / keys.len() as f64;
    println!("command search: {ms:.3} ms per keystroke (300 commands)");
    assert!(ms < 1.0, "command search: {ms:.3} ms per keystroke > 1 ms");
}

/// The Contact Solver checks every frame of a drag: two parts of ~1000 triangles passing
/// through each other, within a frame's budget (spec 3.1b, rule 20).
#[test]
fn contact_check_of_a_drag() {
    if std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some() {
        return;
    }
    use cadcraft3d::assembly::PickMesh;
    use cadcraft3d::assembly::motion::{contact_tolerance, mesh_overlap};
    use cadcraft3d::kernel::{Transform3, Vector3};
    use cadcraft3d::part::{OriginPlane, PartDocument, SketchPlacement};
    use cadcraft3d::sketch::Point2;
    let mut part = PartDocument::default();
    let opts = cadcraft3d::part::SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts)
        .unwrap();
    let sk = &mut part.sketches[i].sketch;
    sk.add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 100.0))
        .unwrap();
    for x in 0..6 {
        for y in 0..6 {
            sk.add_circle(
                Point2::new(10.0 + 16.0 * f64::from(x), 10.0 + 16.0 * f64::from(y)),
                4.0,
            )
            .unwrap();
        }
    }
    let regions = part.sketches[i].sketch.regions();
    let plate = regions
        .iter()
        .max_by_key(|r| r.holes.len())
        .unwrap()
        .clone();
    let e = cadcraft3d::part::ExtrudeFeature::new(
        vec![cadcraft3d::part::ProfileRef::of(
            &plate,
            plate.interior_point(),
        )],
        10.0,
    );
    part.add_extrude(i, e).unwrap();
    let m = PickMesh::of(&part);
    let (ta, tb) = (
        Transform3::identity(),
        Transform3::new(Vector3::new(90.0, 90.0, 5.0), Vector3::zeros()),
    );
    let apart = Transform3::new(
        Vector3::new(150.0, 79.3, 0.0),
        Vector3::new(0.0, 0.0, std::f64::consts::FRAC_PI_4),
    );
    let tol = contact_tolerance(&m, &m);
    let mut times = Vec::new();
    for _ in 0..5 {
        let t = std::time::Instant::now();
        assert!(mesh_overlap(&m, &ta, &m, &tb, tol).is_some());
        // Boxes overlapping, the material apart: every sample tested.
        assert!(mesh_overlap(&m, &ta, &m, &apart, tol).is_none());
        times.push(t.elapsed().as_secs_f64() * 1e3);
    }
    times.sort_by(f64::total_cmp);
    let ms = times[2];
    println!("contact check of a 36-hole plate pair: {ms:.1} ms");
    assert!(ms < 5.0, "contact check took {ms:.1} ms");
}

/// Spec 6.3 §6.6: Smart Drop chooses a size on every new item under the cursor,
/// within a frame even in the largest family.
#[test]
fn smart_drop_chooses_within_a_frame() {
    use cadcraft3d::components::fit::{Fit, Target, choose};
    let all = cadcraft3d::components::samples::all();
    let mut families = std::collections::BTreeMap::<&str, Vec<Fit>>::new();
    for s in &all {
        families
            .entry(s.family.as_str())
            .or_default()
            .push(Fit::of(&s.kind));
    }
    let largest = families
        .values()
        .max_by_key(|f| f.len())
        .unwrap_or_else(|| panic!("no families"));
    let t = Target {
        hole: true,
        diameter: 9.0,
        thread: None,
        depth: 12.0,
        blind: false,
    };
    let start = std::time::Instant::now();
    for _ in 0..1000 {
        std::hint::black_box(choose(largest, &t));
    }
    let each = start.elapsed().as_secs_f64();
    println!("Smart Drop choice among {}: {:.3} ms", largest.len(), each);
    assert!(
        within(each, 16.0),
        "1000 choices took {each:.1} s: over a frame each"
    );
}

/// Spec 6.3 §6.6: a new library member takes at most 500 ms to build.
#[test]
fn library_samples_build_within_budget() {
    let mut seen = std::collections::BTreeSet::new();
    for sample in cadcraft3d::components::samples::all() {
        // The largest of each family costs the most, and its first shows it.
        if !seen.insert(sample.family.clone()) {
            continue;
        }
        let ms = median_ms(3, || {
            sample.part().unwrap();
        });
        println!("library sample {}: {ms:.0} ms", sample.designation());
        assert!(
            within(ms, 500.0),
            "{}: {ms:.0} ms > 500 ms",
            sample.designation()
        );
    }
}

/// Spec 6.3 §6.0b: a fastener built directly (no Boolean, display mesh
/// included) takes at most 50 ms, at every level, smallest and largest size.
#[test]
fn library_fasteners_build_directly() {
    use cadcraft3d::components::samples::{Detail, Kind, all};
    let every: Vec<_> = all()
        .into_iter()
        .filter(|s| {
            matches!(
                s.kind,
                Kind::HexBolt(..)
                    | Kind::PartThreadBolt(..)
                    | Kind::SocketScrew(..)
                    | Kind::HexNut(..)
                    | Kind::Countersunk(..)
                    | Kind::ButtonHead(..)
                    | Kind::SetScrew(..)
                    | Kind::FlangeBolt(..)
                    | Kind::FlangeNut(..)
                    | Kind::CapNut(..)
            )
        })
        .collect();
    assert!(every.len() > 100, "{} members", every.len());
    for (k, s) in every.iter().enumerate() {
        let first = k == 0 || every[k - 1].family != s.family;
        let last = k + 1 == every.len() || every[k + 1].family != s.family;
        if !first && !last {
            continue;
        }
        for detail in Detail::ALL {
            let ms = median_ms(3, || {
                s.part_at(detail).unwrap();
            });
            println!("{} {}: {ms:.1} ms", s.designation(), detail.label());
            assert!(
                within(ms, 50.0),
                "{} {}: {ms:.1} ms > 50 ms",
                s.designation(),
                detail.label()
            );
        }
    }
}

/// Representations are synced once a frame while an assembly has them (rule 20).
#[test]
fn representations_sync_within_a_frame() {
    use cadcraft3d::assembly::reps::Representations;
    use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentId};
    use cadcraft3d::kernel::Transform3;
    let mut a = AssemblyDocument::default();
    let r = DocRef::local(DocumentId::new_random());
    for k in 0..2000 {
        a.place(
            r,
            "Bolt",
            Transform3::translation(k as Real, 0.0, 0.0),
            false,
        );
    }
    let mut reps = Representations::default();
    reps.new_view(&a);
    reps.new_variant(&a);
    reps.new_position(&mut a);
    let ms = median_ms(9, || {
        reps.sync(&a);
    });
    println!("representations sync, 2000 occurrences: {ms:.2} ms");
    assert!(within(ms, 4.0), "{ms:.2} ms > 4 ms");
}

/// Bringing a part's active variant up to date runs four times a second (rule 20).
#[test]
fn part_variants_sync_stays_small() {
    use cadcraft3d::part::expr::Unit;
    let mut p = PartDocument::with_box("Box1", [20.0, 10.0, 5.0]).unwrap();
    for _ in 0..200 {
        p.add_user_parameter(Unit::Mm);
    }
    p.new_variant();
    let ms = median_ms(9, || {
        p.variants_sync();
    });
    println!("part variants sync, 200 parameters: {ms:.2} ms");
    assert!(within(ms, 20.0), "{ms:.2} ms > 20 ms");
}

/// Spec 6.3 §6.5b: the fittings with most in them stay direct builds: DN 600 with 20 bolt holes,
/// the largest tee. Through the Boolean they took 5 s and 39 s.
#[test]
fn library_flange_and_tee_build_directly() {
    let every = cadcraft3d::components::samples::all();
    for (family, size) in [("EN 1092-1 Type 11", "DN600"), ("ASME B16.9 Tee", "NPS 24")] {
        let s = every
            .iter()
            .find(|s| s.family == family && s.size == size)
            .unwrap();
        let ms = median_ms(3, || {
            s.part().unwrap();
        });
        println!("library {}: {ms:.0} ms", s.designation());
        assert!(
            within(ms, 150.0),
            "{}: {ms:.0} ms > 150 ms",
            s.designation()
        );
    }
}

/// Spec 6.3 §6.5c, rule 20: every T-slot profile (Bosch Rexroth's 90x180 the largest) builds
/// within 200 ms, its section's fit included. The old cavity model took 0.5 s (80x80L) and 1.0 s (90x180).
#[test]
fn library_t_slot_profiles_build_within_budget() {
    use cadcraft3d::components::samples::Kind;
    let every = cadcraft3d::components::samples::all();
    let profiles: Vec<_> = every
        .iter()
        .filter(|s| matches!(s.kind, Kind::Shape(f, ..) if f.contains("slot")))
        .collect();
    assert!(profiles.len() >= 22, "{} profiles", profiles.len());
    for s in profiles {
        let ms = median_ms(3, || {
            s.part().unwrap();
        });
        println!("library {}: {ms:.0} ms", s.designation());
        assert!(
            within(ms, 200.0),
            "{}: {ms:.0} ms > 200 ms",
            s.designation()
        );
    }
}

/// Spec 6.3 §6.5c, rule 20: the automation elements of 2026-11-19 (support units, jaw couplings,
/// clamp collars, profile T-nuts, rails and carriages) build within 200 ms at Standard, the first
/// and last size of each family; Full support units within 500 ms. A Full rail of 1 m or more is two
/// Cuts of up to 17 holes (counterbores, then holes): 0.5-0.95 s measured on a loaded machine
/// 2026-11-19, so 1 s until one Boolean of stepped tools replaces them.
#[test]
fn library_automation_elements_build_within_budget() {
    use cadcraft3d::components::samples::{Detail, Kind};
    let every = cadcraft3d::components::samples::all();
    let ours = |k: &Kind| {
        matches!(
            k,
            Kind::Support(..)
                | Kind::JawCoupling(..)
                | Kind::ClampCollar(..)
                | Kind::SlotNut(..)
                | Kind::Rail(..)
                | Kind::Carriage(..)
        )
    };
    let picked: Vec<_> = every
        .iter()
        .enumerate()
        .filter(|(i, s)| {
            ours(&s.kind)
                && (*i == 0
                    || every[i - 1].family != s.family
                    || every.get(i + 1).is_none_or(|n| n.family != s.family))
        })
        .map(|(_, s)| s)
        .collect();
    assert!(picked.len() >= 12, "{} members", picked.len());
    for s in picked {
        let ms = median_ms(3, || {
            s.part().unwrap();
        });
        println!("library {}: {ms:.0} ms", s.designation());
        assert!(
            within(ms, 200.0),
            "{}: {ms:.0} ms > 200 ms",
            s.designation()
        );
        let full = matches!(s.kind, Kind::Support(..))
            || matches!(s.kind, Kind::Rail(.., l) if l >= 1000.0);
        if full {
            let ms = median_ms(3, || {
                s.part_at(Detail::Full).unwrap();
            });
            let budget = if matches!(s.kind, Kind::Rail(..)) {
                1000.0
            } else {
                500.0
            };
            println!("library {} Full: {ms:.0} ms", s.designation());
            assert!(
                within(ms, budget),
                "{} Full: {ms:.0} ms > {budget} ms",
                s.designation()
            );
        }
    }
}

/// A solve works out each component's free motions (View > Degrees of Freedom).
#[test]
fn free_motions_stay_small_in_a_solve() {
    use cadcraft3d::assembly::relation::{Constraint, ConstraintKind, GeomRef, OriginItem};
    use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentId};
    use cadcraft3d::kernel::Transform3;
    let mut a = AssemblyDocument::default();
    let r = DocRef::local(DocumentId::new_random());
    let plane = |occurrence| GeomRef::Origin {
        sub: Vec::new(),
        occurrence,
        item: OriginItem::XyPlane,
    };
    let base = a.place(r, "Base", Transform3::identity(), true);
    for _ in 0..200 {
        let o = a.place(r, "Block", Transform3::identity(), false);
        a.add_constraint(Constraint {
            id: 0,
            name: String::new(),
            kind: ConstraintKind::Flush,
            a: plane(base),
            b: plane(o),
            value: 0.0,
            expr: None,
            aligned: false,
            suppressed: false,
            locked: false,
            min: None,
            max: None,
            resting: false,
            plane: None,
        });
    }
    let local = |g: &GeomRef| match g {
        GeomRef::Origin { item, .. } => Ok(item.geom()),
        _ => Err("not here".to_owned()),
    };
    let ms = median_ms(5, || {
        let s = cadcraft3d::assembly::solve(&a, &local, None);
        assert_eq!(s.free.len(), 200);
    });
    println!("solve with free motions, 200 components: {ms:.2} ms");
    assert!(within(ms, 200.0), "{ms:.2} ms > 200 ms");
}

/// The Full level's details and shaped rollers, each row a new member: within a new member's budget (spec 6.3 §6.6).
#[test]
fn library_full_details_within_budget() {
    use cadcraft3d::components::samples::{Detail, all};
    let mut worst = (0.0_f64, String::new());
    for s in all() {
        let shaped = s.bearing_style().is_some_and(|b| {
            use cadcraft3d::components::icon::BearingStyle as B;
            matches!(b, B::Tapered | B::TwoBarrels)
        });
        if s.finish.is_none() && !shaped {
            continue;
        }
        // The fastest of two: the first may meet another process's burst.
        let mut best = f64::MAX;
        for _ in 0..2 {
            let at = std::time::Instant::now();
            s.part_at(Detail::Full).unwrap();
            best = best.min(at.elapsed().as_secs_f64() * 1000.0);
        }
        if best > worst.0 {
            worst = (best, format!("{} {}", s.family, s.size));
        }
    }
    eprintln!("slowest Full member: {:.0} ms, {}", worst.0, worst.1);
    assert!(
        within(worst.0, 500.0),
        "{}: {:.0} ms > 500 ms",
        worst.1,
        worst.0
    );
}

/// Bolted Connection (spec 6.2): finding the plates along the axis runs when
/// the panel's inputs change (within a frame), OK's holes in the tools part and
/// the cut of a plate stay within a command's 200 ms (rule 20).
#[test]
fn bolted_connection_within_budget() {
    use cadcraft3d::assembly::PickMesh;
    use cadcraft3d::assembly::bolted::{self, Axis, BoltKind, BoltedConnection, Making, Placement};
    use cadcraft3d::assembly::features;
    use cadcraft3d::assembly::relation::GeomRef;
    use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentData, Project};
    use cadcraft3d::kernel::{Point3, Transform3, Vector3};
    use cadcraft3d::part::hole::FastenerFit;
    use cadcraft3d::part::standards::{ISO_METRIC, Standards};
    let plate = PartDocument::with_box("Box1", [120.0, 80.0, 10.0]).unwrap();
    let mesh = PickMesh::of(&plate);
    let axis = Axis {
        at: Point3::new(60.0, 40.0, 20.0),
        dir: -Vector3::z(),
        length: 0.0,
    };
    let parts = [
        (mesh.triangles(), Transform3::identity()),
        (mesh.triangles(), Transform3::translation(0.0, 0.0, 10.0)),
    ];
    let along = median_ms(5, || {
        std::hint::black_box(bolted::stack_along(&parts, &axis, 6.25, 0.05));
    });
    let mut project = Project::new("Perf");
    let doc = project.add_document("Plate", DocumentData::Part(plate));
    let mut a = AssemblyDocument::default();
    let lower = a.place(DocRef::local(doc), "Plate", Transform3::identity(), true);
    let upper = a.place(
        DocRef::local(doc),
        "Plate",
        Transform3::translation(0.0, 0.0, 10.0),
        true,
    );
    let asm = project.add_document("Top", DocumentData::Assembly(a));
    let h = bolted::hole_sizes(Standards::global(), ISO_METRIC, "M8", FastenerFit::Normal).unwrap();
    let axis = Axis {
        length: 20.0,
        ..axis
    };
    let face = |occurrence: u32, name: &str| GeomRef::Face {
        occurrence,
        sub: Vec::new(),
        name: name.into(),
        hint: [60.0, 40.0, 0.0],
    };
    let m = Making {
        drills: Vec::new(),
        instances: vec![bolted::Instance::new(
            axis,
            bolted::hole_ops(&axis, BoltKind::ThroughAll, &h, 0.0),
            &[vec![upper], vec![lower]],
            &[],
        )],
        start_plane: (Point3::new(0.0, 0.0, 20.0), Vector3::z()),
        end_plane: (Point3::origin(), -Vector3::z()),
        fasteners: Vec::new(),
        record: BoltedConnection {
            id: 0,
            name: String::new(),
            kind: BoltKind::ThroughAll,
            placement: Placement::OnPoint,
            start: face(upper, "Box1:Top"),
            references: Vec::new(),
            distances: [0.0; 2],
            spread: bolted::Spread::One,
            fit: Default::default(),
            seat: Default::default(),
            length: None,
            end: face(lower, "Box1:Bottom"),
            end_auto: true,
            thread: ISO_METRIC.into(),
            size: "M8".into(),
            fasteners: Vec::new(),
            holes: Vec::new(),
            drilled: Vec::new(),
            free_turn: false,
            calc: None,
        },
    };
    let t = std::time::Instant::now();
    let mut done = project.clone();
    bolted::make(&mut done, asm, m).unwrap();
    let ok = t.elapsed().as_secs_f64() * 1000.0;
    let Some(DocumentData::Assembly(a)) = done.document(asm).map(|d| &d.data) else {
        panic!("no assembly")
    };
    let f = a.features.clone().unwrap();
    let tools_doc = a.find(f.occurrence).unwrap().component.document;
    let (Some(DocumentData::Part(tools)), Some(DocumentData::Part(plate))) = (
        done.document(tools_doc).map(|d| &d.data),
        done.document(doc).map(|d| &d.data),
    ) else {
        panic!("no parts")
    };
    let tools = features::tools_for(a, tools, &[lower]);
    let cut = median_ms(3, || {
        std::hint::black_box(features::cut(plate, &Transform3::identity(), &tools).unwrap());
    });
    println!(
        "Bolted Connection: plates along the axis {along:.2} ms, OK {ok:.1} ms, cut {cut:.1} ms"
    );
    assert!(
        within(along, 16.0),
        "plates along the axis {along:.2} ms > 16 ms"
    );
    assert!(within(ok, 200.0), "OK {ok:.1} ms > 200 ms");
    assert!(within(cut, 200.0), "cut of a plate {cut:.1} ms > 200 ms");
}

/// Spec 0.19 §3.3: a background OK costs the main thread only the copy of the part and its
/// signature, and each frame while the worker builds only a look at the progress. The case is
/// the 32 × 32 hole plate: built once, then rebuilt from scratch on a worker while this thread
/// measures what a frame does.
#[test]
fn background_ok_leaves_the_frame_free() {
    use cadcraft3d::part::progress;
    let mut part = box_with_circle([170.0, 170.0, 5.0], 5.0, 5.0, 1.5, true, 5.0);
    part.add_pattern(pattern_grid(32, 32, 5.0)).unwrap();
    // What the OK does on the main thread: copy the part, sign it (features, sketches).
    let start_ms = median_ms(5, || {
        let copy = part.clone();
        let sig = serde_json::to_vec(&copy.features).unwrap().len()
            + serde_json::to_vec(&copy.sketches).unwrap().len();
        assert!(sig > 0);
    });
    println!("background OK start, 1024 holes: {start_ms:.2} ms");
    // A frame while the worker rebuilds: the progress of the running jobs.
    let mut trial = part.clone();
    trial.build_cache = Default::default();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let worker = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            let _r = progress::Reporter::install_cancellable("perf rebuild", flag);
            let _ = trial.regenerate();
        })
        .unwrap();
    let frame_ms = median_ms(9, || {
        let jobs = progress::running();
        assert!(jobs.iter().all(|j| !j.text().is_empty()));
    });
    cancel.store(true, Ordering::Relaxed);
    let _ = worker.join();
    println!("frame while a background job builds: {frame_ms:.3} ms");
    assert!(within(start_ms, 5.0), "{start_ms:.2} ms > 5 ms");
    assert!(within(frame_ms, 1.0), "{frame_ms:.3} ms > 1 ms");
}

/// Hover in an assembly (spec 0.20 §3.6, rule 20): the ray under the cursor against a board of
/// 625 plates with a hole (`assembly::pick_among`, as `asm_pick` does on every frame the cursor
/// moves over the view). Each part's triangles are tested only when the ray meets its box: all
/// of them were tested on every hover.
#[test]
fn assembly_hover_on_625_parts_within_budget() {
    use cadcraft3d::assembly::{PickMesh, pick_among};
    use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentId};
    use cadcraft3d::kernel::{Transform3, Vector3};
    let part = box_with_circle([8.0, 8.0, 2.0], 4.0, 4.0, 1.5, true, 1.0);
    let mesh = Arc::new(PickMesh::of(&part));
    let mut a = AssemblyDocument::default();
    let r = DocRef::local(DocumentId::new_random());
    for i in 0..25 {
        for j in 0..25 {
            a.place(
                r,
                "Plate",
                Transform3::translation(i as Real * 10.0, j as Real * 10.0, 0.0),
                true,
            );
        }
    }
    // Rays from above at a slant, across the board: over plates, holes and gaps.
    let rays: Vec<(Point3, Vector3)> = (0..40)
        .map(|k| {
            let x = 3.0 + k as Real * 6.1;
            (
                Point3::new(x, x * 0.9, 400.0),
                Vector3::new(0.1, -0.05, -1.0).normalize(),
            )
        })
        .collect();
    let pick =
        |(o, d): &(Point3, Vector3)| pick_among(&a, o, d, &|_| Some(mesh.clone()), &|_| true);
    let hits = rays.iter().filter(|r| pick(r).is_some()).count();
    assert!(
        hits > 0 && hits < rays.len(),
        "{hits} of {} rays hit",
        rays.len()
    );
    let ms = median_ms(5, || {
        for r in &rays {
            std::hint::black_box(pick(r));
        }
    }) / rays.len() as f64;
    println!(
        "assembly hover, 625 parts ({} triangles each): {ms:.3} ms a pick",
        mesh.triangles().len()
    );
    assert!(within(ms, 1.0), "{ms:.3} ms a pick > 1 ms");
}

/// Direct Edit (spec 5.5a): one edit of each kind on a small part, regenerated from scratch
/// (the box, its round or hole, then the edit). Budgets: an OK within 100–200 ms (rule 20); a
/// hole moved sideways goes through the kernel's general local operation.
fn direct_edit_rows(rows: &mut Rows<'_>) {
    use cadcraft3d::part::FaceRef;
    use cadcraft3d::part::direct_edit::{DirectEditOp, DirectStep};
    use cadcraft3d::part::{BodyOp, BodyOpFeature};
    let fref = |name: &str, hint: [Real; 3]| FaceRef {
        face: name.into(),
        hint,
    };
    let timed = |base: &PartDocument, step: DirectStep| {
        let f = BodyOpFeature::new(BodyOp::DirectEdit(DirectEditOp::of(step)));
        median_ms(3, || {
            let mut c = base.clone();
            c.build_cache = Default::default();
            c.add_body_op(f.clone()).unwrap();
        })
    };
    let block = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let mut rounded = block.clone();
    rounded
        .add_blend(BlendFeature::fillet(
            vec![EdgeRef {
                faces: ["Box1:Right".into(), "Box1:Top".into()],
                hint: [40.0, 15.0, 20.0],
            }],
            4.0,
        ))
        .unwrap();
    let round = rounded
        .body
        .faces()
        .filter_map(|(_, f)| f.name.clone())
        .find(|n| n.contains(":Round["))
        .unwrap();
    let a = std::f64::consts::FRAC_PI_4;
    let on_round = [40.0 - 4.0 + 4.0 * a.cos(), 15.0, 20.0 - 4.0 + 4.0 * a.sin()];
    let plate = box_with_circle([80.0, 60.0, 10.0], 30.0, 30.0, 5.0, true, 1.0);
    let wall = plate
        .body
        .faces()
        .find(|(_, f)| {
            f.mesh.as_ref().is_some_and(|m| {
                m.positions
                    .iter()
                    .all(|q| ((q.x - 30.0).powi(2) + (q.y - 30.0).powi(2) - 25.0).abs() < 0.05)
            })
        })
        .and_then(|(_, f)| f.name.clone())
        .unwrap();
    let s = 0.5_f64.sqrt();
    rows.push((
        "Direct Edit: Press/Pull a box's top",
        150.0,
        timed(
            &block,
            DirectStep::Move {
                faces: vec![fref("Box1:Top", [20.0, 15.0, 20.0])],
                direction: [0.0, 0.0, 1.0],
                distance: 5.0,
                blending: true,
            },
        ),
    ));
    rows.push((
        "Direct Edit: rotate a side 5°",
        150.0,
        timed(
            &block,
            DirectStep::Rotate {
                faces: vec![fref("Box1:Right", [40.0, 15.0, 10.0])],
                origin: [40.0, 0.0, 0.0],
                axis: [0.0, 1.0, 0.0],
                angle: 5.0_f64.to_radians(),
                blending: true,
            },
        ),
    ));
    rows.push((
        "Direct Edit: move a rounded side (Automatic Blending)",
        250.0,
        timed(
            &rounded,
            DirectStep::Move {
                faces: vec![fref("Box1:Right", [40.0, 15.0, 5.0])],
                direction: [s, 0.0, s],
                distance: 5.0 / s,
                blending: true,
            },
        ),
    ));
    rows.push((
        "Direct Edit: round radius 4 -> 6",
        150.0,
        timed(
            &rounded,
            DirectStep::Radius {
                faces: vec![fref(&round, on_round)],
                radius: 6.0,
            },
        ),
    ));
    rows.push((
        "Direct Edit: hole radius 5 -> 7 (cut again)",
        200.0,
        timed(
            &plate,
            DirectStep::Radius {
                faces: vec![fref(&wall, [35.0, 30.0, 5.0])],
                radius: 7.0,
            },
        ),
    ));
    rows.push((
        "Direct Edit: hole moved 10 mm",
        500.0,
        timed(
            &plate,
            DirectStep::Move {
                faces: vec![fref(&wall, [35.0, 30.0, 5.0])],
                direction: [1.0, 0.0, 0.0],
                distance: 10.0,
                blending: true,
            },
        ),
    ));
}

/// The Direct Edit cases alone (`cargo test --release --test perf direct_edit`).
#[test]
fn direct_edit_within_budget() {
    let mut rows = Rows::default();
    direct_edit_rows(&mut rows);
    let over: Vec<String> = rows
        .0
        .iter()
        .filter(|(_, budget, ms, _)| !within(*ms, *budget))
        .map(|(case, budget, ms, _)| format!("{case}: {ms:.0} ms > {budget:.0} ms"))
        .collect();
    assert!(over.is_empty(), "over budget:\n{}", over.join("\n"));
}

/// Project to Surface onto a revolved spline wall (a circle and a slanted
/// line from a plane above it): the display triangles' points carried onto
/// the exact surface and refined until the spline keeps within 1e-5 × size
/// (`part::sketch3d_curves::project_exact`). Measured 288 ms (test profile, 2026-12-04).
const BUDGET_PROJECT_TO_SURFACE: f64 = 600.0;

#[test]
fn project_to_surface_within_budget() {
    use cadcraft3d::part::sketch3d_derived::{CurveDef, Inputs, ProjectHow, pieces};
    use cadcraft3d::part::work::{WorkDef, WorkFeature, WorkPlaneDef};
    use cadcraft3d::part::{AxisRef, OriginPlane, PlaneRef, RevolveFeature};
    use cadcraft3d::sketch::Point2;
    let o = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let mut part = PartDocument::default();
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    let sk = &mut part.sketches[k].sketch;
    let mut p = |x: Real, y: Real| sk.add_fixed_point(Point2::new(x, y));
    let (a, b, c, d) = (p(0.0, 0.0), p(10.0, 0.0), p(11.0, 36.0), p(0.0, 36.0));
    let (m1, m2) = (p(13.0, 12.0), p(9.0, 24.0));
    sk.add_line_between(a, b).unwrap();
    sk.add_line_between(c, d).unwrap();
    sk.add_line_between(d, a).unwrap();
    sk.add_interp_spline(vec![b, m1, m2, c]).unwrap();
    let r = sk.regions();
    let pr = ProfileRef::of(&r[0], r[0].interior_point());
    part.add_revolve(k, RevolveFeature::new(vec![pr], AxisRef::Origin(1)))
        .unwrap();
    // Every face: the rays from above meet the wall first.
    let mut faces: Vec<String> = part
        .body
        .faces()
        .filter_map(|(_, f)| f.name.clone())
        .collect();
    faces.dedup();
    let wp = part
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: 40.0,
        })))
        .unwrap();
    let placement = SketchPlacement {
        plane: PlaneRef::Work(wp),
        ..Default::default()
    };
    let i = part.create_sketch(placement, &o).unwrap();
    let sk = &mut part.sketches[i].sketch;
    let c = sk.add_fixed_point(Point2::new(0.0, 18.0));
    sk.add_circle_at(c, 7.0).unwrap();
    sk.add_line(Point2::new(-8.0, 4.0), Point2::new(8.0, 32.0));
    let def = CurveDef::Project {
        faces,
        sketches: vec![part.sketches[i].id.clone()],
        how: ProjectHow::Along([0.0, 0.0, 1.0]),
    };
    let vars = |_: &str| None;
    let inp = Inputs {
        body: &part.body,
        works: &part.work,
        sketches: &part.sketches,
        vars: &vars,
        exact: &part.exact_bodies.0,
    };
    let mut got = 0;
    let ms = median_ms(3, || {
        got = pieces(&def, &inp, 24).unwrap().len();
    });
    assert!(got >= 2, "the circle and the line");
    let mut rows = Rows::default();
    rows.push((
        "project to surface (spline wall)",
        BUDGET_PROJECT_TO_SURFACE,
        ms,
    ));
    assert!(
        within(ms, BUDGET_PROJECT_TO_SURFACE),
        "project to surface: {ms:.0} ms > {BUDGET_PROJECT_TO_SURFACE:.0} ms"
    );
}
