//! Disc Cam, Linear Cam and Cylindrical Cam (spec 6.2-design-calculators
//! §3.9): the generators' pages (rule 15: Inventor's Design and Calculation
//! tabs in our layout, the motion diagram as up to six segments of rows),
//! the panel's values read into a cam ([`crate::design::cam`]) and its
//! calculation, and OK: the cam and its follower built on a worker, placed
//! (the picked shaft and start plane, else the assembly's origin), the cam
//! seated so it turns (a linear cam: slides), the follower held on its slide
//! and tied to the cam by a Transitional motion link. Checks only warn.

use super::part_planned::{Page, PartDialog, Planned, Row};
use crate::command::flow::PickKind;
use crate::design::cam::{
    self, CamLoad, CamPoint, CylindricalCam, DiscCam, Follower, Law, LinearCam, Motion, Segment,
};
use crate::design::cam_model::FollowerShape;
use crate::design::explain_cams as ec;
use crate::design::record::{ResultRow, Status};
use crate::kernel::{Transform3, Vector3};

use Row::{Combo, Head, Num, Sel};

const PLANE: &[PickKind] = &[PickKind::PlanarFace, PickKind::Plane];
const CYLINDER: &[PickKind] = &[PickKind::Face];

/// The followers in the panel's order.
pub(super) const FOLLOWERS: &[&str] = &["Roller", "Flat", "Knife Edge"];
/// The most segments of a motion diagram.
pub(super) const SEGMENTS: usize = 6;

/// The rows of segment k (motion, span, lift) with their defaults.
macro_rules! seg {
    ($k:literal, $span:literal, $law:expr, $deg:expr, $lift:expr, $unit:expr) => {
        [
            Combo(concat!("Segment ", $k, " Motion"), cam::LAW_NAMES, $law),
            Num(concat!("Segment ", $k, " ", $span), $deg, $unit),
            Num(concat!("Segment ", $k, " Lift"), $lift, " mm"),
        ]
    };
}

/// Turning cams' default motion: rise, dwell, return, dwell (cycloidal).
const TURN_SEGMENTS: [[Row; 3]; SEGMENTS] = [
    seg!("1", "Angle", 3, 120.0, 20.0, "°"),
    seg!("2", "Angle", 0, 60.0, 0.0, "°"),
    seg!("3", "Angle", 3, 120.0, -20.0, "°"),
    seg!("4", "Angle", 0, 60.0, 0.0, "°"),
    seg!("5", "Angle", 0, 30.0, 0.0, "°"),
    seg!("6", "Angle", 0, 30.0, 0.0, "°"),
];

/// A linear cam's default motion: dwell, rise, dwell, return (mm of travel).
const LINEAR_SEGMENTS: [[Row; 3]; SEGMENTS] = [
    seg!("1", "Length", 0, 20.0, 0.0, " mm"),
    seg!("2", "Length", 3, 80.0, 15.0, " mm"),
    seg!("3", "Length", 0, 20.0, 0.0, " mm"),
    seg!("4", "Length", 3, 60.0, -15.0, " mm"),
    seg!("5", "Length", 0, 20.0, 0.0, " mm"),
    seg!("6", "Length", 0, 20.0, 0.0, " mm"),
];

macro_rules! flat {
    ($s:expr) => {
        [
            $s[0][0], $s[0][1], $s[0][2], $s[1][0], $s[1][1], $s[1][2], $s[2][0], $s[2][1],
            $s[2][2], $s[3][0], $s[3][1], $s[3][2], $s[4][0], $s[4][1], $s[4][2], $s[5][0],
            $s[5][1], $s[5][2],
        ]
    };
}

const TURN_ROWS: [Row; 18] = flat!(TURN_SEGMENTS);
const LINEAR_ROWS: [Row; 18] = flat!(LINEAR_SEGMENTS);

const DISC_DESIGN: &[Row] = &{
    let s = TURN_ROWS;
    [
        Sel(
            "cyl",
            "Cylindrical Face",
            "select the cam's shaft: a cylindrical face or axis (optional)",
            CYLINDER,
        ),
        Sel(
            "start",
            "Start Plane",
            "select the start plane (optional)",
            PLANE,
        ),
        Head("Cam"),
        Num("Base Radius", 30.0, " mm"),
        Num("Cam Width", 12.0, " mm"),
        Num("Bore", 20.0, " mm"),
        Head("Follower"),
        Combo("Follower Type", FOLLOWERS, 0),
        Num("Roller Radius", 8.0, " mm"),
        Num("Follower Offset", 0.0, " mm"),
        Num("Face Width", 50.0, " mm"),
        Num("Follower Length", 40.0, " mm"),
        Head("Motion"),
        Num("Number of Segments", 4.0, ""),
        s[0],
        s[1],
        s[2],
        s[3],
        s[4],
        s[5],
        s[6],
        s[7],
        s[8],
        s[9],
        s[10],
        s[11],
        s[12],
        s[13],
        s[14],
        s[15],
        s[16],
        s[17],
    ]
};

const LINEAR_DESIGN: &[Row] = &{
    let s = LINEAR_ROWS;
    [
        Sel(
            "start",
            "Start Plane",
            "select the plane the cam slides on (optional: the assembly's XY plane)",
            PLANE,
        ),
        Head("Cam"),
        Num("Base Height", 20.0, " mm"),
        Num("Cam Width", 12.0, " mm"),
        Head("Follower"),
        Combo("Follower Type", FOLLOWERS, 0),
        Num("Roller Radius", 8.0, " mm"),
        Num("Face Width", 50.0, " mm"),
        Num("Follower Length", 40.0, " mm"),
        Head("Motion"),
        Num("Number of Segments", 4.0, ""),
        s[0],
        s[1],
        s[2],
        s[3],
        s[4],
        s[5],
        s[6],
        s[7],
        s[8],
        s[9],
        s[10],
        s[11],
        s[12],
        s[13],
        s[14],
        s[15],
        s[16],
        s[17],
    ]
};

const CYL_DESIGN: &[Row] = &{
    let s = TURN_ROWS;
    [
        Sel(
            "cyl",
            "Cylindrical Face",
            "select the cam's shaft: a cylindrical face or axis (optional)",
            CYLINDER,
        ),
        Sel(
            "start",
            "Start Plane",
            "select the start plane (optional)",
            PLANE,
        ),
        Head("Cylinder"),
        Num("Cylinder Radius", 45.0, " mm"),
        Num("Cylinder Length", 80.0, " mm"),
        Num("Bore", 20.0, " mm"),
        Head("Groove"),
        Num("Groove Depth", 8.0, " mm"),
        Num("Roller Radius", 6.0, " mm"),
        Num("Groove Start", 30.0, " mm"),
        Head("Motion"),
        Num("Number of Segments", 4.0, ""),
        s[0],
        s[1],
        s[2],
        s[3],
        s[4],
        s[5],
        s[6],
        s[7],
        s[8],
        s[9],
        s[10],
        s[11],
        s[12],
        s[13],
        s[14],
        s[15],
        s[16],
        s[17],
    ]
};

const TURN_CALC: &[Row] = &[
    Num("Speed (rpm)", 60.0, " rpm"),
    Num("Follower Mass (kg)", 0.5, " kg"),
    Num("Spring Rate (N/mm)", 2.0, " N/mm"),
    Num("Spring Preload (N)", 40.0, " N"),
    Num("Working Force (N)", 0.0, " N"),
    Num("Allowable Pressure Angle (°)", 30.0, "°"),
    Head("Material"),
    Num("Modulus of Elasticity (MPa)", 206_000.0, " MPa"),
    Num("Poisson's Ratio", 0.3, ""),
    Num("Allowable Contact Pressure (MPa)", 1000.0, " MPa"),
];

const LINEAR_CALC: &[Row] = &[
    Num("Cam Speed (mm/s)", 100.0, ""),
    Num("Follower Mass (kg)", 0.5, " kg"),
    Num("Spring Rate (N/mm)", 2.0, " N/mm"),
    Num("Spring Preload (N)", 40.0, " N"),
    Num("Working Force (N)", 0.0, " N"),
    Num("Allowable Pressure Angle (°)", 30.0, "°"),
    Head("Material"),
    Num("Modulus of Elasticity (MPa)", 206_000.0, " MPa"),
    Num("Poisson's Ratio", 0.3, ""),
    Num("Allowable Contact Pressure (MPa)", 1000.0, " MPa"),
];

const CYL_CALC: &[Row] = &[
    Num("Speed (rpm)", 60.0, " rpm"),
    Num("Follower Mass (kg)", 0.5, " kg"),
    Num("Working Force (N)", 50.0, " N"),
    Num("Allowable Pressure Angle (°)", 30.0, "°"),
    Head("Material"),
    Num("Modulus of Elasticity (MPa)", 206_000.0, " MPa"),
    Num("Poisson's Ratio", 0.3, ""),
    Num("Allowable Contact Pressure (MPa)", 1000.0, " MPa"),
];

/// Disc Cam's pages.
pub(super) const DISC_PAGES: &[Page] =
    &[Page("Design", DISC_DESIGN), Page("Calculation", TURN_CALC)];
/// Linear Cam's pages.
pub(super) const LINEAR_PAGES: &[Page] = &[
    Page("Design", LINEAR_DESIGN),
    Page("Calculation", LINEAR_CALC),
];
/// Cylindrical Cam's pages.
pub(super) const CYL_PAGES: &[Page] = &[Page("Design", CYL_DESIGN), Page("Calculation", CYL_CALC)];

/// Which cam a generator makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Which {
    /// Disc Cam.
    Disc,
    /// Linear Cam.
    Linear,
    /// Cylindrical Cam.
    Cylindrical,
}

/// The panel's values, read by label (tab 0 Design, 1 Calculation).
pub(super) trait Values {
    /// A number row (`None`: not a row of this panel).
    fn num(&self, tab: usize, label: &str) -> Option<f64>;
    /// A drop-down's index.
    fn index(&self, tab: usize, label: &str) -> usize;
}

impl Values for PartDialog {
    fn num(&self, tab: usize, label: &str) -> Option<f64> {
        PartDialog::num(self, tab, label)
    }
    fn index(&self, tab: usize, label: &str) -> usize {
        PartDialog::index(self, tab, label)
    }
}

/// Which cam panel `d` is (None: another command).
pub(super) fn which_of(d: &PartDialog) -> Option<Which> {
    use super::asm_planned::AsmPlanned as A;
    match d.kind {
        Planned::Asm(A::DiscCam) => Some(Which::Disc),
        Planned::Asm(A::LinearCam) => Some(Which::Linear),
        Planned::Asm(A::CylindricalCam) => Some(Which::Cylindrical),
        _ => None,
    }
}

/// The generator's id of `which`.
pub(super) fn generator(which: Which) -> &'static str {
    match which {
        Which::Disc => ec::DISC,
        Which::Linear => ec::LINEAR,
        Which::Cylindrical => ec::CYLINDRICAL,
    }
}

/// The segments in use (1 … 6).
pub(super) fn segment_count(v: &dyn Values) -> usize {
    v.num(0, "Number of Segments")
        .map_or(4, |n| n.round().clamp(1.0, SEGMENTS as f64) as usize)
}

/// The span row's word ("Angle" or "Length").
pub(super) fn span_word(which: Which) -> &'static str {
    if which == Which::Linear {
        "Length"
    } else {
        "Angle"
    }
}

/// The follower of the panel (a cylindrical cam's is its roller).
pub(super) fn follower_of(which: Which, v: &dyn Values) -> Follower {
    let r = v.num(0, "Roller Radius").unwrap_or(8.0);
    if which == Which::Cylindrical {
        return Follower::Roller { r };
    }
    match v.index(0, "Follower Type") {
        1 => Follower::Flat,
        2 => Follower::Knife,
        _ => Follower::Roller { r },
    }
}

/// The motion diagram of the panel (spans in radians, a linear cam's in mm).
pub(super) fn motion_of(which: Which, v: &dyn Values) -> Motion {
    let word = span_word(which);
    let segments = (1..=segment_count(v))
        .map(|k| {
            let span = v.num(0, &format!("Segment {k} {word}")).unwrap_or(0.0);
            Segment {
                law: Law::of(v.index(0, &format!("Segment {k} Motion"))),
                span: if which == Which::Linear {
                    span
                } else {
                    span.to_radians()
                },
                lift: v.num(0, &format!("Segment {k} Lift")).unwrap_or(0.0),
            }
        })
        .collect();
    Motion { segments }
}

/// A cam of any of the three kinds.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum AnyCam {
    /// A disc cam, its width and bore.
    Disc(DiscCam, f64, f64),
    /// A linear cam and its width.
    Linear(LinearCam, f64),
    /// A cylindrical cam and its bore.
    Cylindrical(CylindricalCam, f64),
}

impl AnyCam {
    /// The layout at `n` steps.
    pub(super) fn points(&self, n: usize) -> Vec<CamPoint> {
        match self {
            AnyCam::Disc(c, ..) => c.points(n),
            AnyCam::Linear(c, _) => c.points(n),
            AnyCam::Cylindrical(c, _) => (0..n)
                .map(|i| c.point_at(2.0 * std::f64::consts::PI * i as f64 / n as f64, c.mean()))
                .collect(),
        }
    }

    /// The motion.
    pub(super) fn motion(&self) -> &Motion {
        match self {
            AnyCam::Disc(c, ..) => &c.motion,
            AnyCam::Linear(c, _) => &c.motion,
            AnyCam::Cylindrical(c, _) => &c.motion,
        }
    }

    /// The follower.
    pub(super) fn follower(&self) -> Follower {
        match self {
            AnyCam::Disc(c, ..) => c.follower,
            AnyCam::Linear(c, _) => c.follower,
            AnyCam::Cylindrical(c, _) => Follower::Roller { r: c.roller },
        }
    }
}

/// The cam the panel describes, checked.
pub(super) fn cam_of(which: Which, v: &dyn Values) -> Result<AnyCam, String> {
    let motion = motion_of(which, v);
    let follower = follower_of(which, v);
    let n = |l: &str, d: f64| v.num(0, l).unwrap_or(d);
    let cam = match which {
        Which::Disc => {
            let c = DiscCam {
                base: n("Base Radius", 30.0),
                offset: if follower == Follower::Flat {
                    0.0
                } else {
                    n("Follower Offset", 0.0)
                },
                follower,
                motion,
            };
            c.validate()?;
            AnyCam::Disc(c, n("Cam Width", 12.0), n("Bore", 0.0).max(0.0))
        }
        Which::Linear => {
            let c = LinearCam {
                base: n("Base Height", 20.0),
                follower,
                motion,
            };
            c.validate()?;
            AnyCam::Linear(c, n("Cam Width", 12.0))
        }
        Which::Cylindrical => {
            let c = CylindricalCam {
                radius: n("Cylinder Radius", 45.0),
                depth: n("Groove Depth", 8.0),
                roller: n("Roller Radius", 6.0),
                start: n("Groove Start", 30.0),
                length: n("Cylinder Length", 80.0),
                motion,
            };
            c.validate()?;
            AnyCam::Cylindrical(c, n("Bore", 0.0).max(0.0))
        }
    };
    Ok(cam)
}

/// The follower's part shape of the panel.
pub(super) fn follower_shape(which: Which, v: &dyn Values, cam: &AnyCam) -> FollowerShape {
    let width = match cam {
        AnyCam::Disc(_, w, _) | AnyCam::Linear(_, w) => *w,
        AnyCam::Cylindrical(..) => 10.0,
    };
    let _ = which;
    FollowerShape {
        follower: cam.follower(),
        width,
        face: v.num(0, "Face Width").unwrap_or(50.0),
        stem: v.num(0, "Follower Length").unwrap_or(40.0).max(5.0),
    }
}

/// Rows hidden by the panel's other values (switching a mode updates the
/// rows at once): segments past the count, a roller's radius without a
/// roller, the offset of a flat face, a face's width without one.
pub(super) fn row_hidden(d: &PartDialog, ti: usize, label: &str) -> bool {
    let Some(which) = which_of(d) else {
        return false;
    };
    if ti != 0 {
        return false;
    }
    if let Some(rest) = label.strip_prefix("Segment ")
        && let Some(k) = rest.split(' ').next().and_then(|k| k.parse::<usize>().ok())
    {
        return k > segment_count(d);
    }
    if which == Which::Cylindrical {
        return false;
    }
    let f = d.index(0, "Follower Type");
    match label {
        "Roller Radius" => f != 0,
        "Follower Offset" => f == 1,
        "Face Width" => f != 1,
        _ => false,
    }
}

fn mm(v: f64) -> String {
    format!("{v:.2} mm")
}

fn deg(v: f64) -> String {
    format!("{:.1}°", v.to_degrees())
}

/// The calculation as result rows, its warnings, and the error that stopped
/// it.
pub(super) fn results(
    which: Which,
    v: &dyn Values,
) -> (Vec<ResultRow>, Vec<String>, Option<String>) {
    let cam = match cam_of(which, v) {
        Ok(c) => c,
        Err(e) => return (Vec::new(), Vec::new(), Some(e)),
    };
    let mut rows = Vec::new();
    let mut warn = Vec::new();
    let ok = |b: bool| if b { Status::Ok } else { Status::Fail };
    let (lo, hi) = cam.motion().range();
    rows.push(ResultRow::new("Stroke", mm(hi - lo)));
    let allowed = v
        .num(1, "Allowable Pressure Angle (°)")
        .unwrap_or(30.0)
        .to_radians();
    let n = 1440;
    let (checks, points) = match &cam {
        AnyCam::Disc(c, ..) => {
            rows.push(ResultRow::new("Prime Circle Radius", mm(c.prime())));
            let pts = c.points(n);
            let big = pts
                .iter()
                .map(|p| p.contact[0].hypot(p.contact[1]))
                .fold(0.0, f64::max);
            rows.push(ResultRow::new("Largest Radius", mm(big)));
            (c.checks(n), pts)
        }
        AnyCam::Linear(c, _) => (c.checks(n), c.points(n)),
        AnyCam::Cylindrical(c, _) => (c.checks(n), cam.points(n)),
    };
    let flat = cam.follower() == Follower::Flat;
    if !flat {
        let p = checks.max_pressure;
        let at = match which {
            Which::Linear => format!(" at {:.1} mm", p.1),
            _ => format!(" at {:.0}°", p.1.to_degrees()),
        };
        rows.push(
            ResultRow::new("Maximum Pressure Angle", format!("{}{at}", deg(p.0)))
                .formula("tan φ from the contact's normal")
                .status(ok(p.0 <= allowed)),
        );
        if p.0 > allowed {
            warn.push(format!(
                "the pressure angle reaches {} (allowed {}): a larger {} or a longer rise",
                deg(p.0),
                deg(allowed),
                match which {
                    Which::Disc => "base circle",
                    Which::Linear => "rise length",
                    Which::Cylindrical => "cylinder",
                }
            ));
        }
    }
    if let AnyCam::Cylindrical(c, _) = &cam {
        let f = c.pressure_at_floor();
        rows.push(ResultRow::new("Pressure Angle at Floor", deg(f)).status(ok(f <= allowed)));
    }
    let rho = checks.min_rho.0;
    rows.push(ResultRow::new(
        "Minimum Radius of Curvature",
        if rho.is_finite() {
            mm(rho)
        } else {
            "— (no convex piece)".into()
        },
    ));
    rows.push(
        ResultRow::new("Undercut", if checks.undercut { "Yes" } else { "No" })
            .status(ok(!checks.undercut)),
    );
    if checks.undercut {
        warn.push("the profile cuts itself (undercut): OK cannot build it".into());
    }
    if flat && let AnyCam::Disc(..) = &cam {
        let have = v.num(0, "Face Width").unwrap_or(0.0);
        rows.push(
            ResultRow::new("Face Width Needed", mm(checks.face_needed))
                .status(ok(checks.face_needed <= have)),
        );
        if checks.face_needed > have {
            warn.push(format!(
                "the flat face is {have:.1} mm wide, the contact needs {:.1} mm",
                checks.face_needed
            ));
        }
    }
    let shocks = cam.motion().shocks(which != Which::Linear);
    rows.push(
        ResultRow::new(
            "Shocks",
            if shocks.is_empty() {
                "None".to_owned()
            } else {
                shocks
                    .iter()
                    .map(|i| format!("start of segment {}", i + 1))
                    .collect::<Vec<_>>()
                    .join(", ")
            },
        )
        .status(if shocks.is_empty() {
            Status::Ok
        } else {
            Status::Warning
        }),
    );
    // Dynamics.
    let speed = match which {
        Which::Linear => v.num(1, "Cam Speed (mm/s)").unwrap_or(0.0),
        _ => cam::omega(v.num(1, "Speed (rpm)").unwrap_or(0.0)),
    };
    let load = CamLoad {
        speed,
        mass: v.num(1, "Follower Mass (kg)").unwrap_or(0.0),
        spring_rate: v.num(1, "Spring Rate (N/mm)").unwrap_or(0.0),
        preload: v.num(1, "Spring Preload (N)").unwrap_or(0.0),
        working: v.num(1, "Working Force (N)").unwrap_or(0.0),
        width: match &cam {
            AnyCam::Disc(_, w, _) | AnyCam::Linear(_, w) => *w,
            AnyCam::Cylindrical(c, _) => c.depth,
        },
        modulus: v.num(1, "Modulus of Elasticity (MPa)").unwrap_or(206_000.0),
        poisson: v.num(1, "Poisson's Ratio").unwrap_or(0.3),
    };
    let mut pts = points;
    if which == Which::Cylindrical {
        // The groove drives both ways: the force's sign tells the wall.
        for p in &mut pts {
            p.rho = f64::INFINITY;
        }
    }
    let dy = cam::dynamics(&pts, speed, &load, cam.follower().radius());
    rows.push(ResultRow::new(
        "Maximum Velocity",
        format!("{:.1} mm/s", dy.v_max),
    ));
    rows.push(ResultRow::new(
        "Maximum Acceleration",
        format!("{:.2} m/s²", dy.a_max / 1000.0),
    ));
    rows.push(ResultRow::new(
        "Maximum Normal Force",
        format!("{:.1} N", dy.normal_max.normal),
    ));
    if which != Which::Cylindrical {
        let fmin = dy.along_min.along;
        rows.push(
            ResultRow::new("Minimum Contact Force", format!("{fmin:.1} N")).status(ok(fmin > 0.0)),
        );
        if fmin <= 0.0 {
            warn.push(format!(
                "the follower leaves the cam near {}: a stiffer spring or more preload",
                match which {
                    Which::Linear => format!("{:.1} mm", dy.along_min.x),
                    _ => format!("{:.0}°", dy.along_min.x.to_degrees()),
                }
            ));
        }
    }
    rows.push(match which {
        Which::Linear => ResultRow::new(
            "Maximum Driving Force",
            format!("{:.1} N", dy.torque_max.torque.abs()),
        ),
        _ => ResultRow::new(
            "Maximum Torque",
            format!("{:.2} N·m", dy.torque_max.torque.abs() / 1000.0),
        ),
    });
    rows.push(ResultRow::new(
        "Maximum Power",
        format!("{:.1} W", dy.power_max),
    ));
    let pa = v
        .num(1, "Allowable Contact Pressure (MPa)")
        .unwrap_or(1000.0);
    rows.push(
        ResultRow::new(
            "Maximum Contact Pressure",
            format!("{:.0} MPa", dy.pressure_max.pressure),
        )
        .formula(format!(
            "p = √(w′·E′ / (2π R)) at N = {:.1} N",
            dy.pressure_max.normal
        ))
        .status(ok(dy.pressure_max.pressure <= pa)),
    );
    if dy.pressure_max.pressure > pa {
        warn.push(format!(
            "the contact pressure {:.0} MPa exceeds {pa:.0} MPa",
            dy.pressure_max.pressure
        ));
    }
    (rows, warn, None)
}

/// The cam's results as the generator window's lines.
pub(super) fn lines_of(d: &PartDialog) -> Option<super::gear_key::Lines> {
    let which = which_of(d)?;
    let (rows, warnings, error) = results(which, d);
    Some(super::gear_key::Lines {
        rows,
        warnings,
        error,
        note: crate::design::explain::method(generator(which)),
    })
}

/// Where the follower stands in the cam's coordinates at the start (turn
/// 0; a linear cam: the middle of the first segment): its origin and turn.
/// A cylindrical cam's follower is a radial pin above the groove's floor
/// on the cam's +X, moving along the cam's Z.
pub(super) fn follower_place(cam: &AnyCam) -> Transform3 {
    match cam {
        AnyCam::Disc(c, ..) => {
            let p = c.point(0.0).pitch;
            Transform3::new(Vector3::new(p[0], p[1], 0.0), Vector3::zeros())
        }
        AnyCam::Linear(c, _) => {
            let x = c.motion.segments.first().map_or(0.0, |s| s.span / 2.0);
            let p = c.point(x).pitch;
            Transform3::new(Vector3::new(p[0], p[1], 0.0), Vector3::zeros())
        }
        AnyCam::Cylindrical(c, _) => {
            let z = c.start + c.motion.at(0.0, true).s;
            let r = c.radius - c.depth + 0.5;
            // Columns: x = cam Y, y = cam Z, z = cam X.
            let m = nalgebra::Matrix3::new(0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0);
            let rot = nalgebra::Rotation3::from_matrix_unchecked(m);
            Transform3::from_parts(
                nalgebra::Translation3::new(r, 0.0, z),
                nalgebra::UnitQuaternion::from_rotation_matrix(&rot),
            )
        }
    }
}

/// Builds the cam's and the follower's parts (regenerated).
pub(super) fn build_parts(
    cam: &AnyCam,
    shape: &FollowerShape,
) -> Result<Vec<crate::part::PartDocument>, String> {
    use crate::design::cam_model as cm;
    let cam_part = match cam {
        AnyCam::Disc(c, w, b) => cm::disc_cam_part(c, *w, *b)?,
        AnyCam::Linear(c, w) => cm::linear_cam_part(c, *w)?,
        AnyCam::Cylindrical(c, b) => cm::cylindrical_cam_part(c, *b)?,
    };
    let follower = match cam {
        AnyCam::Cylindrical(c, _) => cm::pin_follower_part(c.roller, c.depth + 20.0)?,
        _ => cm::follower_part(shape)?,
    };
    Ok(vec![
        super::background::regenerated(cam_part)?,
        super::background::regenerated(follower)?,
    ])
}

impl super::CadCraftApp {
    /// Where the cam stands: on the picked shaft and start plane (its Z
    /// along the axis), else the assembly's origin; a linear cam on the
    /// picked plane, sliding along its X.
    pub(super) fn cam_frame(&self, d: &PartDialog) -> Result<(Transform3, Option<f64>), String> {
        match which_of(d) {
            Some(Which::Linear) => self.axis_placement(d, "", "start", false),
            _ => self.axis_placement(d, "cyl", "start", false),
        }
    }

    /// OK of the cam generators: the cam and its follower built on a worker
    /// (`generator_job`), then placed and tied (`assembly::cam_drive`).
    /// Strength checks only warn; an undercut profile cannot be built (the
    /// builder says so). Returns false: the job finishes the OK.
    pub(super) fn cam_ok(&mut self, d: &PartDialog) -> bool {
        let Some(which) = which_of(d) else {
            return false;
        };
        let title = d.kind.title();
        let r = (|| -> Result<(), String> {
            let cam = cam_of(which, d)?;
            let shape = follower_shape(which, d, &cam);
            let (frame, _) = self.cam_frame(d)?;
            let values = d.values();
            let command = generator(which);
            let build = cam.clone();
            self.generator_job(
                title,
                d,
                move || {
                    let mut out = build_parts(&build, &shape)?;
                    for (i, part) in out.iter_mut().enumerate() {
                        part.element = Some(crate::design::Element {
                            command: command.into(),
                            index: i,
                            values: values.clone(),
                            ..Default::default()
                        });
                    }
                    Ok(out)
                },
                move |app, d, mut parts| {
                    if !d.element_edit.is_empty() {
                        // Edit: the parts of the set replaced in place.
                        let mut trial = app.project.clone();
                        for &(_, doc) in &d.element_edit {
                            let index = match trial.document(doc).map(|x| &x.data) {
                                Some(crate::document::DocumentData::Part(p)) => {
                                    p.element.as_ref().map_or(0, |e| e.index)
                                }
                                _ => continue,
                            };
                            if let (Some(x), Some(new)) =
                                (trial.document_mut(doc), parts.get(index))
                            {
                                x.data = crate::document::DocumentData::Part(new.clone());
                            }
                        }
                        app.history.break_coalescing();
                        app.checkpoint(d.kind.title());
                        app.project = trial;
                        app.history.break_coalescing();
                        app.asm_solve(None);
                        app.scene_dirty = true;
                        return Ok(format!("{}: cam and follower changed", d.kind.title()));
                    }
                    let follower = parts.pop().ok_or("the follower was not built")?;
                    let cam_part = parts.pop().ok_or("the cam was not built")?;
                    let asm_id = app.part_id;
                    let mut trial = app.project.clone();
                    let names = match which {
                        Which::Disc => "Disc Cam",
                        Which::Linear => "Linear Cam",
                        Which::Cylindrical => "Cylindrical Cam",
                    };
                    let axis = d.ref_of("cyl").cloned();
                    let start = d.ref_of("start").cloned();
                    let placed = crate::assembly::cam_drive::place(
                        &mut trial,
                        asm_id,
                        crate::assembly::cam_drive::Setup {
                            frame,
                            follower_at: follower_place(&cam),
                            turns: which != Which::Linear,
                            axis: if which == Which::Linear { None } else { axis },
                            start,
                        },
                        cam_part,
                        follower,
                        (names, "Cam Follower"),
                    )?;
                    app.history.break_coalescing();
                    app.checkpoint(d.kind.title());
                    app.project = trial;
                    app.history.break_coalescing();
                    app.asm_solve(None);
                    app.asm.sel = vec![placed.cam, placed.follower];
                    app.asm.sub.clear();
                    app.scene_dirty = true;
                    let mut text = format!(
                        "{}: cam and follower placed, the follower linked to the cam",
                        d.kind.title()
                    );
                    let (_, warn, _) = results(which, d);
                    if let Some(w) = warn.first() {
                        text.push_str(&format!(" (Warning: {w})"));
                    }
                    Ok(text)
                },
            );
            Ok(())
        })();
        if let Err(e) = r {
            self.file_status = Some(Err(format!("{title}: {e}")));
        }
        false
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::collections::HashMap;

    /// The pages' defaults as values, with overrides.
    pub(in crate::gui) struct Panel {
        pub nums: HashMap<(usize, String), f64>,
        pub idx: HashMap<(usize, String), usize>,
    }

    impl Panel {
        pub fn of(pages: &[Page]) -> Self {
            let mut p = Panel {
                nums: HashMap::new(),
                idx: HashMap::new(),
            };
            for (t, page) in pages.iter().enumerate() {
                for r in page.1 {
                    match *r {
                        Num(l, d, _) => {
                            p.nums.insert((t, l.to_owned()), d);
                        }
                        Combo(l, _, d) => {
                            p.idx.insert((t, l.to_owned()), d);
                        }
                        _ => {}
                    }
                }
            }
            p
        }
    }

    impl Values for Panel {
        fn num(&self, tab: usize, label: &str) -> Option<f64> {
            self.nums.get(&(tab, label.to_owned())).copied()
        }
        fn index(&self, tab: usize, label: &str) -> usize {
            self.idx.get(&(tab, label.to_owned())).copied().unwrap_or(0)
        }
    }

    /// Every generator works from its defaults alone (no picks), passes
    /// its checks, and builds its parts.
    #[test]
    fn defaults_make_a_cam() {
        for (which, pages) in [
            (Which::Disc, DISC_PAGES),
            (Which::Linear, LINEAR_PAGES),
            (Which::Cylindrical, CYL_PAGES),
        ] {
            let p = Panel::of(pages);
            let cam = cam_of(which, &p).unwrap();
            let (rows, warn, err) = results(which, &p);
            assert!(err.is_none(), "{which:?}: {err:?}");
            assert!(warn.is_empty(), "{which:?}: {warn:?}");
            assert!(
                rows.iter().all(|r| r.status != Status::Fail),
                "{which:?}: {rows:?}"
            );
            for r in &rows {
                assert!(
                    crate::design::explain::result(generator(which), &r.label).is_some(),
                    "{which:?}: no explanation of {}",
                    r.label
                );
            }
            let shape = follower_shape(which, &p, &cam);
            let parts = build_parts(&cam, &shape).unwrap();
            assert_eq!(parts.len(), 2);
        }
    }

    /// The flat follower's rows; a mode switch hides and shows rows; a
    /// fast rise warns but still has results.
    #[test]
    fn modes_and_warnings() {
        let mut p = Panel::of(DISC_PAGES);
        p.idx.insert((0, "Follower Type".into()), 1);
        let cam = cam_of(Which::Disc, &p).unwrap();
        assert_eq!(cam.follower(), Follower::Flat);
        p.idx.insert((0, "Follower Type".into()), 0);
        p.nums.insert((0, "Segment 1 Angle".into()), 40.0);
        p.nums.insert((0, "Segment 2 Angle".into()), 140.0);
        let (rows, warn, err) = results(Which::Disc, &p);
        assert!(err.is_none());
        assert!(!warn.is_empty(), "{rows:?}");
        // Segments that do not make 360° are an error the panel shows.
        p.nums.insert((0, "Segment 2 Angle".into()), 100.0);
        assert!(results(Which::Disc, &p).2.is_some());
    }
}
