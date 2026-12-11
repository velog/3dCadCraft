//! V-Belts, Synchronous Belts and Roller Chains (spec
//! 6.2-design-calculators §3.8): the generators' pages (rule 15, Inventor's
//! Design and Calculation tabs in our layout: two pulleys and an optional
//! idler as rows), and the panel's values read into a drive
//! ([`crate::design::belt_model::Drive`]) and its calculation. The drive is
//! generated without any pick (the assembly's XY plane, pulley 1 at the
//! origin, pulley 2 on +X at the centre distance); picks only propose
//! values.

use super::part_planned::{Page, Row};
use crate::command::flow::PickKind;
use crate::design::belt::{self, Path, SyncLoad, VBeltLoad};
use crate::design::belt_model::{Drive, DriveKind, Member};
use crate::design::chain::{self, ChainLoad, LinkRule};

use Row::{Check, Combo, Head, Note, Num, Sel};

const PLANE: &[PickKind] = &[PickKind::PlanarFace, PickKind::Plane];
/// A shaft: its cylinder, a circular edge or an axis.
const CYLINDER: &[PickKind] = &[PickKind::Face, PickKind::Edge, PickKind::Axis];

/// V-belt sections in the panel's order (narrow first).
pub(super) const V_BELTS: &[&str] = &["SPZ", "SPA", "SPB", "SPC", "Z", "A", "B", "C", "D", "E"];
/// Synchronous profiles in the panel's order.
pub(super) const SYNC_BELTS: &[&str] = &["3M", "5M", "8M", "14M", "MXL", "XL", "L", "H", "XH"];
/// Chains in the panel's order.
pub(super) const CHAINS: &[&str] = &[
    "06B", "08B", "10B", "12B", "16B", "20B", "24B", "08A", "10A", "12A", "16A", "20A", "24A",
];
const LOAD: &[&str] = &[
    "Torque from power and speed",
    "Power from torque and speed",
    "Speed from power and torque",
];
const BELT_AS: &[&str] = &["Solid", "Sketch"];

/// The rows every drive shares on its Design tab after the belt's own.
macro_rules! drive_rows {
    ($size1:expr, $size2:expr, $unit:expr) => {
        [
            Head("Pulley 1 (driver)"),
            Sel(
                "pulley1",
                "Pulley 1",
                "select the driving pulley's shaft (a cylindrical face, circular edge or axis; optional)",
                CYLINDER,
            ),
            Num($size1, 0.0, $unit),
            Num("Bore 1", 20.0, " mm"),
            Head("Pulley 2"),
            Sel(
                "pulley2",
                "Pulley 2",
                "select the second pulley's shaft (a cylindrical face, circular edge or axis; optional)",
                CYLINDER,
            ),
            Num($size2, 0.0, $unit),
            Num("Bore 2", 25.0, " mm"),
            Num("Center Distance", 400.0, " mm"),
            Head("Idler"),
            Check("Idler", false),
            Check("On the Back", true),
            Num("Idler Diameter", 50.0, " mm"),
            Num("Idler Position", 200.0, " mm"),
            Num("Idler Deflection", 10.0, " mm"),
        ]
    };
}

const V_DESIGN: &[Row] = &{
    let d = drive_rows!("Datum Diameter 1", "Datum Diameter 2", " mm");
    [
        Sel(
            "plane",
            "Belt Mid Plane",
            "select the plane the belt runs in (optional: the assembly's XY plane)",
            PLANE,
        ),
        Num("Mid Plane Offset", 0.0, " mm"),
        Combo("Belt", V_BELTS, 1),
        Num("Number of Belts", 2.0, ""),
        Num("Datum Length", 0.0, " mm"),
        d[0],
        d[1],
        d[2],
        d[3],
        d[4],
        d[5],
        d[6],
        d[7],
        d[8],
        d[9],
        d[10],
        d[11],
        d[12],
        d[13],
        d[14],
        Head("More"),
        Check("Lock Belt Length", false),
        Combo("Create Belt as", BELT_AS, 0),
    ]
};

const SYNC_DESIGN: &[Row] = &{
    let d = drive_rows!("Number of Teeth 1", "Number of Teeth 2", "");
    [
        Sel(
            "plane",
            "Belt Mid Plane",
            "select the plane the belt runs in (optional: the assembly's XY plane)",
            PLANE,
        ),
        Num("Mid Plane Offset", 0.0, " mm"),
        Combo("Belt", SYNC_BELTS, 1),
        Num("Belt Width", 15.0, " mm"),
        Num("Belt Teeth", 0.0, ""),
        d[0],
        d[1],
        d[2],
        d[3],
        d[4],
        d[5],
        d[6],
        d[7],
        d[8],
        d[9],
        d[10],
        d[11],
        d[12],
        d[13],
        d[14],
        Head("More"),
        Check("Lock Belt Length", false),
        Combo("Create Belt as", BELT_AS, 0),
    ]
};

const CHAIN_DESIGN: &[Row] = &{
    let d = drive_rows!("Number of Teeth 1", "Number of Teeth 2", "");
    [
        Sel(
            "plane",
            "Chain Mid Plane",
            "select the plane the chain runs in (optional: the assembly's XY plane)",
            PLANE,
        ),
        Num("Mid Plane Offset", 0.0, " mm"),
        Combo("Chain", CHAINS, 1),
        Combo("Number of Chain Strands", &["1", "2", "3"], 0),
        Combo("Chain Links", &["Even Only", "Odd or Even", "Custom"], 0),
        Num("Number of Chain Links", 0.0, ""),
        d[0],
        d[1],
        d[2],
        d[3],
        d[4],
        d[5],
        d[6],
        d[7],
        d[8],
        d[9],
        d[10],
        d[11],
        d[12],
        d[13],
        d[14],
        Head("More"),
        Combo("Insert Chain as", BELT_AS, 0),
    ]
};

const V_CALC: &[Row] = &[
    Combo(
        "Type of Calculation",
        &["Strength Check", "Design Number of Belts"],
        0,
    ),
    Combo("Type of Load Calculation", LOAD, 0),
    Num("Power (kW)", 5.5, " kW"),
    Num("Speed (rpm)", 1450.0, " rpm"),
    Num("Torque (N·m)", 36.2, " N·m"),
    Num("Service Factor", 1.2, ""),
    Num("Friction Coefficient", 0.25, ""),
    Head("Belt Properties"),
    Check("Custom Belt Properties", false),
    Num("Allowed Tension per Belt (N)", 650.0, " N"),
    Num("Mass per Metre (kg/m)", 0.12, " kg/m"),
    Note("Without Custom: typical values of the section; type the belt maker's."),
];

const SYNC_CALC: &[Row] = &[
    Combo(
        "Type of Calculation",
        &["Strength Check", "Design Belt Width"],
        0,
    ),
    Combo("Type of Load Calculation", LOAD, 0),
    Num("Power (kW)", 0.25, " kW"),
    Num("Speed (rpm)", 1500.0, " rpm"),
    Num("Torque (N·m)", 3.18, " N·m"),
    Num("Service Factor", 1.4, ""),
    Num("Tension Factor", 1.2, ""),
    Head("Belt Properties"),
    Check("Custom Belt Properties", false),
    Num("Allowed Pull per Width (N/mm)", 10.0, " N/mm"),
    Num("Mass per Metre and Width (kg/(m·mm))", 0.004, ""),
    Note("Without Custom: typical values of the profile; type the belt maker's."),
];

const CHAIN_CALC: &[Row] = &[
    Combo("Type of Load Calculation", LOAD, 0),
    Num("Power (kW)", 0.75, " kW"),
    Num("Speed (rpm)", 700.0, " rpm"),
    Num("Torque (N·m)", 10.23, " N·m"),
    Num("Efficiency", 0.98, ""),
    Num("Service Factor", 1.3, ""),
    Num("Required Service Life (h)", 15000.0, " h"),
    Num("Maximum Chain Elongation", 0.02, ""),
    Combo("Environment", &["Clean", "Soiled"], 0),
    Combo(
        "Lubrication",
        &[
            "Recommended",
            "No Lubrication",
            "Manual",
            "Drip Feed",
            "Bath or Disc",
            "Forced Feed",
        ],
        0,
    ),
    Head("Chain Properties"),
    Check("Custom Chain Properties", false),
    Num("Tensile Strength (kN)", 18.0, " kN"),
    Num("Specific Mass (kg/m)", 0.7, " kg/m"),
    Head("Limits"),
    Num("Static Safety Factor (minimum)", 7.0, ""),
    Check("Limit Chain Bearing Area Pressure", true),
    Num("Permissible Pressure (MPa)", 6.9, " MPa"),
];

/// V-Belts' pages.
pub(super) const V_PAGES: &[Page] = &[Page("Design", V_DESIGN), Page("Calculation", V_CALC)];
/// Synchronous Belts' pages.
pub(super) const SYNC_PAGES: &[Page] =
    &[Page("Design", SYNC_DESIGN), Page("Calculation", SYNC_CALC)];
/// Roller Chains' pages.
pub(super) const CHAIN_PAGES: &[Page] = &[
    Page("Design", CHAIN_DESIGN),
    Page("Calculation", CHAIN_CALC),
];

/// Rows shown but without logic yet (rule 15: disabled, the spec row in
/// the tooltip).
pub(super) const ROWS_LATER: &[&str] = &[
    "Lock Belt Length",
    "Create Belt as",
    "Insert Chain as",
    "Required Service Life (h)",
    "Maximum Chain Elongation",
    "Environment",
    "Lubrication",
];

/// Which drive a generator makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Which {
    /// V-Belts.
    VBelt,
    /// Synchronous Belts.
    Sync,
    /// Roller Chains.
    Chain,
}

/// The panel's values, read by label (tab 0 Design, 1 Calculation).
pub(super) trait Values {
    /// A number row (`None`: empty or not a number).
    fn num(&self, tab: usize, label: &str) -> Option<f64>;
    /// A drop-down's index.
    fn index(&self, tab: usize, label: &str) -> usize;
    /// A check box.
    fn check(&self, tab: usize, label: &str) -> bool;
    /// Both pulleys sit on picked shafts: the centres stay where the picks
    /// put them and the belt takes the length they give.
    fn fixed_centres(&self) -> bool {
        false
    }
}

impl Values for super::part_planned::PartDialog {
    fn num(&self, tab: usize, label: &str) -> Option<f64> {
        super::part_planned::PartDialog::num(self, tab, label)
    }
    fn index(&self, tab: usize, label: &str) -> usize {
        super::part_planned::PartDialog::index(self, tab, label)
    }
    fn check(&self, tab: usize, label: &str) -> bool {
        super::part_planned::PartDialog::check(self, tab, label)
    }
    fn fixed_centres(&self) -> bool {
        self.ref_of("pulley1").is_some() && self.ref_of("pulley2").is_some()
    }
}

/// The default size of a pulley when its row is 0 (automatic): the
/// smallest that keeps a belt in its maker's limits, the second twice the
/// first, and in any case large enough round its bore (our proportion, no
/// source's: the pitch circle at least two bores and the rim's depth, room
/// for a hub inside the rim).
fn default_size(kind: &DriveKind, second: bool, bore: f64) -> f64 {
    let f = if second { 2.0 } else { 1.0 };
    let bore = bore.max(0.0);
    match kind {
        DriveKind::VBelt { section, .. } => {
            let need = 2.0 * bore + 2.0 * (section.below + 5.0);
            let d = (section.min_diameter * 1.25 * f).round();
            if d >= need {
                d
            } else {
                (need / 5.0).ceil() * 5.0
            }
        }
        DriveKind::Sync { profile, .. } => {
            let z = (f64::from(profile.min_teeth.max(18)) * f).round();
            let need = 2.0 * bore + 2.0 * profile.thickness + 10.0;
            z.max((need * std::f64::consts::PI / profile.pitch).ceil())
        }
        DriveKind::Chain { size, .. } => {
            let z = 19.0 * f;
            let need = 2.0 * bore + 2.0 * size.roller;
            if size.pitch / need >= 1.0 {
                return z;
            }
            z.max((std::f64::consts::PI / (size.pitch / need).asin()).ceil())
        }
    }
}

/// The rows of the two pulleys' sizes.
pub(super) fn size_rows(which: Which) -> (&'static str, &'static str) {
    match which {
        Which::VBelt => ("Datum Diameter 1", "Datum Diameter 2"),
        _ => ("Number of Teeth 1", "Number of Teeth 2"),
    }
}

/// The row of the belt's length (datum length, teeth or links).
pub(super) fn length_row(which: Which) -> &'static str {
    match which {
        Which::VBelt => "Datum Length",
        Which::Sync => "Belt Teeth",
        Which::Chain => "Number of Chain Links",
    }
}

/// The drive the panel describes, in the drive's plane (pulley 1 at the
/// origin, pulley 2 on +X at the centre distance, the idler where its X / Y
/// say), and the warnings that never block OK.
pub(super) fn drive_of(which: Which, v: &dyn Values) -> Result<(Drive, Vec<String>), String> {
    let mut warn = Vec::new();
    let kind = match which {
        Which::VBelt => {
            let name = V_BELTS[v.index(0, "Belt").min(V_BELTS.len() - 1)];
            let section = belt::v_section(name).ok_or("unknown belt")?;
            let belts = v.num(0, "Number of Belts").unwrap_or(1.0).round().max(1.0) as usize;
            DriveKind::VBelt { section, belts }
        }
        Which::Sync => {
            let name = SYNC_BELTS[v.index(0, "Belt").min(SYNC_BELTS.len() - 1)];
            let profile = belt::sync_profile(name).ok_or("unknown belt")?;
            let width = v.num(0, "Belt Width").unwrap_or(profile.widths[0]);
            if !profile.widths.iter().any(|w| (w - width).abs() < 1e-6) {
                warn.push(format!(
                    "{width} mm is no standard {} width ({:?} mm)",
                    profile.name, profile.widths
                ));
            }
            DriveKind::Sync { profile, width }
        }
        Which::Chain => {
            let name = CHAINS[v.index(0, "Chain").min(CHAINS.len() - 1)];
            let size = chain::chain(name).ok_or("unknown chain")?;
            let strands = v.index(0, "Number of Chain Strands") as u32 + 1;
            DriveKind::Chain { size, strands }
        }
    };
    let bore = |l: &str| v.num(0, l).unwrap_or(0.0).max(0.0);
    let size = |label: &str, second: bool, b: &str| {
        v.num(0, label)
            .filter(|s| *s > 0.0)
            .unwrap_or_else(|| default_size(&kind, second, bore(b)))
    };
    let (l1, l2) = size_rows(which);
    let s1 = size(l1, false, "Bore 1");
    // Pulley 2 on automatic keeps the ratio 2 to pulley 1, however large a
    // bore made pulley 1.
    let s2 = v
        .num(0, l2)
        .filter(|s| *s > 0.0)
        .unwrap_or_else(|| default_size(&kind, true, bore("Bore 2")).max(2.0 * s1));
    let c = v.num(0, "Center Distance").unwrap_or(400.0);
    if !crate::design::belt::positive(c) {
        return Err("the centre distance must be positive".into());
    }
    let mut members = vec![
        Member {
            center: [0.0, 0.0],
            size: s1,
            flat: false,
            back: false,
            bore: bore("Bore 1"),
        },
        Member {
            center: [c, 0.0],
            size: s2,
            flat: false,
            back: false,
            bore: bore("Bore 2"),
        },
    ];
    if v.check(0, "Idler") {
        let back = v.check(0, "On the Back");
        let mut idler = Member {
            center: [0.0, 0.0],
            size: v.num(0, "Idler Diameter").unwrap_or(50.0),
            flat: true,
            back,
            bore: 0.0,
        };
        // The idler presses the upper span from outside (on the back), or
        // the lower span from inside, `deflection` past its straight line,
        // `position` along the line of centres.
        let two = Drive {
            kind,
            members: members.clone(),
        };
        let p2 = two.path()?;
        let span = p2.spans[if back { 1 } else { 0 }];
        let x = v.num(0, "Idler Position").unwrap_or(c / 2.0);
        let dx = span.to[0] - span.from[0];
        let t = if dx.abs() > 1e-9 {
            ((x - span.from[0]) / dx).clamp(0.05, 0.95)
        } else {
            0.5
        };
        let on = [
            span.from[0] + t * dx,
            span.from[1] + t * (span.to[1] - span.from[1]),
        ];
        let defl = v.num(0, "Idler Deflection").unwrap_or(10.0).max(0.0);
        let rp = Drive {
            kind,
            members: vec![idler],
        }
        .pitch_radius(0);
        let n = span.normal;
        let k = if back { rp - defl } else { defl - rp };
        idler.center = [on[0] + n[0] * k, on[1] + n[1] * k];
        if back {
            members.push(idler);
        } else {
            members.insert(1, idler);
        }
    }
    match kind {
        DriveKind::VBelt { section, .. } => {
            for m in &members {
                if !m.flat && m.size < section.min_diameter {
                    warn.push(format!(
                        "Ø{} is below the smallest {} pulley (Ø{})",
                        m.size, section.name, section.min_diameter
                    ));
                }
            }
        }
        DriveKind::Sync { profile, .. } => {
            for m in &members {
                if !m.flat && (m.size as u32) < profile.min_teeth {
                    warn.push(format!(
                        "{} teeth are fewer than a {} pulley should have ({})",
                        m.size, profile.name, profile.min_teeth
                    ));
                }
            }
        }
        DriveKind::Chain { .. } => {
            for m in &members {
                if !m.flat && m.size < 17.0 {
                    warn.push(format!(
                        "a sprocket of {} teeth runs rough (17 or more are best)",
                        m.size
                    ));
                }
            }
        }
    }
    Ok((Drive { kind, members }, warn))
}

/// The drive with its belt's length met: the standard length nearest to
/// the path's (or the one typed) reached by sliding pulley 2 along the line
/// of centres. Returns the drive, the length or links, and the path.
pub(super) fn sized(
    which: Which,
    v: &dyn Values,
) -> Result<(Drive, f64, Path, Vec<String>), String> {
    let (mut drive, mut warn) = drive_of(which, v)?;
    let path = drive.path()?;
    if v.fixed_centres() {
        // The shafts hold the centres: the belt takes the length they give,
        // and a length no belt has is said.
        let value = match drive.kind {
            DriveKind::VBelt { .. } => {
                let l = path.length();
                if let Some(n) = belt::nearest(&belt::r40(400.0, 12500.0), l)
                    && (n - l).abs() > 0.5
                {
                    warn.push(format!(
                        "the shafts give a datum length of {l:.1} mm, no standard length                          (nearest {n} mm): move a shaft or add an idler"
                    ));
                }
                l
            }
            DriveKind::Sync { profile, .. } => {
                let z = path.length() / profile.pitch;
                if (z - z.round()).abs() > 0.02 {
                    warn.push(format!(
                        "the shafts need a belt of {z:.2} teeth: move a shaft or add an idler"
                    ));
                }
                z.round()
            }
            DriveKind::Chain { size, .. } => {
                let n = chain::links(size, &path, &drive.teeth());
                if (n - n.round()).abs() > 0.02 {
                    warn.push(format!(
                        "the shafts need a chain of {n:.2} links: move a shaft or add an idler"
                    ));
                }
                n.round()
            }
        };
        return Ok((drive, value, path, warn));
    }
    let typed = match which {
        Which::VBelt => v.num(0, "Datum Length"),
        Which::Sync => v.num(0, "Belt Teeth"),
        Which::Chain if v.index(0, "Chain Links") == 2 => v.num(0, "Number of Chain Links"),
        Which::Chain => None,
    }
    .filter(|x| *x > 0.0);
    let target = match (which, drive.kind) {
        (Which::VBelt, _) => typed.unwrap_or_else(|| {
            belt::nearest(&belt::r40(400.0, 12500.0), path.length()).unwrap_or(path.length())
        }),
        (Which::Sync, DriveKind::Sync { profile, .. }) => {
            let teeth = typed.unwrap_or_else(|| (path.length() / profile.pitch).round());
            teeth * profile.pitch
        }
        (Which::Chain, DriveKind::Chain { size, .. }) => {
            let links = chain::links(size, &path, &drive.teeth());
            let rule = if v.index(0, "Chain Links") == 1 {
                LinkRule::OddOrEven
            } else {
                LinkRule::EvenOnly
            };
            let n = typed.unwrap_or_else(|| f64::from(chain::round_links(links, rule)));
            // The chain's length along the pitch circles for n links.
            path.length() + (n - links) * size.pitch
        }
        _ => path.length(),
    };
    let i = drive.members.iter().rposition(|m| !m.flat).unwrap_or(1);
    let ps = drive.pulleys();
    let s = belt::slide_to_length(&ps, i, [1.0, 0.0], target)?;
    drive.members[i].center[0] += s;
    let mut path = drive.path()?;
    if let DriveKind::Chain { size, .. } = drive.kind {
        // Links count the teeth wrapped, not the pitch circles' arcs: move
        // on until the links are whole.
        let want =
            (target - path.length()) / size.pitch + chain::links(size, &path, &drive.teeth());
        let want = want.round();
        for _ in 0..20 {
            let off = want - chain::links(size, &path, &drive.teeth());
            if off.abs() < 1e-9 {
                break;
            }
            let ps = drive.pulleys();
            let s = belt::slide_to_length(&ps, i, [1.0, 0.0], path.length() + off * size.pitch)?;
            drive.members[i].center[0] += s;
            path = drive.path()?;
        }
    }
    let value = match drive.kind {
        DriveKind::VBelt { .. } => path.length(),
        DriveKind::Sync { profile, .. } => (path.length() / profile.pitch).round(),
        DriveKind::Chain { size, .. } => chain::links(size, &path, &drive.teeth()).round(),
    };
    Ok((drive, value, path, warn))
}

/// One line of the results: label, value with its unit, and whether it
/// passes (`None`: no limit).
pub(super) type Line = (String, String, Option<bool>);

/// Power (W) and speed (rpm) from the Calculation tab's load rows.
fn load_of(v: &dyn Values) -> (f64, f64) {
    let p = v.num(1, "Power (kW)").unwrap_or(0.0) * 1000.0;
    let n = v.num(1, "Speed (rpm)").unwrap_or(0.0);
    let t = v.num(1, "Torque (N·m)").unwrap_or(0.0);
    let w = 2.0 * std::f64::consts::PI / 60.0;
    match v.index(1, "Type of Load Calculation") {
        1 => (t * n * w, n),
        2 if p > 0.0 && t > 0.0 => (p, p / (t * w)),
        _ => (p, n),
    }
}

fn row(lines: &mut Vec<Line>, label: &str, value: String, ok: Option<bool>) {
    lines.push((label.to_string(), value, ok));
}

/// The geometry and the calculation as result lines.
pub(super) fn results(which: Which, v: &dyn Values) -> Result<(Vec<Line>, Vec<String>), String> {
    let (drive, length, path, mut warn) = sized(which, v)?;
    let mut out = Vec::new();
    let (power, speed) = load_of(v);
    match drive.kind {
        DriveKind::VBelt { .. } => {
            row(&mut out, "Datum Length", format!("{length:.1} mm"), None);
        }
        DriveKind::Sync { profile, .. } => {
            row(
                &mut out,
                "Belt Length",
                format!("{:.1} mm ({length:.0} teeth)", length * profile.pitch),
                None,
            );
        }
        DriveKind::Chain { size, .. } => {
            row(
                &mut out,
                "Chain Length",
                format!("{:.1} mm ({length:.0} links)", length * size.pitch),
                None,
            );
        }
    }
    let n = drive.members.len();
    let two = drive.members.iter().rposition(|m| !m.flat).unwrap_or(n - 1);
    let (c1, c2) = (drive.members[0].center, drive.members[two].center);
    row(
        &mut out,
        "Center Distance",
        format!("{:.2} mm", (c2[0] - c1[0]).hypot(c2[1] - c1[1])),
        None,
    );
    for i in 0..n {
        let what = if drive.members[i].flat {
            "idler"
        } else if i == 0 {
            "pulley 1"
        } else {
            "pulley 2"
        };
        row(
            &mut out,
            &format!("Pitch Diameter ({what})"),
            format!("{:.2} mm", 2.0 * drive.pitch_radius(i)),
            None,
        );
        row(
            &mut out,
            &format!("Arc of Contact ({what})"),
            format!("{:.1}°", path.wrap(i).to_degrees()),
            Some(path.wrap(i) >= 120f64.to_radians() || drive.members[i].flat),
        );
    }
    row(
        &mut out,
        "Transmission Ratio",
        format!("{:.3}", 1.0 / drive.ratio(two).abs()),
        None,
    );
    if !(power > 0.0 && speed > 0.0) {
        warn.push("give the power and the speed to check the drive".into());
        return Ok((out, warn));
    }
    let custom = |label: &str| v.check(1, label);
    match drive.kind {
        DriveKind::VBelt { section, belts } => {
            let grooves: Vec<f64> = drive
                .members
                .iter()
                .map(|m| {
                    if m.flat {
                        0.0
                    } else {
                        section.groove_angle(m.size)
                    }
                })
                .collect();
            let (allowed, mass) = if custom("Custom Belt Properties") {
                (
                    v.num(1, "Allowed Tension per Belt (N)")
                        .unwrap_or(section.allowed),
                    v.num(1, "Mass per Metre (kg/m)").unwrap_or(section.mass),
                )
            } else {
                (section.allowed, section.mass)
            };
            let load = VBeltLoad {
                power,
                speed,
                service: v.num(1, "Service Factor").unwrap_or(1.0),
                mu: v.num(1, "Friction Coefficient").unwrap_or(0.25),
                allowed,
                mass,
                belts,
            };
            let r = belt::v_belt(&path, &grooves, &load)?;
            row(
                &mut out,
                "Belt Speed",
                format!("{:.2} m/s", r.velocity),
                Some(r.velocity <= 30.0),
            );
            row(&mut out, "Effective Pull", format!("{:.1} N", r.pull), None);
            row(
                &mut out,
                "Centrifugal Tension",
                format!("{:.1} N", r.centrifugal),
                None,
            );
            row(
                &mut out,
                "Pull per Belt",
                format!("{:.1} N", r.per_belt),
                None,
            );
            row(
                &mut out,
                "Tight Side Tension",
                format!("{:.1} N", r.tight),
                Some(r.tight <= allowed),
            );
            row(
                &mut out,
                "Slack Side Tension",
                format!("{:.1} N", r.slack),
                None,
            );
            row(
                &mut out,
                "Installation Tension",
                format!("{:.1} N", r.installed),
                None,
            );
            row(
                &mut out,
                "Shaft Load (pulley 1)",
                format!("{:.1} N", r.shaft_loads[0]),
                None,
            );
            row(
                &mut out,
                "Belts Needed",
                format!("{}", r.needed),
                Some(r.needed <= belts),
            );
            row(
                &mut out,
                "Safety",
                format!("{:.2}", r.safety),
                Some(r.safety >= 1.0),
            );
            if r.needed > belts {
                warn.push(format!(
                    "{belts} belt(s) carry {:.0} % of the load: {} are needed",
                    100.0 * r.safety,
                    r.needed
                ));
            }
        }
        DriveKind::Sync { profile, width } => {
            let (allowed, mass) = if custom("Custom Belt Properties") {
                (
                    v.num(1, "Allowed Pull per Width (N/mm)")
                        .unwrap_or(profile.allowed),
                    v.num(1, "Mass per Metre and Width (kg/(m·mm))")
                        .unwrap_or(profile.mass),
                )
            } else {
                (profile.allowed, profile.mass)
            };
            let load = SyncLoad {
                power,
                speed,
                service: v.num(1, "Service Factor").unwrap_or(1.0),
                allowed,
                width,
                mass,
                tension: v.num(1, "Tension Factor").unwrap_or(1.2),
            };
            let r = belt::sync_belt(&path, &drive.teeth(), &load)?;
            row(
                &mut out,
                "Belt Speed",
                format!("{:.2} m/s", r.velocity),
                None,
            );
            row(&mut out, "Effective Pull", format!("{:.1} N", r.pull), None);
            let fewest = r
                .in_mesh
                .iter()
                .zip(drive.teeth())
                .filter(|(_, t)| *t > 0)
                .map(|(m, _)| *m)
                .min()
                .unwrap_or(0);
            row(
                &mut out,
                "Teeth in Mesh",
                format!("{fewest}"),
                Some(fewest >= 6),
            );
            row(
                &mut out,
                "Tight Side Tension",
                format!("{:.1} N", r.tight),
                None,
            );
            row(
                &mut out,
                "Slack Side Tension",
                format!("{:.1} N", r.slack),
                None,
            );
            row(
                &mut out,
                "Width Needed",
                format!("{:.1} mm", r.width_needed),
                Some(r.width_needed <= width),
            );
            row(
                &mut out,
                "Safety",
                format!("{:.2}", r.safety),
                Some(r.safety >= 1.0),
            );
            if r.safety < 1.0 {
                let next = profile.widths.iter().find(|w| **w >= r.width_needed);
                warn.push(match next {
                    Some(w) => format!("the belt is too narrow: take {w} mm"),
                    None => format!(
                        "no {} width carries the load: take a larger profile",
                        profile.name
                    ),
                });
            }
        }
        DriveKind::Chain { size, strands } => {
            let (strength, mass) = if custom("Custom Chain Properties") {
                (
                    v.num(1, "Tensile Strength (kN)")
                        .map_or(size.strength, |k| k * 1000.0),
                    v.num(1, "Specific Mass (kg/m)").unwrap_or(size.mass),
                )
            } else {
                (size.strength, size.mass)
            };
            let sz = chain::ChainSize {
                strength,
                mass,
                ..*size
            };
            let load = ChainLoad {
                power,
                speed,
                service: v.num(1, "Service Factor").unwrap_or(1.0),
                strands,
                efficiency: v.num(1, "Efficiency").unwrap_or(0.98),
                min_safety: v.num(1, "Static Safety Factor (minimum)").unwrap_or(7.0),
                allowed_pressure: v.num(1, "Permissible Pressure (MPa)").unwrap_or(6.9),
            };
            let r = chain::check(&sz, &path, &drive.teeth(), &load)?;
            row(
                &mut out,
                "Chain Speed",
                format!("{:.2} m/s", r.velocity),
                None,
            );
            row(
                &mut out,
                "Design Power",
                format!("{:.2} kW", power * load.service / 1000.0),
                None,
            );
            row(&mut out, "Effective Pull", format!("{:.1} N", r.pull), None);
            row(
                &mut out,
                "Centrifugal Force",
                format!("{:.1} N", r.centrifugal),
                None,
            );
            row(
                &mut out,
                "Maximum Tension",
                format!("{:.1} N", r.max_tension),
                None,
            );
            row(
                &mut out,
                "Static Safety Factor",
                format!("{:.2}", r.safety),
                Some(r.safety >= load.min_safety),
            );
            let limit = v.check(1, "Limit Chain Bearing Area Pressure");
            row(
                &mut out,
                "Bearing Pressure",
                format!("{:.2} MPa", r.pressure),
                limit.then_some(r.pressure <= load.allowed_pressure),
            );
            row(
                &mut out,
                "Chordal Speed Variation",
                format!("{:.2} %", 100.0 * r.chordal),
                None,
            );
            if r.safety < load.min_safety {
                warn.push(format!(
                    "the static safety factor {:.1} is below {:.1}: a larger chain or more strands",
                    r.safety, load.min_safety
                ));
            }
            if limit && r.pressure > load.allowed_pressure {
                warn.push(format!(
                    "the pins bear {:.1} MPa, more than {:.1} MPa",
                    r.pressure, load.allowed_pressure
                ));
            }
        }
    }
    Ok((out, warn))
}

/// Which drive panel `d` is (None: another command).
pub(super) fn which_of(d: &super::part_planned::PartDialog) -> Option<Which> {
    use super::asm_planned::AsmPlanned as A;
    use super::part_planned::Planned;
    match d.kind {
        Planned::Asm(A::VBelts) => Some(Which::VBelt),
        Planned::Asm(A::SyncBelts) => Some(Which::Sync),
        Planned::Asm(A::RollerChains) => Some(Which::Chain),
        _ => None,
    }
}

/// The results of panel `d` as a saved calculation's rows: rows, warnings
/// and the error that stopped the calculation.
pub(super) fn record_rows(
    which: Which,
    d: &dyn Values,
) -> (
    Vec<crate::design::record::ResultRow>,
    Vec<String>,
    Option<String>,
) {
    use crate::design::record::{ResultRow, Status};
    match results(which, d) {
        Ok((lines, warn)) => (
            lines
                .into_iter()
                .map(|(l, v, ok)| {
                    let r = ResultRow::new(l, v);
                    match ok {
                        Some(true) => r.status(Status::Ok),
                        Some(false) => r.status(Status::Warning),
                        None => r,
                    }
                })
                .collect(),
            warn,
            None,
        ),
        Err(e) => (Vec::new(), Vec::new(), Some(e)),
    }
}

/// The first warning of a belt or chain panel, for the window's messages
/// strip (the rest stand under the results).
pub(super) fn first_warning(d: &super::part_planned::PartDialog) -> Option<String> {
    let which = which_of(d)?;
    let (_, warn, error) = record_rows(which, d);
    error
        .or_else(|| warn.into_iter().next())
        .map(|w| format!("Warning: {w}"))
}

/// The drive's results as the generator window's lines (drawn and saved
/// like the other generators'); the method's note under them.
pub(super) fn lines(which: Which, d: &super::part_planned::PartDialog) -> super::gear_key::Lines {
    let (rows, warnings, error) = record_rows(which, d);
    super::gear_key::Lines {
        rows,
        warnings,
        error,
        note: crate::design::explain::method(generator(which)),
    }
}

/// The generator's id of `which`.
pub(super) fn generator(which: Which) -> &'static str {
    use crate::design::explain_belts as eb;
    match which {
        Which::VBelt => eb::V_BELTS,
        Which::Sync => eb::SYNC_BELTS,
        Which::Chain => eb::CHAINS,
    }
}

impl super::CadCraftApp {
    /// OK of V-Belts, Synchronous Belts and Roller Chains: the pulleys and
    /// the belt are built on a worker (`generator_job`), then placed in the
    /// belt's plane (the picked plane and the first pulley's axis, else the
    /// assembly's XY plane at the origin), seated by an axis Mate each and
    /// tied to the driver by Rotation links (`assembly::belt_drive::place`).
    /// Strength checks only warn. Returns false: the job finishes the OK.
    pub(super) fn belt_ok(&mut self, d: &super::part_planned::PartDialog) -> bool {
        let Some(which) = which_of(d) else {
            return false;
        };
        let title = d.kind.title();
        let r = (|| -> Result<(), String> {
            let (drive, _, _, _) = sized(which, d)?;
            let frame = self.belt_frame(d)?;
            let edit = self.belt_old_drive(which, d)?;
            // Pulleys 1 and 2 sit on their picked shafts and the drive's plane.
            let pick = |k: &str| d.ref_of(k).cloned();
            let seats: Vec<crate::assembly::belt_drive::Seat> = vec![
                (pick("pulley1"), pick("plane")),
                (pick("pulley2"), pick("plane")),
            ];
            let values = d.values();
            let command = generator(which);
            let build = drive.clone();
            let n = drive.members.len();
            self.generator_job(
                title,
                d,
                move || {
                    let mut out = super::belt_picture::build_parts(&build)?;
                    // The belt carries the element too (index n), so Edit
                    // finds it with its pulleys.
                    for (i, part) in out.iter_mut().take(n + 1).enumerate() {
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
                    let belt = parts.pop();
                    let asm_id = app.part_id;
                    let mut trial = app.project.clone();
                    let names = match which {
                        Which::VBelt => ("V-Belt Pulley", "V-Belt"),
                        Which::Sync => ("Timing Pulley", "Timing Belt"),
                        Which::Chain => ("Sprocket", "Chain"),
                    };
                    let parts = parts.into_iter().map(Some).collect();
                    let placed = match &edit {
                        // Edit: the old drive gives way to the new one in its
                        // plane, on its seats.
                        Some(old) => crate::assembly::belt_drive::replace(
                            &mut trial, asm_id, old, &drive, parts, belt, names,
                        )?,
                        None => crate::assembly::belt_drive::place_on(
                            &mut trial, asm_id, &frame, &drive, parts, belt, names, &seats,
                        )?,
                    };
                    app.history.break_coalescing();
                    if edit.is_some() {
                        app.checkpoint(&format!("Edit {}", d.kind.title()));
                    } else {
                        app.checkpoint(d.kind.title());
                    }
                    app.project = trial;
                    app.history.break_coalescing();
                    app.asm_solve(None);
                    app.asm.sel = placed.pulleys.clone();
                    app.asm.sub.clear();
                    app.scene_dirty = true;
                    let mut text = format!(
                        "{}: {} {}",
                        d.kind.title(),
                        placed.pulleys.len() + usize::from(placed.belt.is_some()),
                        if edit.is_some() { "rebuilt" } else { "placed" }
                    );
                    let (_, warn, _) = record_rows(which, d);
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

    /// The drive Edit opened the panel on (`PartDialog::element_edit`),
    /// found from its pulley; `None` for a new drive.
    pub(super) fn belt_old_drive(
        &self,
        which: Which,
        d: &super::part_planned::PartDialog,
    ) -> Result<Option<crate::assembly::belt_drive::OldDrive>, String> {
        let Some(&(occ, doc)) = d.element_edit.first() else {
            return Ok(None);
        };
        let a = self.assembly().ok_or("no assembly is open")?;
        let e = match self.project.document(doc).map(|x| &x.data) {
            Some(crate::document::DocumentData::Part(p)) => p.element.clone(),
            _ => None,
        }
        .ok_or("the edited pulley is gone")?;
        // The old drive's own values give its members' count and centres.
        let mut old = super::part_planned::PartDialog::new(d.kind);
        old.set_values(&e.values);
        let (drive, _, _, _) = sized(which, &old)?;
        let c0 = drive.members.first().map_or([0.0, 0.0], |m| m.center);
        let belt = match which {
            Which::VBelt => "V-Belt",
            Which::Sync => "Timing Belt",
            Which::Chain => "Chain",
        };
        crate::assembly::belt_drive::old_drive(
            &self.project,
            a,
            occ,
            generator(which),
            drive.members.len(),
            belt,
            c0,
        )
        .map(Some)
        .ok_or_else(|| "the edited drive cannot be found".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// The pages' defaults as values, with overrides.
    struct Panel {
        nums: HashMap<(usize, &'static str), f64>,
        idx: HashMap<(usize, &'static str), usize>,
        checks: HashMap<(usize, &'static str), bool>,
    }

    impl Panel {
        fn of(pages: &[Page]) -> Self {
            let mut p = Panel {
                nums: HashMap::new(),
                idx: HashMap::new(),
                checks: HashMap::new(),
            };
            for (t, page) in pages.iter().enumerate() {
                for r in page.1 {
                    match *r {
                        Num(l, d, _) => {
                            p.nums.insert((t, l), d);
                        }
                        Combo(l, _, d) => {
                            p.idx.insert((t, l), d);
                        }
                        Check(l, d) => {
                            p.checks.insert((t, l), d);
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
            self.nums.get(&(tab, label)).copied()
        }
        fn index(&self, tab: usize, label: &str) -> usize {
            self.idx.get(&(tab, label)).copied().unwrap_or(0)
        }
        fn check(&self, tab: usize, label: &str) -> bool {
            self.checks.get(&(tab, label)).copied().unwrap_or(false)
        }
    }

    /// Every generator works from its defaults alone (no picks): a drive, a
    /// standard length met by sliding pulley 2, results.
    #[test]
    fn defaults_make_a_drive() {
        for (which, pages) in [
            (Which::VBelt, V_PAGES),
            (Which::Sync, SYNC_PAGES),
            (Which::Chain, CHAIN_PAGES),
        ] {
            let p = Panel::of(pages);
            let (drive, value, path, _) = sized(which, &p).unwrap();
            match drive.kind {
                DriveKind::VBelt { .. } => {
                    assert!(
                        belt::r40(400.0, 12500.0)
                            .iter()
                            .any(|l| (l - value).abs() < 1e-6)
                    );
                    assert!((path.length() - value).abs() < 1e-6, "{which:?}");
                }
                DriveKind::Sync { profile, .. } => {
                    assert!((path.length() - value * profile.pitch).abs() < 1e-6);
                }
                DriveKind::Chain { size, .. } => {
                    let l = chain::links(size, &path, &drive.teeth());
                    assert!(
                        (l - value).abs() < 1e-6 && (value as u32).is_multiple_of(2),
                        "{l}"
                    );
                }
            }
            let (lines, _) = results(which, &p).unwrap();
            assert!(lines.len() > 8, "{which:?}: {lines:?}");
            let g = generator(which);
            for (label, _, _) in &lines {
                let k = label.split(" (").next().unwrap_or(label);
                assert!(
                    crate::design::explain::result(g, k).is_some(),
                    "{g}: {label}"
                );
            }
        }
    }

    /// An idler on the back makes a three-pulley drive; switching the belt
    /// changes the sizes at once.
    #[test]
    fn idler_and_modes() {
        let mut p = Panel::of(V_PAGES);
        p.checks.insert((0, "Idler"), true);
        let (d, _) = drive_of(Which::VBelt, &p).unwrap();
        assert_eq!(d.members.len(), 3);
        p.checks.insert((0, "On the Back"), false);
        let (inside, _) = drive_of(Which::VBelt, &p).unwrap();
        assert!(inside.members[1].flat && !inside.members[1].back);
        inside.path().unwrap();
        p.checks.insert((0, "On the Back"), true);
        assert!(d.members[2].flat && d.members[2].back);
        d.path().unwrap();
        p.idx.insert((0, "Belt"), 3); // SPC
        let (d2, warn) = drive_of(Which::VBelt, &p).unwrap();
        assert!(d2.members[0].size >= 224.0, "{:?}", d2.members[0]);
        assert!(warn.is_empty(), "{warn:?}");
        // A too small pulley warns, never refuses.
        p.nums.insert((0, "Datum Diameter 1"), 100.0);
        let (_, warn) = drive_of(Which::VBelt, &p).unwrap();
        assert_eq!(warn.len(), 1);
    }

    /// An idler changes the length a little: pulley 2 moves a little to
    /// reach the standard length, never past the idler.
    #[test]
    fn an_idler_keeps_the_centre_distance() {
        for (which, pages) in [
            (Which::VBelt, V_PAGES),
            (Which::Sync, SYNC_PAGES),
            (Which::Chain, CHAIN_PAGES),
        ] {
            for back in [true, false] {
                let mut p = Panel::of(pages);
                p.checks.insert((0, "Idler"), true);
                p.checks.insert((0, "On the Back"), back);
                let (d, _, _, _) = sized(which, &p).unwrap();
                let i = d.members.iter().rposition(|m| !m.flat).unwrap();
                let x = d.members[i].center[0];
                assert!((x - 400.0).abs() < 40.0, "{which:?} back {back}: {x}");
                let (lines, _) = results(which, &p).unwrap();
                let shown: f64 = lines
                    .iter()
                    .find(|l| l.0 == "Center Distance")
                    .and_then(|l| l.1.trim_end_matches(" mm").parse().ok())
                    .unwrap();
                assert!((shown - 400.0).abs() < 40.0, "{which:?}: shown {shown}");
            }
        }
    }

    /// Every generator's defaults pass their own checks on first open: no
    /// result fails and nothing warns.
    #[test]
    fn defaults_pass_their_checks() {
        let mut bad = Vec::new();
        for (which, pages) in [
            (Which::VBelt, V_PAGES),
            (Which::Sync, SYNC_PAGES),
            (Which::Chain, CHAIN_PAGES),
        ] {
            let p = Panel::of(pages);
            let (lines, warn) = results(which, &p).unwrap();
            let failed: Vec<_> = lines.iter().filter(|l| l.2 == Some(false)).collect();
            if !failed.is_empty() || !warn.is_empty() {
                bad.push(format!("{which:?}: {failed:?} {warn:?}\n{lines:?}"));
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    /// The panel with both pulleys on picked shafts.
    struct Fixed<'a>(&'a Panel);

    impl Values for Fixed<'_> {
        fn num(&self, tab: usize, label: &str) -> Option<f64> {
            self.0.num(tab, label)
        }
        fn index(&self, tab: usize, label: &str) -> usize {
            self.0.index(tab, label)
        }
        fn check(&self, tab: usize, label: &str) -> bool {
            self.0.check(tab, label)
        }
        fn fixed_centres(&self) -> bool {
            true
        }
    }

    /// Picked shafts keep the centres: no pulley slides, and a length no
    /// belt has warns (OK is never blocked).
    #[test]
    fn picked_shafts_keep_the_centres() {
        for (which, pages) in [
            (Which::VBelt, V_PAGES),
            (Which::Sync, SYNC_PAGES),
            (Which::Chain, CHAIN_PAGES),
        ] {
            let mut p = Panel::of(pages);
            p.nums.insert((0, "Center Distance"), 412.3);
            let (drive, value, path, warn) = sized(which, &Fixed(&p)).unwrap();
            assert!(
                (drive.members[1].center[0] - 412.3).abs() < 1e-9,
                "{which:?}"
            );
            assert!(value > 0.0 && path.length() > 0.0);
            assert_eq!(warn.len(), 1, "{which:?}: {warn:?}");
        }
    }

    /// A large bore makes the automatic pulley large enough round it.
    #[test]
    fn a_large_bore_grows_the_automatic_pulley() {
        for (which, pages) in [
            (Which::VBelt, V_PAGES),
            (Which::Sync, SYNC_PAGES),
            (Which::Chain, CHAIN_PAGES),
        ] {
            let mut p = Panel::of(pages);
            let (small, _) = drive_of(which, &p).unwrap();
            p.nums.insert((0, "Bore 1"), 60.0);
            let (big, _) = drive_of(which, &p).unwrap();
            assert!(big.members[0].size > small.members[0].size, "{which:?}");
            assert!(
                big.pitch_radius(0) >= 60.0,
                "{which:?}: {}",
                big.pitch_radius(0)
            );
        }
    }
}
