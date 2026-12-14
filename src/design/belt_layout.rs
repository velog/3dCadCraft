//! The pulley list of a belt or chain drive (spec 6.2-design-calculators
//! §3.8, Inventor's pulley list on the Design tab): any number of rows in
//! travel order, the first driving; each row a grooved (toothed, sprocket) or
//! flat pulley, inside the belt's loop or on its back, and a placement —
//! fixed by coordinates, fixed by geometry (a picked shaft), free sliding,
//! controlled sliding along a direction, or rotation driven (a tensioner arm
//! about a centre). The last sliding row is what moves to meet the belt's
//! length. Plane geometry only (`super::belt`), GUI-free.

use super::belt::{self, P2, Path};
use super::belt_model::{Drive, DriveKind, Member};

/// What a row holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A grooved V-pulley, a toothed pulley or a sprocket (the drive's own).
    Pulley,
    /// A flat pulley: an idler (power 0).
    Flat,
}

/// Where a row's pulley stands and how it moves (Inventor's placement
/// types).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// At X / Y in the drive's plane.
    Coordinates,
    /// On a picked shaft (its axis where it crosses the drive's plane).
    Geometry,
    /// Slides along the line from the driver through its point to meet the
    /// belt's length.
    FreeSliding,
    /// Slides along a direction of its own (an angle in the drive's plane).
    ControlledSliding,
    /// Turns on an arm about a centre (a tensioner) to meet the length.
    Rotation,
}

impl Place {
    /// Every placement, in the panel's order.
    pub const ALL: [Place; 5] = [
        Place::Coordinates,
        Place::Geometry,
        Place::FreeSliding,
        Place::ControlledSliding,
        Place::Rotation,
    ];

    /// Its name in the panel (Inventor's).
    pub fn name(self) -> &'static str {
        match self {
            Place::Coordinates => "Fixed by Coordinates",
            Place::Geometry => "Fixed by Geometry",
            Place::FreeSliding => "Free Sliding",
            Place::ControlledSliding => "Controlled Sliding",
            Place::Rotation => "Rotation Driven",
        }
    }

    /// Whether it moves to meet the belt's length.
    pub fn moves(self) -> bool {
        matches!(
            self,
            Place::FreeSliding | Place::ControlledSliding | Place::Rotation
        )
    }

    /// Its index in [`Place::ALL`].
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}

/// What stands for a row's pulley in the assembly (Inventor's pulley
/// source on the Design tab).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// A new part (pulley, idler or sprocket) placed and linked.
    #[default]
    Component,
    /// A part already in the assembly, picked by its cylindrical face or
    /// circular edge: it stands where it is, is linked and checked; nothing
    /// is made for it.
    Existing,
    /// Calculation only: no part, no BOM row; the belt still runs round it.
    Virtual,
}

impl Source {
    /// Every source, in the panel's order.
    pub const ALL: [Source; 3] = [Source::Component, Source::Existing, Source::Virtual];

    /// Its name in the panel (Inventor's).
    pub fn name(self) -> &'static str {
        match self {
            Source::Component => "Component",
            Source::Existing => "Existing",
            Source::Virtual => "Virtual",
        }
    }

    /// Its index in [`Source::ALL`].
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// Whether a part is made for it.
    pub fn makes_part(self) -> bool {
        self == Source::Component
    }
}

/// One row of the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// Grooved (toothed) or flat.
    pub kind: Kind,
    /// On the belt's back (outside the loop).
    pub outside: bool,
    /// Datum diameter (mm), teeth, or a flat pulley's diameter (mm); 0 or
    /// less: automatic.
    pub size: f64,
    /// Bore, mm (0: none).
    pub bore: f64,
    /// Its placement.
    pub place: Place,
    /// Its centre (a sliding or turning row: where it starts), mm.
    pub at: P2,
    /// Controlled sliding: the direction's angle from X, degrees.
    pub angle: f64,
    /// Rotation driven: the arm's centre, mm.
    pub pivot: P2,
    /// What stands for it in the assembly.
    pub source: Source,
}

impl Row {
    /// A pulley at `at`, fixed by coordinates, automatic size.
    pub fn pulley(at: P2) -> Self {
        Row {
            kind: Kind::Pulley,
            outside: false,
            size: 0.0,
            bore: 20.0,
            place: Place::Coordinates,
            at,
            angle: 0.0,
            pivot: [at[0], at[1] - 100.0],
            source: Source::Component,
        }
    }

    /// A flat idler at `at`.
    pub fn idler(at: P2, outside: bool) -> Self {
        Row {
            kind: Kind::Flat,
            outside,
            bore: 10.0,
            ..Row::pulley(at)
        }
    }
}

/// A new drive's rows: the driver at the origin and a pulley at `c` on +X
/// that slides freely to the belt's length.
pub fn default_rows(c: f64) -> Vec<Row> {
    let mut second = Row::pulley([c, 0.0]);
    second.place = Place::FreeSliding;
    second.bore = 25.0;
    vec![Row::pulley([0.0, 0.0]), second]
}

/// The default size of a pulley when its row is on automatic: the smallest
/// that keeps a belt in its maker's limits (twice that for a driven pulley),
/// and in any case large enough round its bore (our proportion, no source's:
/// the pitch circle at least two bores and the rim's depth).
pub fn default_size(kind: &DriveKind, second: bool, bore: f64) -> f64 {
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

/// The size a row takes from an existing pulley's picked diameter `d`
/// (mm, its cylindrical face or rim): a flat pulley's or V-pulley's diameter
/// as it is (the datum within the groove's depth of the rim: the user
/// corrects it when known), a toothed pulley's or sprocket's teeth from the
/// pitch circle nearest that diameter.
pub fn size_from_diameter(kind: &DriveKind, row_kind: Kind, d: f64) -> f64 {
    let d = d.max(0.0);
    if row_kind == Kind::Flat {
        return (d * 100.0).round() / 100.0;
    }
    match kind {
        DriveKind::VBelt { .. } => (d * 100.0).round() / 100.0,
        DriveKind::Sync { profile, .. } => (std::f64::consts::PI * d / profile.pitch)
            .round()
            .max(f64::from(profile.min_teeth.min(10))),
        DriveKind::Chain { size, .. } => {
            // Pitch diameter p / sin(180° / z) = d.
            let z = std::f64::consts::PI / (size.pitch / d.max(size.pitch)).clamp(-1.0, 1.0).asin();
            z.round().max(6.0)
        }
    }
}

/// The sizes the rows take: their own, else automatic — the first grooved
/// row the smallest good size, every other grooved row twice it (a 1 : 2
/// drive), a flat pulley the first pulley's pitch diameter (bending on the
/// back fatigues a belt: not smaller than the small pulley).
pub fn sizes(kind: &DriveKind, rows: &[Row]) -> Vec<f64> {
    let first = rows.iter().position(|r| r.kind == Kind::Pulley);
    let s1 = first.map(|f| {
        let r = &rows[f];
        if r.size > 0.0 {
            r.size
        } else {
            default_size(kind, false, r.bore)
        }
    });
    let pitch1 = s1.map_or(50.0, |s| {
        let probe = Drive {
            kind: *kind,
            members: vec![Member {
                center: [0.0, 0.0],
                size: s,
                flat: false,
                back: false,
                bore: 0.0,
            }],
        };
        2.0 * probe.pitch_radius(0)
    });
    rows.iter()
        .enumerate()
        .map(|(i, r)| {
            if r.size > 0.0 {
                return r.size;
            }
            match r.kind {
                Kind::Flat => {
                    let need = 2.0 * r.bore.max(0.0) + 10.0;
                    ((pitch1.max(need)) / 5.0).ceil() * 5.0
                }
                Kind::Pulley if Some(i) == first => s1.unwrap_or(0.0),
                Kind::Pulley => default_size(kind, true, r.bore).max(2.0 * s1.unwrap_or(0.0)),
            }
        })
        .collect()
}

/// The drive the rows describe, every pulley where its row stands.
pub fn drive(kind: DriveKind, rows: &[Row]) -> Drive {
    let s = sizes(&kind, rows);
    Drive {
        kind,
        members: rows
            .iter()
            .zip(s)
            .map(|(r, size)| Member {
                center: r.at,
                size,
                flat: r.kind == Kind::Flat,
                back: r.outside,
                bore: r.bore.max(0.0),
            })
            .collect(),
    }
}

/// The row that moves to meet the belt's length: the last sliding or
/// turning one (`None`: every pulley is fixed and the belt takes the length
/// they give).
pub fn mover(rows: &[Row]) -> Option<usize> {
    rows.iter().rposition(|r| r.place.moves())
}

/// Moves member `i` of `drive` along its row's way until the belt is
/// `target` long.
pub fn meet_length(drive: &mut Drive, rows: &[Row], i: usize, target: f64) -> Result<(), String> {
    let r = rows.get(i).ok_or("no such pulley")?;
    let ps = drive.pulleys();
    let c = drive.members[i].center;
    match r.place {
        Place::Rotation => {
            let t = belt::turn_to_length(&ps, i, r.pivot, target)?;
            let v = [c[0] - r.pivot[0], c[1] - r.pivot[1]];
            let (s, co) = t.sin_cos();
            drive.members[i].center = [
                r.pivot[0] + co * v[0] - s * v[1],
                r.pivot[1] + s * v[0] + co * v[1],
            ];
        }
        _ => {
            let dir = slide_direction(drive, rows, i);
            let s = belt::slide_to_length(&ps, i, dir, target)?;
            drive.members[i].center = [c[0] + dir[0] * s, c[1] + dir[1] * s];
        }
    }
    Ok(())
}

/// The way member `i` slides: its own direction (Controlled Sliding), else
/// away from the driver (from the second pulley for the driver itself).
pub fn slide_direction(drive: &Drive, rows: &[Row], i: usize) -> P2 {
    if let Some(r) = rows.get(i)
        && r.place == Place::ControlledSliding
    {
        let a = r.angle.to_radians();
        return [a.cos(), a.sin()];
    }
    let from = if i == 0 { 1 } else { 0 };
    let (a, b) = (
        drive.members.get(from).map_or([0.0, 0.0], |m| m.center),
        drive.members[i].center,
    );
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]);
    if l < 1e-9 {
        [1.0, 0.0]
    } else {
        [d[0] / l, d[1] / l]
    }
}

/// Where member `i` presses the span its neighbours would have without it,
/// from inside the loop or from its back (`outside`), `deflection` mm past
/// the straight span, at the foot of its present centre on that span (kept
/// between a tenth and nine tenths of it). `None`: the other pulleys make
/// no belt.
pub fn press_on_span(drive: &Drive, i: usize, outside: bool, deflection: f64) -> Option<P2> {
    let n = drive.members.len();
    if n < 3 || i >= n {
        return None;
    }
    let rest = Drive {
        kind: drive.kind,
        members: (1..n).map(|k| drive.members[(i + k) % n]).collect(),
    };
    let p = rest.path().ok()?;
    let s = p.spans[n - 2];
    let mut me = drive.clone();
    me.members[i].back = outside;
    let r = me.pitch_radius(i);
    let c = drive.members[i].center;
    let d = [s.to[0] - s.from[0], s.to[1] - s.from[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 1e-12 {
        (((c[0] - s.from[0]) * d[0] + (c[1] - s.from[1]) * d[1]) / l2).clamp(0.1, 0.9)
    } else {
        0.5
    };
    let on = [s.from[0] + t * d[0], s.from[1] + t * d[1]];
    let k = if outside {
        r - deflection
    } else {
        deflection - r
    };
    Some([on[0] + s.normal[0] * k, on[1] + s.normal[1] * k])
}

/// A tensioner arm's centre for member `i`: beside it along the span it
/// presses (so turning the arm pushes it into the belt or lets it out), at
/// twice its radius and at least 40 mm; with no such span (two pulleys)
/// square to its sliding way, so the arm swings it along that way.
pub fn arm_pivot(drive: &Drive, rows: &[Row], i: usize) -> P2 {
    let c = drive.members[i].center;
    let l = (2.0 * drive.pitch_radius(i)).max(40.0);
    let n = drive.members.len();
    if n >= 3 {
        let rest = Drive {
            kind: drive.kind,
            members: (1..n).map(|k| drive.members[(i + k) % n]).collect(),
        };
        if let Ok(p) = rest.path() {
            let s = p.spans[n - 2];
            let d = [s.to[0] - s.from[0], s.to[1] - s.from[1]];
            let dl = d[0].hypot(d[1]);
            if dl > 1e-9 {
                return [c[0] + d[0] / dl * l, c[1] + d[1] / dl * l];
            }
        }
    }
    let d = slide_direction(drive, rows, i);
    [c[0] - d[1] * l, c[1] + d[0] * l]
}

/// A pressing pulley's deflection: a tenth of its radius, 2 … 10 mm.
pub fn deflection_for(radius: f64) -> f64 {
    (0.1 * radius).clamp(2.0, 10.0)
}

/// Turns row `i` to the other side of the belt (the Flip button): a pulley
/// between two others is moved across its span so it presses the belt from
/// the new side; the driver and a two-pulley drive only change the flag.
pub fn flip(kind: DriveKind, rows: &mut [Row], i: usize) {
    let Some(r) = rows.get(i).copied() else {
        return;
    };
    let out = !r.outside;
    let d = drive(kind, rows);
    let mut probe = d.clone();
    probe.members[i].back = out;
    let defl = deflection_for(probe.pitch_radius(i));
    if let Some(at) = press_on_span(&d, i, out, defl) {
        rows[i].at = at;
        if rows[i].place == Place::Rotation {
            // The arm keeps its length: its centre follows the pulley.
            rows[i].pivot = [r.pivot[0] + at[0] - r.at[0], r.pivot[1] + at[1] - r.at[1]];
        }
    }
    rows[i].outside = out;
}

/// A new idler for the rows: on the back of the longest span, pressing it
/// a little, after that span's first pulley (Inventor's Add of a flat
/// pulley; the user moves it after).
pub fn new_idler(kind: DriveKind, rows: &[Row]) -> (usize, Row) {
    let d = drive(kind, rows);
    let n = rows.len();
    let Ok(p) = d.path() else {
        let at = rows
            .last()
            .map_or([0.0, 100.0], |r| [r.at[0], r.at[1] + 150.0]);
        return (n, Row::idler(at, false));
    };
    let k = (0..n)
        .max_by(|a, b| p.spans[*a].length().total_cmp(&p.spans[*b].length()))
        .unwrap_or(0);
    let s = p.spans[k];
    let mid = [(s.from[0] + s.to[0]) / 2.0, (s.from[1] + s.to[1]) / 2.0];
    let mut rows2 = rows.to_vec();
    let mut idler = Row::idler(mid, true);
    rows2.insert(k + 1, idler);
    let dd = drive(kind, &rows2);
    let r = dd.pitch_radius(k + 1);
    let defl = deflection_for(r);
    idler.at = [
        mid[0] + s.normal[0] * (r - defl),
        mid[1] + s.normal[1] * (r - defl),
    ];
    rows2[k + 1] = idler;
    idler.pivot = arm_pivot(&drive(kind, &rows2), &rows2, k + 1);
    (k + 1, idler)
}

/// A new grooved pulley for the rows: below the drive (else above, right or
/// left of it), far enough from the others for the belt to run round it, put
/// in the list where the belt runs round it the shortest way (its place in
/// travel order); returns that index and the row.
pub fn new_pulley(kind: DriveKind, rows: &[Row]) -> (usize, Row) {
    let d = drive(kind, rows);
    let n = rows.len().max(1) as f64;
    let cx = rows.iter().map(|r| r.at[0]).sum::<f64>() / n;
    let cy = rows.iter().map(|r| r.at[1]).sum::<f64>() / n;
    let edge = |dir: usize, sign: f64| {
        let v = (0..rows.len())
            .map(|i| sign * rows[i].at[dir] + d.pitch_radius(i))
            .fold(f64::MIN, f64::max);
        if v.is_finite() { v } else { 0.0 }
    };
    let mut r = Row::pulley([cx, 0.0]);
    let mut rows2 = rows.to_vec();
    rows2.push(r);
    let rr = drive(kind, &rows2).pitch_radius(rows.len());
    let gap = 2.5 * rr + 50.0;
    // Below the drive first, then above, right, left: the first place the
    // belt can run round, at the place in the list that keeps it shortest.
    let places = [
        [cx, -(edge(1, -1.0) + gap)],
        [cx, edge(1, 1.0) + gap],
        [edge(0, 1.0) + gap, cy],
        [-(edge(0, -1.0) + gap), cy],
    ];
    for at in places {
        r.at = at;
        r.pivot = [at[0], at[1] - 100.0];
        let best = (1..=rows.len())
            .filter_map(|k| {
                let mut t = rows.to_vec();
                t.insert(k, r);
                let l = drive(kind, &t).path().ok()?.length();
                Some((k, l))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((k, _)) = best {
            return (k, r);
        }
    }
    r.at = places[0];
    r.pivot = [r.at[0], r.at[1] - 100.0];
    (rows.len(), r)
}

/// Messages about the rows that never block OK: what the belt cannot do
/// over a pulley's side, a flat driver.
pub fn warnings(kind: &DriveKind, rows: &[Row]) -> Vec<String> {
    let mut out = Vec::new();
    if rows.first().is_some_and(|r| r.kind == Kind::Flat) {
        out.push("pulley 1 drives: a flat pulley cannot drive the belt, make it grooved".into());
    }
    if !rows.iter().any(|r| r.kind == Kind::Pulley) {
        out.push("at least one pulley must be grooved (toothed)".into());
    }
    for (i, r) in rows.iter().enumerate() {
        if r.kind != Kind::Pulley || !r.outside {
            continue;
        }
        match kind {
            DriveKind::VBelt { .. } => out.push(format!(
                "pulley {}: a V-belt runs on its back only over a flat pulley",
                i + 1
            )),
            DriveKind::Sync { .. } => out.push(format!(
                "pulley {}: a toothed pulley on the belt's back needs a double-sided belt",
                i + 1
            )),
            DriveKind::Chain { .. } => {}
        }
    }
    let movers = rows.iter().filter(|r| r.place.moves()).count();
    if movers > 1 {
        out.push(format!(
            "{movers} pulleys slide: only the last one meets the belt's length, the others stay where they start"
        ));
    }
    out
}

/// The belt's length over the pulleys standing at `centres` (the same
/// radii and sides as `path`'s), mm: how a drive whose shafts moved would
/// need its belt (`Err`: the belt cannot run round them any more).
pub fn length_at(path: &Path, centres: &[P2]) -> Result<f64, String> {
    if centres.len() != path.pulleys.len() {
        return Err("the drive's pulleys changed".into());
    }
    let ps: Vec<belt::Pulley> = path
        .pulleys
        .iter()
        .zip(centres)
        .map(|(p, c)| belt::Pulley { center: *c, ..*p })
        .collect();
    Ok(belt::path(&ps)?.length())
}

/// The label a row's field is stored under (`design::ElementValue`s of the
/// Design tab): `Pulley <k> <field>`, k from 1.
pub fn value_key(k: usize, field: &str) -> String {
    format!("Pulley {} {field}", k + 1)
}

/// The Lock Belt Length option's label.
pub const LOCK: &str = "Lock Belt Length";

/// The pulley list as values stored with a drive's parts (read back by
/// [`rows_from_values`]).
pub fn rows_to_values(rows: &[Row]) -> Vec<crate::design::ElementValue> {
    use crate::design::ElementValue as V;
    let num = |label: String, n: f64| V {
        tab: 0,
        label,
        num: Some(n),
        index: None,
        check: None,
    };
    let mut out = vec![num("Pulleys".into(), rows.len() as f64)];
    for (k, r) in rows.iter().enumerate() {
        let key = |f: &str| value_key(k, f);
        out.push(V {
            index: Some(usize::from(r.kind == Kind::Flat)),
            num: None,
            ..num(key("Type"), 0.0)
        });
        out.push(V {
            check: Some(r.outside),
            num: None,
            ..num(key("Outside"), 0.0)
        });
        out.push(V {
            index: Some(r.place.index()),
            num: None,
            ..num(key("Placement"), 0.0)
        });
        if r.source != Source::Component {
            // Only when not a new part: drives saved before keep their values.
            out.push(V {
                index: Some(r.source.index()),
                num: None,
                ..num(key("Source"), 0.0)
            });
        }
        for (f, x) in [
            ("Size", r.size),
            ("Bore", r.bore),
            ("X", r.at[0]),
            ("Y", r.at[1]),
            ("Angle", r.angle),
            ("Pivot X", r.pivot[0]),
            ("Pivot Y", r.pivot[1]),
        ] {
            out.push(num(key(f), x));
        }
    }
    out
}

/// The pulley list stored with a drive's parts (`Pulleys` and the
/// `Pulley <k> …` values; `None`: a drive saved before the list).
pub fn rows_from_values(values: &[crate::design::ElementValue]) -> Option<Vec<Row>> {
    let get = |label: &str| values.iter().find(|x| x.tab == 0 && x.label == label);
    let num = |label: &str| get(label).and_then(|x| x.num);
    let idx = |label: &str| get(label).and_then(|x| x.index);
    let chk = |label: &str| get(label).and_then(|x| x.check);
    let n = num("Pulleys")? as usize;
    let mut rows = Vec::with_capacity(n);
    for k in 0..n {
        let key = |f: &str| value_key(k, f);
        let at = [num(&key("X")).unwrap_or(0.0), num(&key("Y")).unwrap_or(0.0)];
        rows.push(Row {
            kind: if idx(&key("Type")) == Some(1) {
                Kind::Flat
            } else {
                Kind::Pulley
            },
            outside: chk(&key("Outside")).unwrap_or(false),
            size: num(&key("Size")).unwrap_or(0.0),
            bore: num(&key("Bore")).unwrap_or(0.0),
            place: Place::ALL[idx(&key("Placement")).unwrap_or(0).min(4)],
            at,
            angle: num(&key("Angle")).unwrap_or(0.0),
            pivot: [
                num(&key("Pivot X")).unwrap_or(at[0]),
                num(&key("Pivot Y")).unwrap_or(at[1] - 100.0),
            ],
            source: Source::ALL[idx(&key("Source")).unwrap_or(0).min(2)],
        });
    }
    Some(rows)
}

/// Whether the values stored with a drive lock the belt's length.
pub fn locked(values: &[crate::design::ElementValue]) -> bool {
    values
        .iter()
        .find(|x| x.tab == 0 && x.label == LOCK)
        .and_then(|x| x.check)
        .unwrap_or(false)
}

/// Why the rows make no belt, by row: the path's fault (`belt::Fault`, rows
/// in list order) — `None` when the belt runs round them.
pub fn fault(kind: DriveKind, rows: &[Row]) -> Option<belt::Fault> {
    belt::path_or_fault(&drive(kind, rows).pulleys()).err()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::belt::{sync_profile, v_section};
    use crate::design::chain::chain;

    fn vkind() -> DriveKind {
        DriveKind::VBelt {
            section: v_section("SPA").unwrap_or_else(|| panic!("SPA")),
            belts: 1,
        }
    }

    /// A row's source survives the stored values; a Component row stores
    /// none (drives saved before read as they were); an existing pulley's
    /// size comes from its picked diameter.
    #[test]
    fn sources_are_stored_and_sizes_come_from_a_pick() {
        let mut rows = default_rows(300.0);
        let plain = rows_to_values(&rows);
        assert!(!plain.iter().any(|v| v.label.ends_with("Source")));
        rows[0].source = Source::Existing;
        rows[1].source = Source::Virtual;
        let back = rows_from_values(&rows_to_values(&rows)).unwrap_or_else(|| panic!("rows"));
        assert_eq!(back, rows);
        assert_eq!(
            rows_from_values(&plain).map(|r| r[0].source),
            Some(Source::Component)
        );
        assert!(!Source::Existing.makes_part() && Source::Component.makes_part());
        assert_eq!(size_from_diameter(&vkind(), Kind::Pulley, 125.004), 125.0);
        let sync = DriveKind::Sync {
            profile: sync_profile("5M").unwrap_or_else(|| panic!("5M")),
            width: 15.0,
        };
        // 5 mm pitch: a Ø63.66 pitch circle has 40 teeth.
        assert_eq!(size_from_diameter(&sync, Kind::Pulley, 63.66), 40.0);
        let ch = DriveKind::Chain {
            size: chain("08B").unwrap_or_else(|| panic!("08B")),
            strands: 1,
        };
        // 12.7 mm pitch, 19 teeth: d = p / sin(180° / z) = 77.16 mm.
        assert_eq!(size_from_diameter(&ch, Kind::Pulley, 77.16), 19.0);
        assert_eq!(size_from_diameter(&ch, Kind::Flat, 50.0), 50.0);
    }

    /// Four pulleys round a rectangle: a belt, each pulley's ratio by its
    /// size, the free-sliding one moved to the target length along the line
    /// from the driver.
    #[test]
    fn four_pulleys_and_a_free_slide() {
        let mut rows = vec![
            Row::pulley([0.0, 0.0]),
            Row::pulley([400.0, 0.0]),
            Row::pulley([400.0, -300.0]),
            Row::pulley([0.0, -300.0]),
        ];
        rows[2].place = Place::FreeSliding;
        let mut d = drive(vkind(), &rows);
        let l0 = d.path().unwrap_or_else(|e| panic!("{e}")).length();
        let i = mover(&rows).unwrap_or_else(|| panic!("no mover"));
        assert_eq!(i, 2);
        meet_length(&mut d, &rows, i, l0 + 40.0).unwrap_or_else(|e| panic!("{e}"));
        let l1 = d.path().unwrap_or_else(|e| panic!("{e}")).length();
        assert!((l1 - l0 - 40.0).abs() < 1e-6, "{l1}");
        // Moved along the line from the driver (0, 0) through (400, -300).
        let c = d.members[2].center;
        assert!((c[0] * 300.0 + c[1] * 400.0).abs() < 1e-6, "{c:?}");
        for k in 1..4 {
            let want = d.pitch_radius(0) / d.pitch_radius(k);
            assert!((d.ratio(k) - want).abs() < 1e-12);
        }
    }

    /// A tensioner arm: the idler turns about its centre until the belt is
    /// the length asked for, and stays on its arm.
    #[test]
    fn a_tensioner_arm_meets_the_length() {
        for kind in [
            vkind(),
            DriveKind::Sync {
                profile: sync_profile("5M").unwrap_or_else(|| panic!("5M")),
                width: 15.0,
            },
            DriveKind::Chain {
                size: chain("08B").unwrap_or_else(|| panic!("08B")),
                strands: 1,
            },
        ] {
            let mut rows = default_rows(400.0);
            rows[1].place = Place::Coordinates;
            let (k, mut idler) = new_idler(kind, &rows);
            idler.place = Place::Rotation;
            rows.insert(k, idler);
            let mut d = drive(kind, &rows);
            let p0 = d.path().unwrap_or_else(|e| panic!("{e}"));
            assert!(d.members[k].back && d.ratio(k) < 0.0);
            let target = p0.length() + 6.0;
            let i = mover(&rows).unwrap_or_else(|| panic!("no mover"));
            assert_eq!(i, k);
            meet_length(&mut d, &rows, i, target).unwrap_or_else(|e| panic!("{e}"));
            let l = d.path().unwrap_or_else(|e| panic!("{e}")).length();
            assert!((l - target).abs() < 1e-6, "{kind:?}: {l}");
            let arm = |c: P2| (c[0] - idler.pivot[0]).hypot(c[1] - idler.pivot[1]);
            assert!((arm(d.members[k].center) - arm(idler.at)).abs() < 1e-9);
            assert!(d.members[k].center != idler.at);
        }
    }

    /// Flip puts a pulley between two others on the belt's other side,
    /// pressing it there; its turn reverses.
    #[test]
    fn flip_moves_the_pulley_across_its_span() {
        let mut rows = default_rows(400.0);
        let (k, idler) = new_idler(vkind(), &rows);
        rows.insert(k, idler);
        let before = drive(vkind(), &rows);
        before.path().unwrap_or_else(|e| panic!("{e}"));
        assert!(before.ratio(k) < 0.0);
        flip(vkind(), &mut rows, k);
        assert!(!rows[k].outside);
        let after = drive(vkind(), &rows);
        let p = after.path().unwrap_or_else(|e| panic!("{e}"));
        assert!(after.ratio(k) > 0.0);
        assert!(p.wrap(k) > 0.01 && p.wrap(k) < std::f64::consts::PI);
        flip(vkind(), &mut rows, k);
        assert!(rows[k].outside);
        drive(vkind(), &rows)
            .path()
            .unwrap_or_else(|e| panic!("back again: {e}"));
    }

    /// A V-belt cannot run on its back over a grooved pulley: a warning, not
    /// a refusal; a flat driver warns too.
    #[test]
    fn impossible_sides_warn() {
        let mut rows = default_rows(400.0);
        assert!(warnings(&vkind(), &rows).is_empty());
        rows[1].outside = true;
        assert_eq!(warnings(&vkind(), &rows).len(), 1);
        rows[0].kind = Kind::Flat;
        assert_eq!(warnings(&vkind(), &rows).len(), 2);
    }

    /// A pulley added at the end makes a belt round three pulleys.
    #[test]
    fn an_added_pulley_makes_a_belt() {
        let mut rows = default_rows(400.0);
        let (k, r) = new_pulley(vkind(), &rows);
        rows.insert(k, r);
        let d = drive(vkind(), &rows);
        let p = d.path().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(p.pulleys.len(), 3);
        // In the path's own order (it turns a clockwise list round).
        let mut at: Vec<P2> = p.pulleys.iter().map(|q| q.center).collect();
        // The rightmost pulley moved further out lengthens the belt.
        let far = (0..at.len())
            .max_by(|a, b| at[*a][0].total_cmp(&at[*b][0]))
            .unwrap_or(0);
        at[far][0] += 20.0;
        let moved = length_at(&p, &at).unwrap_or_else(|e| panic!("{e}"));
        assert!(moved > p.length());
        // With an idler on the back, a new pulley still makes a belt.
        let (k, idler) = new_idler(vkind(), &rows);
        rows.insert(k, idler);
        let (k, r) = new_pulley(vkind(), &rows);
        rows.insert(k, r);
        drive(vkind(), &rows)
            .path()
            .unwrap_or_else(|e| panic!("{e}"));
    }

    /// The list stored with the parts reads back as it was, Lock Belt
    /// Length with it; a list the belt cannot run round names its rows.
    #[test]
    fn rows_round_trip_and_faults_name_rows() {
        let mut rows = default_rows(300.0);
        let (k, mut t) = new_idler(vkind(), &rows);
        t.place = Place::Rotation;
        t.pivot = [150.0, -80.0];
        rows.insert(k, t);
        let mut values = rows_to_values(&rows);
        assert!(!locked(&values));
        values.push(crate::design::ElementValue {
            tab: 0,
            label: LOCK.into(),
            num: None,
            index: None,
            check: Some(true),
        });
        assert_eq!(rows_from_values(&values), Some(rows.clone()));
        assert!(locked(&values));
        assert!(fault(vkind(), &rows).is_none());
        // The idler pushed into pulley 1.
        rows[k].at = rows[0].at;
        rows[k].at[0] += 1.0;
        let f = fault(vkind(), &rows).unwrap_or_else(|| panic!("no fault"));
        assert!(f.members.contains(&k) || f.members.contains(&0), "{f:?}");
    }
}
