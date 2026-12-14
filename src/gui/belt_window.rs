//! V-Belts, Synchronous Belts and Roller Chains (spec
//! 6.2-design-calculators §3.8): the generators' pages (rule 15, Inventor's
//! Design and Calculation tabs in our layout), the pulley list
//! ([`BeltPanel`]: any number of rows, each grooved or flat, inside the loop
//! or on its back, with a placement), and the panel's values read into a
//! drive ([`crate::design::belt_model::Drive`]) and its calculation. The
//! drive is generated without any pick (the assembly's XY plane, pulley 1 at
//! the origin); picked shafts place their pulleys and propose values.

use eframe::egui;

use super::part_planned::{Page, Row};
use crate::assembly::GeomRef;
use crate::command::flow::PickKind;
use crate::design::belt::{self, Path, SyncLoad, VBeltLoad};
use crate::design::belt_layout::{self as layout, Place, Source};
use crate::design::belt_model::{Drive, DriveKind};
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

/// The selector of the current pulley's shaft (one pick, the row's).
pub(super) const SHAFT: &str = "shaft";
/// The current row's arm centre (Rotation Driven).
pub(super) const ARM: &str = "arm_center";
/// The current row's sliding direction (Controlled Sliding).
pub(super) const SLIDE: &str = "slide_dir";
/// The per-row selectors: the Shaft selector and the others shown for one
/// placement each.
pub(super) const ROW_SELECTORS: [&str; 3] = [SHAFT, ARM, SLIDE];

/// An arm's centre: an axis, a cylinder, a circular edge or a point.
const PIVOT: &[PickKind] = &[
    PickKind::Face,
    PickKind::Edge,
    PickKind::Axis,
    PickKind::Point,
];
/// A direction: a straight edge or an axis.
const LINE: &[PickKind] = &[PickKind::StraightEdge, PickKind::Axis];

const SHAFT_ROW: Row = Sel(
    SHAFT,
    "Shaft",
    "select the current pulley's shaft (a cylindrical face, circular edge or axis)",
    CYLINDER,
);
const ARM_ROW: Row = Sel(
    ARM,
    "Arm Center",
    "select the tensioner arm's centre (an axis, a cylinder, a circular edge or a point)",
    PIVOT,
);
const SLIDE_ROW: Row = Sel(
    SLIDE,
    "Slide Along",
    "select the direction the pulley slides along (a straight edge or an axis)",
    LINE,
);

const V_DESIGN: &[Row] = &[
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
    Head("Pulleys"),
    SHAFT_ROW,
    ARM_ROW,
    SLIDE_ROW,
    Head("More"),
    Check("Lock Belt Length", false),
    Combo("Create Belt as", BELT_AS, 0),
];

const SYNC_DESIGN: &[Row] = &[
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
    Head("Pulleys"),
    SHAFT_ROW,
    ARM_ROW,
    SLIDE_ROW,
    Head("More"),
    Check("Lock Belt Length", false),
    Combo("Create Belt as", BELT_AS, 0),
];

const CHAIN_DESIGN: &[Row] = &[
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
    Head("Sprockets"),
    SHAFT_ROW,
    ARM_ROW,
    SLIDE_ROW,
    Head("More"),
    Combo("Insert Chain as", BELT_AS, 0),
];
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
    /// The pulley list (`None`: a new drive's two pulleys).
    fn rows(&self) -> Option<Vec<layout::Row>> {
        None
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
    fn rows(&self) -> Option<Vec<layout::Row>> {
        (!self.belt.rows.is_empty()).then(|| self.belt.rows.clone())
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

/// The library's generator of `which`.
pub(super) fn lib_drive(which: Which) -> crate::design::belt_library::Drive {
    use crate::design::belt_library::Drive as D;
    match which {
        Which::VBelt => D::VBelt,
        Which::Sync => D::Sync,
        Which::Chain => D::Chain,
    }
}

/// The drop-down row holding the belt or chain and its list.
pub(super) fn belt_row(which: Which) -> (&'static str, &'static [&'static str]) {
    match which {
        Which::VBelt => ("Belt", V_BELTS),
        Which::Sync => ("Belt", SYNC_BELTS),
        Which::Chain => ("Chain", CHAINS),
    }
}

/// The table row the panel's belt (chain) drop-down holds.
pub(super) fn belt_key(which: Which, v: &dyn Values) -> &'static str {
    let (row, list) = belt_row(which);
    list[v.index(0, row).min(list.len() - 1)]
}

/// The belt or chain the panel describes.
pub(super) fn drive_kind(which: Which, v: &dyn Values) -> Result<(DriveKind, Vec<String>), String> {
    let mut warn = Vec::new();
    let name = belt_key(which, v);
    let kind = match which {
        Which::VBelt => {
            let section = belt::v_section(name).ok_or("unknown belt")?;
            let belts = v.num(0, "Number of Belts").unwrap_or(1.0).round().max(1.0) as usize;
            DriveKind::VBelt { section, belts }
        }
        Which::Sync => {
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
            let size = chain::chain(name).ok_or("unknown chain")?;
            let strands = v.index(0, "Number of Chain Strands") as u32 + 1;
            DriveKind::Chain { size, strands }
        }
    };
    Ok((kind, warn))
}

/// The rows of panel `v`: its list, else a new drive's two pulleys.
pub(super) fn rows_of(v: &dyn Values) -> Vec<layout::Row> {
    v.rows().unwrap_or_else(|| layout::default_rows(400.0))
}

/// The drive the panel describes, every pulley where its row stands, and the
/// warnings that never block OK.
pub(super) fn drive_of(which: Which, v: &dyn Values) -> Result<(Drive, Vec<String>), String> {
    let (kind, mut warn) = drive_kind(which, v)?;
    let rows = rows_of(v);
    if rows.len() < 2 {
        return Err("a drive needs at least two pulleys".into());
    }
    let drive = layout::drive(kind, &rows);
    warn.extend(layout::warnings(&kind, &rows));
    match kind {
        DriveKind::VBelt { section, .. } => {
            for m in &drive.members {
                if !m.flat && m.size < section.min_diameter {
                    warn.push(format!(
                        "Ø{} is below the smallest {} pulley (Ø{})",
                        m.size, section.name, section.min_diameter
                    ));
                }
            }
        }
        DriveKind::Sync { profile, .. } => {
            for m in &drive.members {
                if !m.flat && (m.size as u32) < profile.min_teeth {
                    warn.push(format!(
                        "{} teeth are fewer than a {} pulley should have ({})",
                        m.size, profile.name, profile.min_teeth
                    ));
                }
            }
        }
        DriveKind::Chain { .. } => {
            for m in &drive.members {
                if !m.flat && m.size < 17.0 {
                    warn.push(format!(
                        "a sprocket of {} teeth runs rough (17 or more are best)",
                        m.size
                    ));
                }
            }
        }
    }
    Ok((drive, warn))
}

/// The drive with its belt's length met: the standard length nearest to
/// the path's (or the one typed) reached by the last sliding or turning
/// pulley; with every pulley fixed the belt takes the length they give and
/// a length no belt has warns. Returns the drive, the length or links, and
/// the path.
pub(super) fn sized(
    which: Which,
    v: &dyn Values,
) -> Result<(Drive, f64, Path, Vec<String>), String> {
    let (mut drive, mut warn) = drive_of(which, v)?;
    let rows = rows_of(v);
    let path = drive.path()?;
    let Some(i) = layout::mover(&rows) else {
        let value = match drive.kind {
            DriveKind::VBelt { .. } => {
                let l = path.length();
                if let Some(n) = belt::nearest(&belt::r40(400.0, 12500.0), l)
                    && (n - l).abs() > 0.5
                {
                    warn.push(format!(
                        "the fixed pulleys give a datum length of {l:.1} mm, no standard length (nearest {n} mm): make a pulley slide or add a tensioner"
                    ));
                }
                l
            }
            DriveKind::Sync { profile, .. } => {
                let z = path.length() / profile.pitch;
                if (z - z.round()).abs() > 0.02 {
                    warn.push(format!(
                        "the fixed pulleys need a belt of {z:.2} teeth: make a pulley slide or add a tensioner"
                    ));
                }
                z.round()
            }
            DriveKind::Chain { size, .. } => {
                let n = chain::links(size, &path, &drive.teeth());
                if (n - n.round()).abs() > 0.02 {
                    warn.push(format!(
                        "the fixed sprockets need a chain of {n:.2} links: make a sprocket slide or add a tensioner"
                    ));
                }
                n.round()
            }
        };
        return Ok((drive, value, path, warn));
    };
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
    if let Err(e) = layout::meet_length(&mut drive, &rows, i, target) {
        // Out of the moving pulley's reach (a tensioner's arm is short):
        // it stays where it starts and the belt takes the length the
        // pulleys give; never a refusal.
        warn.push(format!(
            "{e}: {} stays where it starts (move it, or choose another length)",
            member_name(which, drive.members[i].flat, i)
        ));
        let value = match drive.kind {
            DriveKind::VBelt { .. } => path.length(),
            DriveKind::Sync { profile, .. } => path.length() / profile.pitch,
            DriveKind::Chain { size, .. } => chain::links(size, &path, &drive.teeth()),
        };
        return Ok((drive, value, path, warn));
    }
    let mut path = drive.path()?;
    if let DriveKind::Chain { size, .. } = drive.kind {
        // Links count the teeth wrapped, not the pitch circles' arcs: move
        // on until the links are whole.
        let want =
            (target - path.length()) / size.pitch + chain::links(size, &path, &drive.teeth());
        let want = want.round();
        // Secant steps: a link more is about a pitch more, less where the
        // wraps change with the move (a tensioner's arm).
        let mut l = path.length();
        let mut n = chain::links(size, &path, &drive.teeth());
        let mut slope = 1.0 / size.pitch;
        for _ in 0..40 {
            let off = want - n;
            if off.abs() < 1e-9 {
                break;
            }
            let next = l + off / slope;
            if layout::meet_length(&mut drive, &rows, i, next).is_err() {
                warn.push(format!(
                    "{} cannot reach a whole number of links: the chain is {n:.2} links",
                    member_name(which, drive.members[i].flat, i)
                ));
                break;
            }
            path = drive.path()?;
            let (l2, n2) = (path.length(), chain::links(size, &path, &drive.teeth()));
            if (l2 - l).abs() > 1e-12 {
                let s = (n2 - n) / (l2 - l);
                if s > 0.1 / size.pitch {
                    slope = s;
                }
            }
            (l, n) = (l2, n2);
        }
    }
    let value = match drive.kind {
        DriveKind::VBelt { .. } => path.length(),
        DriveKind::Sync { profile, .. } => (path.length() / profile.pitch).round(),
        DriveKind::Chain { size, .. } => chain::links(size, &path, &drive.teeth()).round(),
    };
    Ok((drive, value, path, warn))
}

// ------------------------------------------------------ the pulley list

/// The pulley list of a belt or chain panel (`PartDialog::belt`): its rows,
/// each row's picked shaft, the row being edited, the library's choice and
/// filter. Not drawn for other panels.
#[derive(Clone, Debug, Default)]
pub(super) struct BeltPanel {
    /// The rows in travel order, the first driving (empty: not set yet).
    pub rows: Vec<layout::Row>,
    /// Each row's picked shaft (its label and geometry).
    pub shafts: Vec<Option<(String, GeomRef)>>,
    /// Each row's picked arm centre (Rotation Driven).
    pub arms: Vec<Option<(String, GeomRef)>>,
    /// Each row's picked sliding direction (Controlled Sliding).
    pub slides: Vec<Option<(String, GeomRef)>>,
    /// The row the details and the Shaft selector show.
    pub current: usize,
    /// The row the Shaft selector last showed (`None`: none yet).
    pub shown: Option<usize>,
    /// The library entry chosen (index into `belt_library::LIBRARY`).
    pub standard: Option<usize>,
    /// The library's category filter (0: all).
    pub category: usize,
    /// The library list is open.
    pub library_open: bool,
    /// The picks each row last proposed values from.
    pub proposed: Vec<String>,
    /// Edit: the drive's plane when the panel opened.
    pub edit_frame: Option<crate::kernel::Transform3>,
}

impl BeltPanel {
    /// Rows set, every list as long as the rows.
    pub fn ensure(&mut self) {
        if self.rows.is_empty() {
            self.rows = layout::default_rows(400.0);
        }
        let n = self.rows.len();
        self.shafts.resize(n, None);
        self.arms.resize(n, None);
        self.slides.resize(n, None);
        self.proposed.resize(n, String::new());
        self.current = self.current.min(n - 1);
    }

    /// Adds `row` at `at` (the list's end when past it) and makes it current.
    pub fn insert(&mut self, at: usize, row: layout::Row) {
        self.ensure();
        let at = at.min(self.rows.len());
        self.rows.insert(at, row);
        self.shafts.insert(at, None);
        self.arms.insert(at, None);
        self.slides.insert(at, None);
        self.proposed.insert(at, String::new());
        self.current = at;
        self.shown = None;
    }

    /// Removes row `i` (a drive keeps two).
    pub fn remove(&mut self, i: usize) {
        self.ensure();
        if self.rows.len() <= 2 || i >= self.rows.len() {
            return;
        }
        self.rows.remove(i);
        self.shafts.remove(i);
        self.arms.remove(i);
        self.slides.remove(i);
        self.proposed.remove(i);
        if self.current >= self.rows.len() || self.current > i {
            self.current = self.current.saturating_sub(1);
        }
        self.shown = None;
    }

    /// Moves row `i` one place up (`up`) or down; the current row goes with
    /// it.
    pub fn shift(&mut self, i: usize, up: bool) {
        let j = if up { i.checked_sub(1) } else { Some(i + 1) };
        if let Some(j) = j {
            self.move_row(i, j);
        }
    }

    /// Moves row `from` to place `to` (a row dragged in the list); its picks
    /// and the current row go with it.
    pub fn move_row(&mut self, from: usize, to: usize) {
        self.ensure();
        let n = self.rows.len();
        if from >= n || to >= n || from == to {
            return;
        }
        fn mv<T>(v: &mut Vec<T>, from: usize, to: usize) {
            let x = v.remove(from);
            v.insert(to, x);
        }
        mv(&mut self.rows, from, to);
        mv(&mut self.shafts, from, to);
        mv(&mut self.arms, from, to);
        mv(&mut self.slides, from, to);
        mv(&mut self.proposed, from, to);
        let c = self.current;
        self.current = if c == from {
            to
        } else if from < c && c <= to {
            c - 1
        } else if to <= c && c < from {
            c + 1
        } else {
            c
        };
        self.shown = None;
    }

    /// The picks of one of the per-row selectors (`ROW_SELECTORS`).
    pub fn picks_of(&mut self, key: &str) -> &mut Vec<Option<(String, GeomRef)>> {
        match key {
            ARM => &mut self.arms,
            SLIDE => &mut self.slides,
            _ => &mut self.shafts,
        }
    }

    /// Row `i`'s picked arm centre when it turns on an arm.
    pub fn arm_pick(&self, i: usize) -> Option<&GeomRef> {
        let r = self.rows.get(i)?;
        if r.place != Place::Rotation {
            return None;
        }
        self.arms.get(i)?.as_ref().map(|s| &s.1)
    }

    /// Row `i`'s seat at OK: its shaft when it stands on one.
    pub fn shaft_of(&self, i: usize) -> Option<&GeomRef> {
        let r = self.rows.get(i)?;
        if r.place != Place::Geometry {
            return None;
        }
        self.shafts.get(i)?.as_ref().map(|s| &s.1)
    }
}

/// The list as values stored with the parts (Edit opens on them).
pub(super) fn encode(p: &BeltPanel) -> Vec<crate::design::ElementValue> {
    let mut out = layout::rows_to_values(&p.rows);
    if let Some(s) = p.standard {
        out.insert(
            1,
            crate::design::ElementValue {
                tab: 0,
                label: "Belt Standard".into(),
                num: Some(s as f64),
                index: None,
                check: None,
            },
        );
    }
    out
}

/// The list stored in `values` (`encode`'s), else the one a drive saved
/// before the list existed (two pulleys, Center Distance and an optional
/// idler: converted, so Edit of an old drive keeps working). `v` reads the
/// panel's other rows (the belt, for the idler's place).
pub(super) fn decode(
    which: Which,
    values: &[crate::design::ElementValue],
    v: &dyn Values,
) -> BeltPanel {
    let num = |label: &str| {
        values
            .iter()
            .find(|x| x.tab == 0 && x.label == label)
            .and_then(|x| x.num)
    };
    let chk = |label: &str| {
        values
            .iter()
            .find(|x| x.tab == 0 && x.label == label)
            .and_then(|x| x.check)
    };
    let mut p = BeltPanel {
        standard: num("Belt Standard").map(|s| s as usize),
        ..Default::default()
    };
    if let Some(rows) = layout::rows_from_values(values) {
        p.rows = rows;
    } else if values.iter().any(|x| x.tab == 0) {
        // A drive saved before the list (two pulleys and an idler).
        let (l1, l2) = match which {
            Which::VBelt => ("Datum Diameter 1", "Datum Diameter 2"),
            _ => ("Number of Teeth 1", "Number of Teeth 2"),
        };
        let c = num("Center Distance").unwrap_or(400.0);
        let mut rows = layout::default_rows(c);
        rows[0].size = num(l1).unwrap_or(0.0);
        rows[0].bore = num("Bore 1").unwrap_or(20.0);
        rows[1].size = num(l2).unwrap_or(0.0);
        rows[1].bore = num("Bore 2").unwrap_or(25.0);
        if chk("Idler") == Some(true)
            && let Ok((kind, _)) = drive_kind(which, v)
        {
            let back = chk("On the Back").unwrap_or(true);
            let mut idler = layout::Row::idler([0.0, 0.0], back);
            idler.size = num("Idler Diameter").unwrap_or(50.0);
            idler.bore = 0.0;
            // Pulley 2 where the old drive slid it, then the idler pressing
            // the upper span from outside (on the back) or the lower one
            // from inside, as it was placed before.
            let two = layout::drive(kind, &rows);
            if let Ok(p2) = two.path() {
                let span = p2.spans[if back { 1 } else { 0 }];
                let x = num("Idler Position").unwrap_or(c / 2.0);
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
                let defl = num("Idler Deflection").unwrap_or(10.0).max(0.0);
                let mut probe = layout::drive(kind, &[idler]);
                probe.members[0].back = back;
                let rp = probe.pitch_radius(0);
                let k = if back { rp - defl } else { defl - rp };
                idler.at = [on[0] + span.normal[0] * k, on[1] + span.normal[1] * k];
                idler.pivot = [idler.at[0], idler.at[1] - 100.0];
                if back {
                    rows.push(idler);
                } else {
                    rows.insert(1, idler);
                }
            }
        }
        p.rows = rows;
    }
    p
}

/// Whether the Shaft selector is hidden: the current row does not stand on
/// geometry.
pub(super) fn sel_hidden(d: &super::part_planned::PartDialog, key: &str) -> bool {
    let want = match key {
        SHAFT => Place::Geometry,
        ARM => Place::Rotation,
        SLIDE => Place::ControlledSliding,
        _ => return false,
    };
    which_of(d).is_some()
        && d.belt
            .rows
            .get(d.belt.current)
            .is_none_or(|r| r.place != want)
}

/// The occurrences standing for pulleys of panel `d` (Source Existing):
/// a generator run lists them as used, never removed.
pub(super) fn existing_occurrences(d: &super::part_planned::PartDialog) -> Vec<u32> {
    if which_of(d).is_none() {
        return Vec::new();
    }
    (0..d.belt.rows.len())
        .filter(|&i| d.belt.rows[i].source == Source::Existing)
        .filter_map(|i| d.belt.shaft_of(i).map(|g| g.occurrence()))
        .collect()
}

/// Row `i`'s name in the list and the results: `Pulley 2`, `Idler 3`
/// (`Sprocket` for chains), the first one `(driver)`.
pub(super) fn member_name(which: Which, flat: bool, i: usize) -> String {
    let what = if flat {
        "Idler"
    } else if which == Which::Chain {
        "Sprocket"
    } else {
        "Pulley"
    };
    format!("{what} {}", i + 1)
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
    let two = (1..n).find(|&k| !drive.members[k].flat).unwrap_or(n - 1);
    let (c1, c2) = (drive.members[0].center, drive.members[two].center);
    row(
        &mut out,
        "Center Distance",
        format!("{:.2} mm", (c2[0] - c1[0]).hypot(c2[1] - c1[1])),
        None,
    );
    for i in 0..n {
        let what = member_name(which, drive.members[i].flat, i).to_lowercase();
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

/// The generator's command name of a drive's command id.
fn drive_title(command: &str) -> &'static str {
    match which_of_command(command) {
        Which::Sync => "Synchronous Belts",
        Which::Chain => "Roller Chains",
        Which::VBelt => "V-Belts",
    }
}

/// Which drive a generator's command id makes.
pub(super) fn which_of_command(command: &str) -> Which {
    use crate::design::explain_belts as eb;
    match command {
        c if c == eb::SYNC_BELTS => Which::Sync,
        c if c == eb::CHAINS => Which::Chain,
        _ => Which::VBelt,
    }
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
            let (drive, value, path, _) = sized(which, d)?;
            let frame = self.belt_frame(d)?;
            let edit = self.belt_old_drive(which, d)?;
            // Every pulley standing on a picked shaft sits on it and the
            // drive's plane; the others on coordinate systems where they are.
            let mut panel = d.belt.clone();
            panel.ensure();
            // Each row's source: an existing part needs its pick.
            let sources: Vec<(Source, Option<GeomRef>)> = panel
                .rows
                .iter()
                .enumerate()
                .map(|(i, r)| (r.source, panel.shaft_of(i).cloned()))
                .collect();
            for (i, (s, pick)) in sources.iter().enumerate() {
                if *s == Source::Existing && pick.is_none() {
                    return Err(format!(
                        "{} = Existing: pick the existing part's cylindrical face or circular edge",
                        member_name(which, panel.rows[i].kind == layout::Kind::Flat, i)
                    ));
                }
            }
            let made: Vec<Source> = sources.iter().map(|s| s.0).collect();
            let seats: Vec<crate::assembly::belt_drive::Seat> = (0..drive.members.len())
                .map(|i| {
                    let s = panel
                        .shaft_of(i)
                        .cloned()
                        .filter(|_| panel.rows[i].source == Source::Component);
                    let plane = s.as_ref().and(d.ref_of("plane").cloned());
                    (s, plane)
                })
                .collect();
            let values = d.values();
            let command = generator(which);
            let build = drive.clone();
            let n = drive.members.len();
            // The belt remembers where its pulleys stood, how long it is and
            // its section, so a moved shaft can be followed
            // (`belt_drive::drifts` / `follow`).
            let mut extra = crate::assembly::belt_drive::belt_extra(&drive, path.length());
            extra.insert("value".to_owned(), value);
            // Tensioner arms: every Rotation Driven row turns on an arm about
            // its centre (on the picked shaft when one was picked).
            let arm_rows: Vec<(usize, [f64; 2])> = panel
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.place == Place::Rotation && r.source == Source::Component)
                .map(|(i, r)| (i, r.pivot))
                .collect();
            let arm_seats: Vec<crate::assembly::belt_drive::Seat> = arm_rows
                .iter()
                .map(|(i, _)| {
                    let s = panel.arm_pick(*i).cloned();
                    let plane = s.as_ref().and(d.ref_of("plane").cloned());
                    (s, plane)
                })
                .collect();
            let arms_spec = arm_rows.clone();
            self.generator_job(
                title,
                d,
                move || {
                    let mut out = super::belt_picture::build_parts(&build, &made)?;
                    // The belt carries the element too (index n), so Edit
                    // finds it with its pulleys.
                    for (i, part) in out.iter_mut().take(n + 1).enumerate() {
                        part.element = Some(crate::design::Element {
                            command: command.into(),
                            index: i,
                            values: values.clone(),
                            extra: if i == n {
                                extra.clone()
                            } else {
                                Default::default()
                            },
                        });
                    }
                    for (k, (i, pivot)) in arms_spec.iter().enumerate() {
                        let mut arm = super::belt_picture::arm_for(&build, &out[*i], *i, *pivot)?;
                        let mut ex = std::collections::BTreeMap::new();
                        ex.insert(crate::assembly::belt_drive::ARM.to_owned(), *i as f64);
                        arm.element = Some(crate::design::Element {
                            command: command.into(),
                            index: n + 1 + k,
                            values: Vec::new(),
                            extra: ex,
                        });
                        out.push(super::background::regenerated(arm)?);
                    }
                    Ok(out)
                },
                move |app, d, mut parts| {
                    // The arms after the belt, in the rows' order.
                    let arm_parts = parts.split_off((n + 1).min(parts.len()));
                    let mut arms = vec![None; n];
                    for ((k, (i, pivot)), part) in arm_rows.iter().enumerate().zip(arm_parts) {
                        let (pivot_ucs, end_ucs, drop) = super::belt_picture::arm_ucs(&part)
                            .ok_or("the tensioner arm has no seats")?;
                        if let Some(slot) = arms.get_mut(*i) {
                            *slot = Some(crate::assembly::belt_drive::Arm {
                                part,
                                pivot_ucs,
                                end_ucs,
                                drop,
                                pivot: *pivot,
                                seat: arm_seats.get(k).cloned().unwrap_or((None, None)),
                            });
                        }
                    }
                    let belt = parts.pop();
                    let asm_id = app.part_id;
                    let mut trial = app.project.clone();
                    let names = match which {
                        Which::VBelt => ("V-Belt Pulley", "V-Belt"),
                        Which::Sync => ("Timing Pulley", "Timing Belt"),
                        Which::Chain => ("Sprocket", "Chain"),
                    };
                    use crate::assembly::belt_drive::MemberPart;
                    let parts: Vec<MemberPart> = parts
                        .into_iter()
                        .zip(&sources)
                        .map(|(p, (s, pick))| match (s, pick) {
                            (Source::Component, _) => MemberPart::Part(Box::new(p)),
                            (Source::Existing, Some(g)) => MemberPart::Existing(g.clone()),
                            _ => MemberPart::Virtual,
                        })
                        .collect();
                    let lk = std::rc::Rc::new((*app.linked()).clone());
                    let placed = crate::assembly::elements::with_linked(lk, || match &edit {
                        // Edit: the old drive gives way to the new one in its
                        // plane, on its seats.
                        Some(old) => crate::assembly::belt_drive::replace_members(
                            &mut trial, asm_id, old, &drive, parts, belt, names, &seats, arms,
                        ),
                        None => crate::assembly::belt_drive::place_members(
                            &mut trial, asm_id, &frame, &drive, parts, belt, names, &seats, arms,
                        ),
                    })?;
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
                    if !placed.existing.is_empty() {
                        text.push_str(&format!(", {} existing linked", placed.existing.len()));
                    }
                    let virtuals = sources.iter().filter(|s| s.0 == Source::Virtual).count();
                    if virtuals > 0 {
                        text.push_str(&format!(
                            ", {virtuals} virtual (calculation only, no BOM row)"
                        ));
                    }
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

    /// After a solve (and at the end of a drag): a belt whose pulleys moved
    /// together goes with them; one whose pulleys moved apart is made again
    /// round them — the sliding pulley or tensioner moving first to keep
    /// its length — and a length no belt has, or one Lock Belt Length
    /// cannot keep, is said (spec 6.2-design-calculators §4a). No Undo step
    /// of its own: it belongs to the change that moved the shafts.
    pub(super) fn belt_drives_follow(&mut self) {
        use crate::assembly::belt_drive as bd;
        // One follow at a time: the solve after it finds nothing new.
        if self.building() {
            return;
        }
        let Some(a) = self.assembly() else {
            return;
        };
        let drifts = bd::drifts(&self.project, a);
        if drifts.is_empty() {
            return;
        }
        let asm_id = self.part_id;
        let mut said: Option<Result<String, String>> = None;
        // Bands to make again: on a worker (a sketch and an Extrude each).
        let mut rebuilds: Vec<(bd::Drift, crate::design::Element)> = Vec::new();
        for dr in drifts {
            let title = drive_title(&dr.command);
            if let Some(rb) = &dr.rebuild {
                match self.project.document(rb.doc).map(|x| &x.data) {
                    Some(crate::document::DocumentData::Part(p)) if p.element.is_some() => {
                        if let Some(e) = p.element.clone() {
                            rebuilds.push((dr, e));
                        }
                    }
                    _ => {}
                }
                continue;
            }
            if dr.place.is_some() {
                // Moved as one: placed with them at once.
                let mut trial = self.project.clone();
                if bd::follow_with(&mut trial, asm_id, &dr, None).is_ok() {
                    self.project = trial;
                    self.scene_dirty = true;
                }
                continue;
            }
            let text = match dr.change {
                Ok(c) if c.abs() > 0.5 => format!(
                    "Warning: {}: its pulleys moved; the belt would have to be {:.1} mm {} and Lock Belt Length keeps it (Edit {title} to rebuild it)",
                    dr.name,
                    c.abs(),
                    if c > 0.0 { "longer" } else { "shorter" }
                ),
                Ok(_) => continue,
                Err(e) => format!(
                    "Warning: {}: its pulleys moved and {e} (Edit {title} to rebuild it)",
                    dr.name
                ),
            };
            said.get_or_insert(Err(text));
        }
        if let Some(w) = said {
            self.drive_warning = Some(w.clone().unwrap_or_else(|e| e));
            self.file_status = Some(w);
        }
        if rebuilds.is_empty() {
            return;
        }
        let jobs: Vec<(bd::Rebuild, crate::design::Element)> = rebuilds
            .iter()
            .filter_map(|(d, e)| Some((d.rebuild.clone()?, e.clone())))
            .collect();
        // No Undo step of its own: the parts join the change that moved
        // the shafts (the job's result is dropped if another came since).
        self.parts_job(
            "Belt",
            move || jobs.iter().map(|(rb, e)| bd::band_for(e, rb)).collect(),
            move |app, bands| {
                let bands = match bands {
                    Ok(b) => b,
                    Err(e) => {
                        app.file_status = Some(Err(format!(
                            "Warning: a belt's pulleys moved and {e} (Edit the drive to rebuild it)"
                        )));
                        return;
                    }
                };
                app.belts_followed(asm_id, rebuilds, bands);
            },
        );
    }

    /// The bands made on the worker go in: each drive's moving member
    /// moves to keep the length, its band is replaced (on a copy, so a
    /// failure changes nothing), then one solve moves the pulleys.
    fn belts_followed(
        &mut self,
        asm_id: crate::document::DocumentId,
        rebuilds: Vec<(crate::assembly::belt_drive::Drift, crate::design::Element)>,
        bands: Vec<crate::part::PartDocument>,
    ) {
        use crate::assembly::belt_drive as bd;
        if self.part_id != asm_id {
            return;
        }
        let mut said: Option<Result<String, String>> = None;
        let mut moved_seats = false;
        for ((dr, _), band) in rebuilds.into_iter().zip(bands) {
            let Some(rb) = dr.rebuild.clone() else {
                continue;
            };
            let mut trial = self.project.clone();
            if let Err(e) = bd::follow_with(&mut trial, asm_id, &dr, Some(band)) {
                said = Some(Err(format!(
                    "Warning: {}: its pulleys moved and {e} (Edit {} to rebuild it)",
                    dr.name,
                    drive_title(&dr.command)
                )));
                continue;
            }
            self.project = trial;
            self.scene_dirty = true;
            moved_seats |= rb.moved.is_some();
            let text = match (&rb.note, &rb.moved) {
                (Some(n), _) => Err(format!("Warning: {}: its pulleys moved; {n}", dr.name)),
                (None, Some(m)) => Ok(format!(
                    "{}: follows its pulleys; {} moved to keep {:.1} mm",
                    dr.name,
                    member_name(which_of_command(&dr.command), false, m.member),
                    rb.length
                )),
                (None, None) => Ok(format!(
                    "{}: follows its pulleys ({:.1} mm)",
                    dr.name, rb.length
                )),
            };
            // A warning wins over a plain message.
            if said.as_ref().is_none_or(|s| s.is_ok()) {
                said = Some(text);
            }
        }
        if moved_seats {
            // The moved pulleys follow their seats.
            self.asm_solve_once(None);
        }
        if let Some(w) = said {
            self.drive_warning = Some(w.clone().unwrap_or_else(|e| e));
            self.file_status = Some(w);
        }
    }

    /// Each belt or chain drive's seat coordinate systems in the active
    /// assembly, found again only when the assembly changes (rule 20).
    pub(super) fn drive_seat_map(&mut self) -> super::assembly::DriveSeats {
        let Some(a) = self.assembly() else {
            return Default::default();
        };
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            crate::assembly::browser::key(a, None).hash(&mut h);
            a.motion.links.len().hash(&mut h);
            self.part_id.hash(&mut h);
            h.finish()
        };
        if let Some((k, v)) = &self.asm.drive_seats
            && *k == key
        {
            return v.clone();
        }
        let v = std::rc::Rc::new(crate::assembly::belt_drive::drive_seats(&self.project, a));
        self.asm.drive_seats = Some((key, v.clone()));
        v
    }

    /// Under a drive's belt in the browser: the folder of the coordinate
    /// systems its pulleys and tensioner arms stand on (hidden seats, kept
    /// out of the assembly's own work features).
    pub(super) fn drive_seats_folder(&mut self, ui: &mut egui::Ui, occ: u32) {
        let map = self.drive_seat_map();
        let Some((_, ids)) = map.iter().find(|(b, _)| *b == occ) else {
            return;
        };
        let ids = ids.clone();
        egui::CollapsingHeader::new(super::i18n::tr("Seats"))
            .id_salt(("belt_seats", occ))
            .default_open(false)
            .show(ui, |ui| {
                self.asm_work_rows(ui, &|id| ids.iter().any(|x| x == id));
            })
            .header_response
            .on_hover_text(super::i18n::tr(
                "The coordinate systems the drive's pulleys and tensioner arms stand on",
            ));
    }

    /// Edit of a drive: the panel keeps the drive's plane and shows each
    /// pulley's shaft read back from its seat, so a shaft moved since is
    /// found where it is now.
    pub(super) fn belt_edit_picks(&self, d: &mut super::part_planned::PartDialog) {
        let Some(which) = which_of(d) else {
            return;
        };
        let Ok(Some(old)) = self.belt_old_drive(which, d) else {
            return;
        };
        d.belt.ensure();
        d.belt.edit_frame = Some(old.frame);
        for (i, (axis, plane)) in old.seats.iter().enumerate() {
            if let Some(a) = axis
                && i < d.belt.rows.len()
            {
                d.belt.shafts[i] = Some((self.geom_label(a), a.clone()));
                d.belt.rows[i].place = Place::Geometry;
                if let Some(p) = plane
                    && d.ref_of("plane").is_none()
                {
                    d.set_ref("plane", self.geom_label(p), p.clone());
                }
            }
        }
        // Rows on shafts propose their place again, not their bore.
        for i in 0..d.belt.rows.len() {
            if let Some(g) = d.belt.shaft_of(i) {
                d.belt.proposed[i] = format!("{g:?}|");
            }
        }
        d.belt.shown = None;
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

    /// The pages' defaults as values, with overrides and a pulley list.
    struct Panel {
        nums: HashMap<(usize, &'static str), f64>,
        idx: HashMap<(usize, &'static str), usize>,
        checks: HashMap<(usize, &'static str), bool>,
        rows: Option<Vec<layout::Row>>,
    }

    impl Panel {
        fn of(pages: &[Page]) -> Self {
            let mut p = Panel {
                nums: HashMap::new(),
                idx: HashMap::new(),
                checks: HashMap::new(),
                rows: None,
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

        fn list(&mut self) -> &mut Vec<layout::Row> {
            self.rows.get_or_insert_with(|| layout::default_rows(400.0))
        }

        fn kind(&self, which: Which) -> DriveKind {
            drive_kind(which, self).unwrap().0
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
        fn rows(&self) -> Option<Vec<layout::Row>> {
            self.rows.clone()
        }
    }

    const ALL: [(Which, &[Page]); 3] = [
        (Which::VBelt, V_PAGES),
        (Which::Sync, SYNC_PAGES),
        (Which::Chain, CHAIN_PAGES),
    ];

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

    /// Add Idler makes a three-pulley drive on the belt's back; Flip puts
    /// it inside the loop; switching the belt changes the sizes at once; a
    /// too small pulley warns, never refuses.
    #[test]
    fn idler_and_modes() {
        let mut p = Panel::of(V_PAGES);
        let kind = p.kind(Which::VBelt);
        let (k, idler) = layout::new_idler(kind, p.list());
        p.list().insert(k, idler);
        let (d, warn) = drive_of(Which::VBelt, &p).unwrap();
        assert_eq!(d.members.len(), 3);
        assert!(d.members[k].flat && d.members[k].back, "{:?}", d.members);
        assert!(warn.is_empty(), "{warn:?}");
        d.path().unwrap();
        layout::flip(kind, p.list(), k);
        let (inside, _) = drive_of(Which::VBelt, &p).unwrap();
        assert!(inside.members[k].flat && !inside.members[k].back);
        inside.path().unwrap();
        p.idx.insert((0, "Belt"), 3); // SPC
        let (d2, warn) = drive_of(Which::VBelt, &p).unwrap();
        assert!(d2.members[0].size >= 224.0, "{:?}", d2.members[0]);
        assert!(warn.is_empty(), "{warn:?}");
        p.list()[0].size = 100.0;
        let (_, warn) = drive_of(Which::VBelt, &p).unwrap();
        assert_eq!(warn.len(), 1, "{warn:?}");
    }

    /// An idler changes the length a little: pulley 2 moves a little to
    /// reach the standard length, on either side of the belt.
    #[test]
    fn an_idler_keeps_the_centre_distance() {
        for (which, pages) in ALL {
            for back in [true, false] {
                let mut p = Panel::of(pages);
                let kind = p.kind(which);
                let (k, idler) = layout::new_idler(kind, p.list());
                p.list().insert(k, idler);
                if !back {
                    layout::flip(kind, p.list(), k);
                }
                let (d, _, _, _) = sized(which, &p).unwrap();
                let i = (1..d.members.len()).find(|&i| !d.members[i].flat).unwrap();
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

    /// Four pulleys, one of them on the belt's back, and a tensioner on an
    /// arm: the arm turns until the belt has a standard length, the results
    /// list every member and the back pulley turns the other way.
    #[test]
    fn four_pulleys_and_a_tensioner() {
        for (which, pages) in ALL {
            let mut p = Panel::of(pages);
            let kind = p.kind(which);
            let rows = p.list();
            rows[1].place = layout::Place::Coordinates;
            let (j, r) = layout::new_pulley(kind, rows);
            rows.insert(j, r);
            let (k, mut t) = layout::new_idler(kind, rows);
            t.place = layout::Place::Rotation;
            rows.insert(k, t);
            // A length a little longer than the drive's as it stands (an
            // arm's reach is short: a standard length may lie past it).
            let (d0, ..) = drive_of(which, &p).unwrap();
            let l0 = d0.path().unwrap().length();
            match d0.kind {
                DriveKind::VBelt { .. } => {
                    p.nums.insert((0, "Datum Length"), (l0 + 4.0).round());
                }
                DriveKind::Sync { profile, .. } => {
                    p.nums
                        .insert((0, "Belt Teeth"), (l0 / profile.pitch).ceil());
                }
                DriveKind::Chain { size, .. } => {
                    p.idx.insert((0, "Chain Links"), 2);
                    let n = chain::links(size, &d0.path().unwrap(), &d0.teeth());
                    p.nums.insert((0, "Number of Chain Links"), n.ceil());
                }
            }
            let (d, value, path, warn) = sized(which, &p).unwrap();
            assert_eq!(d.members.len(), 4, "{which:?}");
            assert!(warn.is_empty(), "{which:?}: {warn:?}");
            // The arm kept its length.
            let c = d.members[k].center;
            let arm = (c[0] - t.pivot[0]).hypot(c[1] - t.pivot[1]);
            let arm0 = (t.at[0] - t.pivot[0]).hypot(t.at[1] - t.pivot[1]);
            assert!((arm - arm0).abs() < 1e-6, "{which:?}: {arm} {arm0}");
            match d.kind {
                DriveKind::VBelt { .. } => {
                    assert!((value - (l0 + 4.0).round()).abs() < 1e-6, "{value}");
                    assert!((path.length() - value).abs() < 1e-6);
                }
                DriveKind::Sync { profile, .. } => {
                    assert!((path.length() - value * profile.pitch).abs() < 1e-6);
                }
                DriveKind::Chain { size, .. } => {
                    let l = chain::links(size, &path, &d.teeth());
                    assert!((l - value).abs() < 1e-6, "{which:?}: {l}");
                }
            }
            assert!(
                d.ratio(k) < 0.0,
                "{which:?}: the back idler turns the other way"
            );
            results(which, &p).unwrap();
        }
    }

    /// The list survives the values stored with the parts, and a drive
    /// saved before the list (two pulleys, Center Distance and an idler on
    /// the back) opens as three rows with the idler where it was.
    #[test]
    fn the_list_is_stored_and_old_drives_convert() {
        let mut p = Panel::of(V_PAGES);
        let kind = p.kind(Which::VBelt);
        let (k, idler) = layout::new_idler(kind, p.list());
        p.list().insert(k, idler);
        p.list()[0].size = 112.0;
        let panel = BeltPanel {
            rows: p.rows.clone().unwrap(),
            standard: Some(3),
            ..Default::default()
        };
        let back = decode(Which::VBelt, &encode(&panel), &p);
        assert_eq!(back.rows, panel.rows);
        assert_eq!(back.standard, Some(3));
        use crate::design::ElementValue as V;
        let v = |label: &str, num: Option<f64>, check: Option<bool>| V {
            tab: 0,
            label: label.into(),
            num,
            index: None,
            check,
        };
        let old = vec![
            v("Center Distance", Some(500.0), None),
            v("Datum Diameter 1", Some(100.0), None),
            v("Bore 2", Some(30.0), None),
            v("Idler", None, Some(true)),
            v("On the Back", None, Some(true)),
            v("Idler Diameter", Some(60.0), None),
        ];
        let q = Panel::of(V_PAGES);
        let conv = decode(Which::VBelt, &old, &q);
        assert_eq!(conv.rows.len(), 3);
        assert_eq!(conv.rows[0].size, 100.0);
        assert_eq!(conv.rows[1].bore, 30.0);
        assert_eq!(conv.rows[1].at, [500.0, 0.0]);
        assert!(conv.rows[2].outside && conv.rows[2].kind == layout::Kind::Flat);
        assert_eq!(conv.rows[2].size, 60.0);
        let mut q = q;
        q.rows = Some(conv.rows);
        let (d, _) = drive_of(Which::VBelt, &q).unwrap();
        d.path().unwrap();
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

    /// Pulleys standing still (on picked shafts, or typed) keep the
    /// centres: no pulley moves, and a length no belt has warns (OK is never
    /// blocked).
    #[test]
    fn fixed_pulleys_keep_the_centres() {
        for (which, pages) in ALL {
            let mut p = Panel::of(pages);
            p.list()[1].place = layout::Place::Geometry;
            p.list()[1].at = [412.3, 0.0];
            let (drive, value, path, warn) = sized(which, &p).unwrap();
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
            p.list()[0].bore = 60.0;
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
