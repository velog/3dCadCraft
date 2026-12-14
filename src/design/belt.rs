//! Belt drives (spec 6.2-design-calculators §3.8): the path of a belt round
//! any number of pulleys in one plane, the V-belt and synchronous belt sizes,
//! and their calculations.
//!
//! **Path.** Plane geometry: each pulley is a circle of its pitch (datum)
//! radius; the belt runs along the common tangent of each pulley and the
//! next, and round each pulley between its two tangent points. A pulley the
//! belt wraps from outside (the loop's inside) has a positive signed radius,
//! a back-side idler a negative one. For two pulleys the length agrees with
//! the open belt formula of *Machinery's Handbook* (Oberg and Jones, 1924
//! edition, public domain in the US), "Lengths of Open and Crossed Belts":
//! L = 2 C cos φ + π (D + d) / 2 + φ (D − d), sin φ = (D − d) / (2 C).
//!
//! **V-belts and friction.** D. S. Kimball, J. H. Barr, *Elements of Machine
//! Design*, Wiley 1909 (public domain), Chapter XII, §131: on the point of
//! slipping (t1 − z) / (t2 − z) = e^(μθ) (eq. 5–6), the effective pull
//! f = (t1 − z) (1 − e^(−μθ)) (eq. 8), z the centrifugal tension (eq. 2–3,
//! z = q v² with q the mass per length); §140: in a groove of angle θg the
//! friction is μ / sin(θg / 2) (Table XX).
//!
//! **Synchronous belts** transmit by teeth, not friction: the pull per width
//! the maker allows, reduced when fewer than six teeth are in mesh, and an
//! installation tension that keeps the slack side at (f − 1) × the pull
//! (Inventor's tension factor f, 1.1 … 1.3).
//!
//! Section sizes are the widely published single numbers of ISO 4184 / ISO
//! 4183 (classical and narrow V-belts and their grooves) and of the inch
//! (MXL … XH) and HTD (3M … 14M) synchronous belts: dimensions only, no text.
//! Lengths: Renard R40 preferred numbers (ISO 3), the series the standard
//! lengths follow.

use std::f64::consts::PI;

/// A point or vector in the drive's plane, mm.
pub type P2 = [f64; 2];

/// Whether `x` is a number above zero (NaN is not).
pub fn positive(x: f64) -> bool {
    x > 0.0
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}
fn mul(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}
fn len(a: P2) -> f64 {
    a[0].hypot(a[1])
}

/// One pulley (or sprocket) of a drive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulley {
    /// Centre in the drive's plane, mm.
    pub center: P2,
    /// Pitch (datum) radius, mm.
    pub radius: f64,
    /// The belt runs round its back (an idler outside the loop).
    pub back: bool,
}

impl Pulley {
    /// A pulley the belt wraps from outside.
    pub fn new(center: P2, radius: f64) -> Self {
        Self {
            center,
            radius,
            back: false,
        }
    }

    fn signed(&self) -> f64 {
        if self.back { -self.radius } else { self.radius }
    }
}

/// A straight span of the belt from one pulley to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// Where it leaves pulley `i`.
    pub from: P2,
    /// Where it reaches pulley `i + 1`.
    pub to: P2,
    /// The loop's outward normal along the span.
    pub normal: P2,
}

impl Span {
    /// Its length, mm.
    pub fn length(&self) -> f64 {
        len(sub(self.to, self.from))
    }
}

/// The belt's path: `spans[i]` runs from pulley `i` to pulley `i + 1` (the
/// last one back to the first), `wraps[i]` is the angle on pulley `i`.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    /// The pulleys in travel order.
    pub pulleys: Vec<Pulley>,
    /// The straight spans.
    pub spans: Vec<Span>,
    /// The signed turn on each pulley (radians, positive counter-clockwise):
    /// its absolute value is the arc of contact.
    pub sweeps: Vec<f64>,
}

impl Path {
    /// The arc of contact on pulley `i`, radians.
    pub fn wrap(&self, i: usize) -> f64 {
        self.sweeps[i].abs()
    }

    /// The length of the pitch line, mm.
    pub fn length(&self) -> f64 {
        self.spans.iter().map(Span::length).sum::<f64>()
            + self
                .pulleys
                .iter()
                .zip(&self.sweeps)
                .map(|(p, s)| p.radius * s.abs())
                .sum::<f64>()
    }

    /// The angle where the belt arrives on pulley `i` and its sweep: the arc
    /// runs from `start` by `sweep` (positive counter-clockwise).
    pub fn arc(&self, i: usize) -> (f64, f64) {
        let n = self.pulleys.len();
        let prev = &self.spans[(i + n - 1) % n];
        let mut nv = prev.normal;
        if self.pulleys[i].back {
            nv = mul(nv, -1.0);
        }
        (nv[1].atan2(nv[0]), self.sweeps[i])
    }

    /// The same path moved out by `o` (mm) along the loop's outward normal:
    /// the belt's outer (o > 0) or inner (o < 0) face.
    pub fn offset(&self, o: f64) -> Result<Path, String> {
        let pulleys: Vec<Pulley> = self
            .pulleys
            .iter()
            .map(|p| {
                let a = p.signed() + o;
                Pulley {
                    center: p.center,
                    radius: a.abs(),
                    back: a < 0.0,
                }
            })
            .collect();
        for (p, q) in pulleys.iter().zip(&self.pulleys) {
            if p.back != q.back || p.radius < 1e-6 {
                return Err(format!(
                    "the belt ({:.1} mm thick) is too thick for a Ø{:.1} pulley",
                    o.abs(),
                    2.0 * q.radius
                ));
            }
        }
        path(&pulleys)
    }
}

/// The counter-clockwise angle from `a` to `b` in [0, 2π).
fn ccw(a: P2, b: P2) -> f64 {
    let t = (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]);
    if t < -1e-12 { t + 2.0 * PI } else { t.max(0.0) }
}

/// Why the belt cannot run round its pulleys, and which pulleys (indices
/// of the list given, so a list running clockwise names the same rows).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// What is wrong.
    pub kind: FaultKind,
    /// The pulleys concerned (0-based, in the caller's order).
    pub members: Vec<usize>,
}

/// The kinds of [`Fault`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultKind {
    /// Fewer than two pulleys.
    TooFew,
    /// A pulley without a positive diameter or a finite centre.
    Size,
    /// Two neighbours share a centre.
    SameCentre,
    /// Two neighbours overlap: no span between them.
    Overlap,
    /// A pulley on the belt's back does not press on it.
    Misses,
    /// The order makes no loop.
    Order,
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let k = |i: usize| self.members.get(i).map_or(0, |m| m + 1);
        match self.kind {
            FaultKind::TooFew => write!(f, "a drive needs at least two pulleys"),
            FaultKind::Size => write!(f, "every pulley needs a positive diameter"),
            FaultKind::SameCentre => write!(f, "pulleys {} and {} share a centre", k(0), k(1)),
            FaultKind::Overlap => write!(
                f,
                "pulleys {} and {} overlap: the belt has no span between them",
                k(0),
                k(1)
            ),
            FaultKind::Misses => write!(
                f,
                "pulley {} does not press on the belt's back: move it into the belt's span",
                k(0)
            ),
            FaultKind::Order => write!(f, "the belt cannot run round the pulleys in this order"),
        }
    }
}

/// The belt's path round `pulleys` in travel order (at least two). The order
/// may run either way round; the result keeps it.
pub fn path(pulleys: &[Pulley]) -> Result<Path, String> {
    path_or_fault(pulleys).map_err(|f| f.to_string())
}

/// [`path`] with the reason it fails as a [`Fault`] naming the pulleys in
/// the order given (a red row in the list).
pub fn path_or_fault(pulleys: &[Pulley]) -> Result<Path, Fault> {
    let fault = |kind, members: Vec<usize>| Fault { kind, members };
    let n = pulleys.len();
    if n < 2 {
        return Err(fault(FaultKind::TooFew, Vec::new()));
    }
    let bad: Vec<usize> = (0..n)
        .filter(|&i| {
            let p = &pulleys[i];
            !positive(p.radius) || !p.center[0].is_finite() || !p.center[1].is_finite()
        })
        .collect();
    if !bad.is_empty() {
        return Err(fault(FaultKind::Size, bad));
    }
    // The spans are found for a loop running counter-clockwise; a list
    // running clockwise is reversed and the result turned back.
    let area: f64 = (0..n)
        .map(|i| {
            let a = pulleys[i].center;
            let b = pulleys[(i + 1) % n].center;
            a[0] * b[1] - a[1] * b[0]
        })
        .sum();
    if area < 0.0 && n > 2 {
        let rev: Vec<Pulley> = pulleys.iter().rev().copied().collect();
        // Pulley i of the reversed list is our n − 1 − i: a fault names ours.
        let p = path_or_fault(&rev).map_err(|f| {
            let mut members: Vec<usize> = f.members.iter().map(|m| n - 1 - m).collect();
            members.sort_unstable();
            Fault {
                kind: f.kind,
                members,
            }
        })?;
        // Pulley i of the reversed list is n − 1 − i; span i of it runs from
        // n − 1 − i to n − 2 − i, i.e. our span n − 2 − i backwards.
        let spans = (0..n)
            .map(|i| {
                let s = p.spans[(2 * n - 2 - i) % n];
                Span {
                    from: s.to,
                    to: s.from,
                    normal: s.normal,
                }
            })
            .collect();
        let sweeps = (0..n).map(|i| -p.sweeps[n - 1 - i]).collect();
        return Ok(Path {
            pulleys: pulleys.to_vec(),
            spans,
            sweeps,
        });
    }
    let mut spans = Vec::with_capacity(n);
    for i in 0..n {
        let (pa, pb) = (&pulleys[i], &pulleys[(i + 1) % n]);
        let d = sub(pb.center, pa.center);
        let l = len(d);
        if l < 1e-9 {
            return Err(fault(FaultKind::SameCentre, vec![i, (i + 1) % n]));
        }
        let u = mul(d, 1.0 / l);
        let (a, b) = (pa.signed(), pb.signed());
        let al = (a - b) / l;
        if al.abs() >= 1.0 {
            return Err(fault(FaultKind::Overlap, vec![i, (i + 1) % n]));
        }
        let be = (1.0 - al * al).sqrt();
        let normal = add(mul(u, al), mul([u[1], -u[0]], be));
        spans.push(Span {
            from: add(pa.center, mul(normal, a)),
            to: add(pb.center, mul(normal, b)),
            normal,
        });
    }
    let mut sweeps = Vec::with_capacity(n);
    for i in 0..n {
        let nin = spans[(i + n - 1) % n].normal;
        let nout = spans[i].normal;
        let s = if pulleys[i].back {
            -ccw(nout, nin)
        } else {
            ccw(nin, nout)
        };
        sweeps.push(s);
    }
    for (i, p) in pulleys.iter().enumerate() {
        // A back-side pulley must reach into the span its neighbours would
        // have without it, else the belt does not touch it.
        let misses = p.back && n > 2 && {
            let rest: Vec<Pulley> = (1..n).map(|k| pulleys[(i + k) % n]).collect();
            path_or_fault(&rest).is_ok_and(|q| {
                let s = q.spans[n - 2];
                let d = s.normal[0] * (p.center[0] - s.from[0])
                    + s.normal[1] * (p.center[1] - s.from[1]);
                d >= p.radius
            })
        };
        if p.back && (misses || sweeps[i].abs() > PI) {
            return Err(fault(FaultKind::Misses, vec![i]));
        }
    }
    let turn: f64 = sweeps.iter().sum();
    if (turn - 2.0 * PI).abs() > 1e-6 {
        return Err(fault(FaultKind::Order, (0..n).collect()));
    }
    Ok(Path {
        pulleys: pulleys.to_vec(),
        spans,
        sweeps,
    })
}

/// The open belt's length over two pulleys of diameters `big` ≥ `small` at
/// centre distance `c` (Machinery's Handbook 1924, "Lengths of Open and
/// Crossed Belts", in its exact form).
pub fn open_length(big: f64, small: f64, c: f64) -> f64 {
    let (big, small) = (big.max(small), big.min(small));
    let phi = ((big - small) / (2.0 * c)).asin();
    2.0 * c * phi.cos() + PI * (big + small) / 2.0 + phi * (big - small)
}

/// The centre distance at which an open belt of length `l` runs over two
/// pulleys (the inverse of [`open_length`], by Newton's method).
pub fn centre_distance(big: f64, small: f64, l: f64) -> Result<f64, String> {
    let (big, small) = (big.max(small), big.min(small));
    let min = (big - small) / 2.0 + 1e-9;
    let shortest = open_length(big, small, min.max((big + small) / 2.0));
    if l <= shortest {
        return Err(format!(
            "a belt of {l:.1} mm is too short for Ø{big:.1} and Ø{small:.1} pulleys"
        ));
    }
    // dL/dC = 2 cos φ; start from the straight-belt guess.
    let mut c = ((l - PI * (big + small) / 2.0) / 2.0).max((big + small) / 2.0);
    for _ in 0..50 {
        let f = open_length(big, small, c) - l;
        let phi = ((big - small) / (2.0 * c)).asin();
        let step = f / (2.0 * phi.cos());
        c -= step;
        if c < min {
            c = min;
        }
        if step.abs() < 1e-10 {
            break;
        }
    }
    Ok(c)
}

/// The length of the path with pulley `i` at `at`.
fn length_at(pulleys: &[Pulley], i: usize, at: P2) -> Result<f64, String> {
    let mut p = pulleys.to_vec();
    p[i].center = at;
    Ok(path(&p)?.length())
}

/// The parameter `t` for which pulley `i`, moved to `place(t)`, gives a
/// belt `target` long: stepped outwards both ways from `t = 0` by `step`
/// (growing) until the length passes the target, then bisected. Places the
/// belt cannot run round are passed over as walls. `limit` bounds |t|.
fn move_to_length(
    pulleys: &[Pulley],
    i: usize,
    place: &dyn Fn(f64) -> P2,
    target: f64,
    step: f64,
    limit: f64,
) -> Result<f64, String> {
    let f = |t: f64| length_at(pulleys, i, place(t)).map(|v| v - target);
    let f0 = f(0.0)?;
    if f0.abs() < 1e-9 {
        return Ok(0.0);
    }
    let want = if f0 < 0.0 { 1.0 } else { -1.0 };
    let mut best: Option<f64> = None;
    for sign in [1.0, -1.0] {
        let mut lo = 0.0;
        let mut st = step;
        for _ in 0..60 {
            let hi = lo + sign * st;
            if hi.abs() > limit + 1e-12 {
                break;
            }
            match f(hi) {
                Ok(v) if v * want >= 0.0 => {
                    let (mut a, mut b) = (lo, hi);
                    for _ in 0..80 {
                        let m = 0.5 * (a + b);
                        match f(m) {
                            Ok(fm) if fm * want >= 0.0 => b = m,
                            _ => a = m,
                        }
                    }
                    let t = 0.5 * (a + b);
                    // The smaller move of the two ways wins.
                    if best.is_none_or(|x: f64| t.abs() < x.abs()) {
                        best = Some(t);
                    }
                    break;
                }
                Ok(_) => {
                    lo = hi;
                    st *= 1.6;
                }
                Err(_) => break,
            }
        }
    }
    best.ok_or_else(|| {
        format!(
            "no place of pulley {} along its way gives a belt of {target:.1} mm",
            i + 1
        )
    })
}

/// How far pulley `i` must slide along the unit vector `dir` (mm) for the
/// belt to be `target` long (Inventor's sliding pulley): bracketed, then
/// bisected. Errors when no place along the line gives that length.
pub fn slide_to_length(pulleys: &[Pulley], i: usize, dir: P2, target: f64) -> Result<f64, String> {
    let l = len(dir);
    if l < 1e-12 || i >= pulleys.len() {
        return Err("the sliding direction is not set".into());
    }
    let dir = mul(dir, 1.0 / l);
    let c = pulleys[i].center;
    let scale = pulleys.iter().map(|p| p.radius).fold(1.0, f64::max);
    move_to_length(
        pulleys,
        i,
        &|s| add(c, mul(dir, s)),
        target,
        scale * 0.25,
        f64::INFINITY,
    )
}

/// How far (radians, counter-clockwise) pulley `i` must turn about `pivot`
/// on its arm (the distance from the pivot to its centre) for the belt to be
/// `target` long: Inventor's rotation driven sliding, a tensioner arm. Turns
/// of at most half a turn either way; the smaller one wins.
pub fn turn_to_length(pulleys: &[Pulley], i: usize, pivot: P2, target: f64) -> Result<f64, String> {
    if i >= pulleys.len() {
        return Err("no such pulley".into());
    }
    let r0 = sub(pulleys[i].center, pivot);
    let arm = len(r0);
    if arm < 1e-9 {
        return Err(format!(
            "pulley {} stands on its arm's centre: the arm has no length",
            i + 1
        ));
    }
    let a0 = r0[1].atan2(r0[0]);
    move_to_length(
        pulleys,
        i,
        &|t| add(pivot, [arm * (a0 + t).cos(), arm * (a0 + t).sin()]),
        target,
        0.02,
        PI,
    )
}

/// The smallest arc of contact a tensioner keeps on its arm's limits
/// ([`arm_range`]): 1°.
pub const ARM_MIN_WRAP: f64 = PI / 180.0;

/// The turns (radians, counter-clockwise, from where it stands) between which
/// pulley `i` may swing about `pivot` on its arm and still carry the belt:
/// the belt runs round every pulley in the list's order, the arc of contact
/// on pulley `i` stays at least `min_wrap`, and the pulley does not run into
/// another one (their pitch circles stay apart). Stepped out by 1° each way
/// up to half a turn, then bisected at the first place that fails. The
/// limits of a tensioner arm's Rotational joint (spec
/// 6.2-design-calculators §3.8): the idler cannot leave the belt.
pub fn arm_range(
    pulleys: &[Pulley],
    i: usize,
    pivot: P2,
    min_wrap: f64,
) -> Result<(f64, f64), String> {
    if i >= pulleys.len() {
        return Err("no such pulley".into());
    }
    let r0 = sub(pulleys[i].center, pivot);
    let arm = len(r0);
    if arm < 1e-9 {
        return Err(format!(
            "pulley {} stands on its arm's centre: the arm has no length",
            i + 1
        ));
    }
    let a0 = r0[1].atan2(r0[0]);
    let ok = |t: f64| {
        let mut p = pulleys.to_vec();
        p[i].center = add(pivot, [arm * (a0 + t).cos(), arm * (a0 + t).sin()]);
        let apart = (0..p.len())
            .filter(|&j| j != i)
            .all(|j| len(sub(p[j].center, p[i].center)) > p[j].radius.abs() + p[i].radius.abs());
        apart && path(&p).is_ok_and(|q| q.wrap(i) >= min_wrap)
    };
    if !ok(0.0) {
        return Err(format!(
            "pulley {} does not carry the belt where it stands",
            i + 1
        ));
    }
    let step = PI / 180.0;
    let edge = |sign: f64| {
        let mut lo = 0.0;
        while lo + step <= PI + 1e-12 {
            let hi = lo + step;
            if !ok(sign * hi) {
                let (mut a, mut b) = (lo, hi);
                for _ in 0..40 {
                    let m = 0.5 * (a + b);
                    if ok(sign * m) {
                        a = m;
                    } else {
                        b = m;
                    }
                }
                return sign * a;
            }
            lo = hi;
        }
        sign * lo
    };
    Ok((edge(-1.0), edge(1.0)))
}

// ---------------------------------------------------------------- V-belts

/// A V-belt section with its groove (ISO 4184 belts, ISO 4183 grooves).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VSection {
    /// Name (`SPZ`, `A`…).
    pub name: &'static str,
    /// Narrow (SP) or classical.
    pub narrow: bool,
    /// Top width of the belt, mm.
    pub top: f64,
    /// Height of the belt, mm.
    pub height: f64,
    /// Datum width of the groove, mm.
    pub datum_width: f64,
    /// Groove's depth above the datum line, mm.
    pub above: f64,
    /// Groove's depth below the datum line, mm.
    pub below: f64,
    /// Distance between grooves, mm.
    pub groove_pitch: f64,
    /// From the outer groove to the pulley's face, mm.
    pub edge: f64,
    /// Smallest datum diameter, mm.
    pub min_diameter: f64,
    /// Datum diameter up to which the groove is 34° (38° above), mm.
    pub groove_34_to: f64,
    /// Typical mass per metre, kg/m (makers differ).
    pub mass: f64,
    /// A typical allowed tight-side tension per belt, N (the maker's value
    /// should be typed).
    pub allowed: f64,
}

#[allow(clippy::too_many_arguments)]
const fn vs(
    name: &'static str,
    narrow: bool,
    top: f64,
    height: f64,
    datum_width: f64,
    above: f64,
    below: f64,
    groove_pitch: f64,
    edge: f64,
    min_diameter: f64,
    groove_34_to: f64,
    mass: f64,
    allowed: f64,
) -> VSection {
    VSection {
        name,
        narrow,
        top,
        height,
        datum_width,
        above,
        below,
        groove_pitch,
        edge,
        min_diameter,
        groove_34_to,
        mass,
        allowed,
    }
}

/// Classical (Z … E) and narrow (SPZ … SPC) V-belt sections.
pub const V_SECTIONS: &[VSection] = &[
    vs(
        "Z", false, 10.0, 6.0, 8.5, 2.0, 7.0, 12.0, 8.0, 50.0, 80.0, 0.06, 250.0,
    ),
    vs(
        "A", false, 13.0, 8.0, 11.0, 2.75, 8.7, 15.0, 10.0, 75.0, 118.0, 0.11, 400.0,
    ),
    vs(
        "B", false, 17.0, 11.0, 14.0, 3.5, 10.8, 19.0, 12.5, 125.0, 190.0, 0.19, 650.0,
    ),
    vs(
        "C", false, 22.0, 14.0, 19.0, 4.8, 14.3, 25.5, 17.0, 200.0, 315.0, 0.33, 1100.0,
    ),
    vs(
        "D", false, 32.0, 19.0, 27.0, 8.1, 19.9, 37.0, 24.0, 355.0, 500.0, 0.66, 2200.0,
    ),
    vs(
        "E", false, 38.0, 23.0, 32.0, 9.6, 23.4, 44.5, 29.0, 500.0, 630.0, 0.95, 3200.0,
    ),
    vs(
        "SPZ", true, 9.7, 8.0, 8.5, 2.0, 9.0, 12.0, 8.0, 63.0, 80.0, 0.07, 400.0,
    ),
    vs(
        "SPA", true, 12.7, 10.0, 11.0, 2.75, 11.0, 15.0, 10.0, 90.0, 118.0, 0.12, 650.0,
    ),
    vs(
        "SPB", true, 16.3, 13.0, 14.0, 3.5, 14.0, 19.0, 12.5, 140.0, 190.0, 0.20, 1050.0,
    ),
    vs(
        "SPC", true, 22.0, 18.0, 19.0, 4.8, 19.0, 25.5, 17.0, 224.0, 315.0, 0.37, 1800.0,
    ),
];

/// A V-belt section by name.
pub fn v_section(name: &str) -> Option<&'static VSection> {
    V_SECTIONS
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
}

impl VSection {
    /// The groove's angle for a datum diameter, radians (34° on small
    /// pulleys, 38° on large ones).
    pub fn groove_angle(&self, datum_diameter: f64) -> f64 {
        if datum_diameter <= self.groove_34_to {
            34f64.to_radians()
        } else {
            38f64.to_radians()
        }
    }

    /// A grooved pulley's face width for `belts` grooves, mm.
    pub fn face_width(&self, belts: usize) -> f64 {
        (belts.max(1) - 1) as f64 * self.groove_pitch + 2.0 * self.edge
    }

    /// The pulley's outside diameter for a datum diameter, mm.
    pub fn outside_diameter(&self, datum_diameter: f64) -> f64 {
        datum_diameter + 2.0 * self.above
    }
}

/// The Renard R40 preferred numbers from `from` to `to` (ISO 3): the series
/// standard belt lengths follow.
pub fn r40(from: f64, to: f64) -> Vec<f64> {
    const BASE: [f64; 40] = [
        1.00, 1.06, 1.12, 1.18, 1.25, 1.32, 1.40, 1.50, 1.60, 1.70, 1.80, 1.90, 2.00, 2.12, 2.24,
        2.36, 2.50, 2.65, 2.80, 3.00, 3.15, 3.35, 3.55, 3.75, 4.00, 4.25, 4.50, 4.75, 5.00, 5.30,
        5.60, 6.00, 6.30, 6.70, 7.10, 7.50, 8.00, 8.50, 9.00, 9.50,
    ];
    let mut out = Vec::new();
    let mut decade = 1.0;
    while decade <= to * 10.0 {
        for b in BASE {
            let v = b * decade;
            if v >= from - 1e-9 && v <= to + 1e-9 {
                out.push((v * 100.0).round() / 100.0);
            }
        }
        decade *= 10.0;
    }
    out
}

/// The standard length nearest to `l` in `series`.
pub fn nearest(series: &[f64], l: f64) -> Option<f64> {
    series
        .iter()
        .copied()
        .min_by(|a, b| (a - l).abs().total_cmp(&(b - l).abs()))
}

/// The groove's friction coefficient: μ / sin(θg / 2) (Kimball and Barr
/// §140, Table XX).
pub fn groove_friction(mu: f64, groove_angle: f64) -> f64 {
    mu / (groove_angle / 2.0).sin()
}

/// The centrifugal tension q v² (N, with q in kg/m and v in m/s; Kimball
/// and Barr §131, the quantity z).
pub fn centrifugal_tension(mass_per_m: f64, v: f64) -> f64 {
    mass_per_m * v * v
}

/// The effective pull a belt of tight-side tension `t1` can give on the
/// point of slipping: (t1 − z) (1 − e^(−μθ)) (Kimball and Barr §131 eq. 8).
pub fn effective_pull(t1: f64, z: f64, mu: f64, wrap: f64) -> f64 {
    (t1 - z) * (1.0 - (-mu * wrap).exp())
}

/// The inputs of a V-belt calculation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VBeltLoad {
    /// Power at the driving pulley (the first), W.
    pub power: f64,
    /// Speed of the driving pulley, rpm.
    pub speed: f64,
    /// Service factor (≥ 1).
    pub service: f64,
    /// Friction coefficient belt / pulley (flat).
    pub mu: f64,
    /// Allowed tight-side tension per belt, N.
    pub allowed: f64,
    /// Mass per metre of one belt, kg/m.
    pub mass: f64,
    /// Number of belts.
    pub belts: usize,
}

/// The results of a V-belt calculation.
#[derive(Clone, Debug, PartialEq)]
pub struct VBeltResult {
    /// Belt speed, m/s.
    pub velocity: f64,
    /// Effective pull of the drive (with the service factor), N.
    pub pull: f64,
    /// Centrifugal tension per belt, N.
    pub centrifugal: f64,
    /// The smallest arc of contact on a grooved pulley, radians.
    pub wrap: f64,
    /// The groove's friction coefficient there.
    pub friction: f64,
    /// The pull one belt can give, N.
    pub per_belt: f64,
    /// Belts needed.
    pub needed: usize,
    /// Tight-side tension per belt, N.
    pub tight: f64,
    /// Slack-side tension per belt, N.
    pub slack: f64,
    /// Static tension per span when installed, N per belt.
    pub installed: f64,
    /// Capacity of the drive over the pull (≥ 1 passes).
    pub safety: f64,
    /// Speed of each pulley, rpm (signed: negative turns the other way).
    pub speeds: Vec<f64>,
    /// Torque at each pulley, N·m (the driver's input, the others' share).
    pub torques: Vec<f64>,
    /// The resultant of the two spans' tensions on each pulley's shaft, N.
    pub shaft_loads: Vec<f64>,
}

/// The V-belt check (Kimball and Barr §131, §140): `path` with the driver
/// first, the groove angle per pulley (radians; 0 for a flat pulley).
pub fn v_belt(path: &Path, grooves: &[f64], load: &VBeltLoad) -> Result<VBeltResult, String> {
    if !positive(load.power) || !positive(load.speed) {
        return Err("power and speed must be positive".into());
    }
    if load.belts == 0 {
        return Err("at least one belt".into());
    }
    let r1 = path.pulleys[0].radius;
    let velocity = 2.0 * PI * r1 * 1e-3 * load.speed / 60.0;
    let pull = load.power * load.service.max(1.0) / velocity;
    let z = centrifugal_tension(load.mass, velocity);
    // The weakest pulley: the smallest e^(μθ) among the pulleys that carry
    // the load (an idler, flat, carries none: its wrap does not limit the
    // drive).
    let mut wrap = f64::INFINITY;
    let mut friction = load.mu;
    let mut grip = f64::INFINITY;
    let grooved = grooves.iter().any(|g| *g > 0.0);
    for (i, _) in path.pulleys.iter().enumerate() {
        if path.pulleys[i].back {
            continue;
        }
        let g = grooves.get(i).copied().unwrap_or(0.0);
        if grooved && g <= 0.0 {
            continue;
        }
        let mu = if g > 0.0 {
            groove_friction(load.mu, g)
        } else {
            load.mu
        };
        let e = mu * path.wrap(i);
        if e < grip {
            grip = e;
            wrap = path.wrap(i);
            friction = mu;
        }
    }
    if !grip.is_finite() {
        return Err("no pulley drives the belt".into());
    }
    if load.allowed <= z {
        return Err(format!(
            "at {velocity:.1} m/s the centrifugal tension ({z:.0} N) takes the whole allowed tension"
        ));
    }
    let per_belt = effective_pull(load.allowed, z, friction, wrap);
    let needed = (pull / per_belt - 1e-9).ceil().max(1.0) as usize;
    let share = pull / load.belts as f64;
    let e = grip.exp();
    let tight = z + share * e / (e - 1.0);
    let slack = tight - share;
    let installed = 0.5 * (tight + slack);
    let safety = per_belt * load.belts as f64 / pull;
    let speeds = path
        .pulleys
        .iter()
        .map(|p| {
            let s = load.speed * r1 / p.radius;
            if p.back { -s } else { s }
        })
        .collect();
    let torque1 = load.power / (2.0 * PI * load.speed / 60.0);
    let n = path.pulleys.len();
    let torques = path
        .pulleys
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if i == 0 {
                torque1
            } else if p.back {
                0.0
            } else {
                -torque1 * p.radius / r1
            }
        })
        .collect();
    // The driver pulls the span arriving on it: the spans from the last
    // driven pulley round to the driver are tight, the others slack.
    let last = (1..n).rev().find(|&i| !path.pulleys[i].back).unwrap_or(0);
    let span_t = |j: usize| if j >= last { tight } else { slack };
    let shaft_loads = (0..n)
        .map(|i| {
            let j = (i + n - 1) % n;
            let tin = sub(path.spans[j].to, path.spans[j].from);
            let tout = sub(path.spans[i].to, path.spans[i].from);
            let a = mul(tin, -span_t(j) / len(tin).max(1e-12));
            let b = mul(tout, span_t(i) / len(tout).max(1e-12));
            len(add(a, b)) * load.belts as f64
        })
        .collect();
    Ok(VBeltResult {
        velocity,
        pull,
        centrifugal: z,
        wrap,
        friction,
        per_belt,
        needed,
        tight,
        slack,
        installed,
        safety,
        speeds,
        torques,
        shaft_loads,
    })
}

// ------------------------------------------------------- synchronous belts

/// A synchronous belt profile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncProfile {
    /// Name (`5M`, `XL`…).
    pub name: &'static str,
    /// Round teeth (HTD) or trapezoidal (inch series).
    pub round: bool,
    /// Pitch, mm.
    pub pitch: f64,
    /// Pitch line differential: the pitch line lies this far outside the
    /// pulley's outside diameter, mm.
    pub pld: f64,
    /// Tooth height, mm.
    pub tooth: f64,
    /// Belt thickness over the teeth, mm.
    pub thickness: f64,
    /// Fewest teeth a pulley may have.
    pub min_teeth: u32,
    /// Standard widths, mm.
    pub widths: &'static [f64],
    /// Typical mass per metre and mm of width, kg/(m·mm).
    pub mass: f64,
    /// Typical allowed pull per mm of width, N/mm (type the maker's value).
    pub allowed: f64,
}

/// The inch (MXL … XH) and HTD (3M … 14M) profiles.
pub const SYNC_PROFILES: &[SyncProfile] = &[
    SyncProfile {
        name: "MXL",
        round: false,
        pitch: 2.032,
        pld: 0.254,
        tooth: 0.51,
        thickness: 1.14,
        min_teeth: 10,
        widths: &[3.2, 4.8, 6.4],
        mass: 0.0012,
        allowed: 2.0,
    },
    SyncProfile {
        name: "XL",
        round: false,
        pitch: 5.08,
        pld: 0.254,
        tooth: 1.27,
        thickness: 2.3,
        min_teeth: 10,
        widths: &[6.4, 7.9, 9.5],
        mass: 0.0023,
        allowed: 4.0,
    },
    SyncProfile {
        name: "L",
        round: false,
        pitch: 9.525,
        pld: 0.381,
        tooth: 1.91,
        thickness: 3.6,
        min_teeth: 10,
        widths: &[12.7, 19.1, 25.4],
        mass: 0.0035,
        allowed: 8.0,
    },
    SyncProfile {
        name: "H",
        round: false,
        pitch: 12.7,
        pld: 0.686,
        tooth: 2.29,
        thickness: 4.3,
        min_teeth: 14,
        widths: &[19.1, 25.4, 38.1, 50.8, 76.2],
        mass: 0.0045,
        allowed: 18.0,
    },
    SyncProfile {
        name: "XH",
        round: false,
        pitch: 22.225,
        pld: 1.397,
        tooth: 6.35,
        thickness: 11.2,
        min_teeth: 18,
        widths: &[50.8, 76.2, 101.6],
        mass: 0.011,
        allowed: 30.0,
    },
    SyncProfile {
        name: "3M",
        round: true,
        pitch: 3.0,
        pld: 0.381,
        tooth: 1.17,
        thickness: 2.4,
        min_teeth: 10,
        widths: &[6.0, 9.0, 15.0],
        mass: 0.0024,
        allowed: 5.0,
    },
    SyncProfile {
        name: "5M",
        round: true,
        pitch: 5.0,
        pld: 0.5715,
        tooth: 2.06,
        thickness: 3.8,
        min_teeth: 14,
        widths: &[9.0, 15.0, 25.0],
        mass: 0.0040,
        allowed: 10.0,
    },
    SyncProfile {
        name: "8M",
        round: true,
        pitch: 8.0,
        pld: 0.686,
        tooth: 3.36,
        thickness: 6.0,
        min_teeth: 22,
        widths: &[20.0, 30.0, 50.0, 85.0],
        mass: 0.0060,
        allowed: 20.0,
    },
    SyncProfile {
        name: "14M",
        round: true,
        pitch: 14.0,
        pld: 1.397,
        tooth: 6.02,
        thickness: 10.0,
        min_teeth: 28,
        widths: &[40.0, 55.0, 85.0, 115.0, 170.0],
        mass: 0.0100,
        allowed: 40.0,
    },
];

/// A synchronous profile by name.
pub fn sync_profile(name: &str) -> Option<&'static SyncProfile> {
    SYNC_PROFILES
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
}

impl SyncProfile {
    /// A pulley's pitch diameter: z p / π, mm.
    pub fn pitch_diameter(&self, teeth: u32) -> f64 {
        teeth as f64 * self.pitch / PI
    }

    /// A pulley's outside diameter: the pitch diameter less twice the pitch
    /// line differential, mm.
    pub fn outside_diameter(&self, teeth: u32) -> f64 {
        self.pitch_diameter(teeth) - 2.0 * self.pld
    }
}

/// The inputs of a synchronous belt calculation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncLoad {
    /// Power at the driving pulley, W.
    pub power: f64,
    /// Speed of the driving pulley, rpm.
    pub speed: f64,
    /// Service factor (≥ 1).
    pub service: f64,
    /// Allowed pull per mm of width, N/mm.
    pub allowed: f64,
    /// Belt width, mm.
    pub width: f64,
    /// Mass per metre and mm of width, kg/(m·mm).
    pub mass: f64,
    /// Installation tension factor f (slack side = (f − 1) × pull).
    pub tension: f64,
}

/// The results of a synchronous belt calculation.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncResult {
    /// Belt speed, m/s.
    pub velocity: f64,
    /// Effective pull with the service factor, N.
    pub pull: f64,
    /// Centrifugal tension, N.
    pub centrifugal: f64,
    /// Teeth in mesh on each toothed pulley (whole teeth).
    pub in_mesh: Vec<u32>,
    /// The factor for fewer than six teeth in mesh (1 at six or more).
    pub mesh_factor: f64,
    /// The pull the belt can take, N.
    pub capacity: f64,
    /// The narrowest width that passes, mm.
    pub width_needed: f64,
    /// Tight-side tension, N.
    pub tight: f64,
    /// Slack-side tension, N.
    pub slack: f64,
    /// Capacity over the pull.
    pub safety: f64,
    /// Speed of each pulley, rpm.
    pub speeds: Vec<f64>,
}

/// The synchronous belt check: `teeth[i]` of each toothed pulley (0 for a
/// flat idler), the driver first.
pub fn sync_belt(path: &Path, teeth: &[u32], load: &SyncLoad) -> Result<SyncResult, String> {
    if !positive(load.power) || !positive(load.speed) {
        return Err("power and speed must be positive".into());
    }
    if !positive(load.width) || !positive(load.allowed) {
        return Err("the belt's width and allowed pull must be positive".into());
    }
    let r1 = path.pulleys[0].radius;
    let velocity = 2.0 * PI * r1 * 1e-3 * load.speed / 60.0;
    let pull = load.power * load.service.max(1.0) / velocity;
    let z = centrifugal_tension(load.mass * load.width, velocity);
    let in_mesh: Vec<u32> = path
        .pulleys
        .iter()
        .enumerate()
        .map(|(i, _)| {
            let t = teeth.get(i).copied().unwrap_or(0) as f64;
            (t * path.wrap(i) / (2.0 * PI) + 1e-9).floor() as u32
        })
        .collect();
    let fewest = in_mesh
        .iter()
        .zip(teeth)
        .filter(|(_, t)| **t > 0)
        .map(|(m, _)| *m)
        .min()
        .unwrap_or(0);
    let mesh_factor = (fewest as f64 / 6.0).min(1.0);
    let per_mm = load.allowed * mesh_factor;
    let capacity = per_mm * load.width - z;
    let width_needed = if per_mm > 0.0 {
        (pull / (per_mm - load.mass * velocity * velocity)).max(0.0)
    } else {
        f64::INFINITY
    };
    let slack = (load.tension - 1.0).max(0.0) * pull + z;
    let tight = slack + pull;
    let speeds = path
        .pulleys
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let t1 = teeth.first().copied().unwrap_or(0);
            let ti = teeth.get(i).copied().unwrap_or(0);
            let s = if t1 > 0 && ti > 0 {
                load.speed * t1 as f64 / ti as f64
            } else {
                load.speed * r1 / p.radius
            };
            if p.back { -s } else { s }
        })
        .collect();
    Ok(SyncResult {
        velocity,
        pull,
        centrifugal: z,
        in_mesh,
        mesh_factor,
        capacity,
        width_needed,
        tight,
        slack,
        safety: capacity / pull,
        speeds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    /// A back-side idler on an arm above the top span: it may swing only
    /// while it still presses into the belt; the limits are symmetric here
    /// and just past either the belt no longer touches it.
    #[test]
    fn tensioner_arm_limits_keep_the_idler_on_the_belt() {
        let mut idler = Pulley::new([150.0, 60.0], 20.0);
        idler.back = true;
        let ps = [
            Pulley::new([0.0, 0.0], 50.0),
            idler,
            Pulley::new([300.0, 0.0], 50.0),
        ];
        let ps = [ps[0], ps[2], ps[1]];
        let pivot = [150.0, 120.0];
        let (lo, hi) = arm_range(&ps, 2, pivot, ARM_MIN_WRAP).unwrap();
        assert!(lo < -0.05 && hi > 0.05 && lo > -PI && hi < PI, "{lo} {hi}");
        assert!((lo + hi).abs() < 1e-6, "{lo} {hi}");
        let wrap_at = |t: f64| {
            let mut p = ps.to_vec();
            let a0 = -PI / 2.0;
            p[2].center = [
                pivot[0] + 60.0 * (a0 + t).cos(),
                pivot[1] + 60.0 * (a0 + t).sin(),
            ];
            path(&p).map(|q| q.wrap(2)).unwrap_or(0.0)
        };
        assert!(wrap_at(0.9 * hi) >= ARM_MIN_WRAP && wrap_at(0.9 * lo) >= ARM_MIN_WRAP);
        assert!(wrap_at(1.05 * hi) < ARM_MIN_WRAP && wrap_at(1.05 * lo) < ARM_MIN_WRAP);
        // An idler that carries no belt where it stands has no range.
        let mut far = ps;
        far[2].center = [150.0, 200.0];
        assert!(arm_range(&far, 2, [150.0, 260.0], ARM_MIN_WRAP).is_err());
    }

    #[test]
    fn two_pulleys_follow_the_open_belt_formula() {
        for (big, small, c) in [
            (200.0, 100.0, 400.0),
            (300.0, 80.0, 250.0),
            (90.0, 90.0, 300.0),
        ] {
            let p = path(&[
                Pulley::new([0.0, 0.0], small / 2.0),
                Pulley::new([c, 0.0], big / 2.0),
            ])
            .unwrap();
            assert!(
                close(p.length(), open_length(big, small, c), 1e-9),
                "{}",
                p.length()
            );
            let phi = ((big - small) / (2.0 * c)).asin();
            assert!(close(p.wrap(0), PI - 2.0 * phi, 1e-12));
            assert!(close(p.wrap(1), PI + 2.0 * phi, 1e-12));
            assert!(close(
                centre_distance(big, small, p.length()).unwrap(),
                c,
                1e-7
            ));
        }
        // Equal pulleys: 2 C + π D.
        assert!(close(
            open_length(100.0, 100.0, 300.0),
            600.0 + PI * 100.0,
            1e-9
        ));
    }

    /// A fault names the pulleys in the order given, also when the list
    /// runs clockwise and the path is worked out on it reversed.
    #[test]
    fn faults_name_the_rows_given() {
        let a = Pulley::new([0.0, 0.0], 40.0);
        let b = Pulley::new([0.0, 300.0], 30.0);
        let c = Pulley::new([20.0, 300.0], 100.0);
        for list in [vec![a, b, c], vec![a, c, b]] {
            let f = path_or_fault(&list).expect_err("they overlap");
            assert_eq!(f.kind, FaultKind::Overlap);
            let want: Vec<usize> = (0..3).filter(|&i| list[i] != a).collect();
            assert_eq!(f.members, want, "{f}");
            assert_eq!(
                f.to_string(),
                "pulleys 2 and 3 overlap: the belt has no span between them"
            );
        }
        // A back-side idler far from the belt, in a clockwise list of four.
        let mut d = Pulley::new([150.0, -400.0], 20.0);
        d.back = true;
        let list = [
            Pulley::new([0.0, 0.0], 40.0),
            Pulley::new([0.0, 300.0], 40.0),
            Pulley::new([300.0, 300.0], 40.0),
            d,
        ];
        let f = path_or_fault(&list).expect_err("it misses");
        assert_eq!(
            (f.kind, f.members.clone()),
            (FaultKind::Misses, vec![3]),
            "{f}"
        );
        assert!(f.to_string().starts_with("pulley 4 "), "{f}");
    }

    #[test]
    fn either_order_and_a_back_side_idler() {
        let a = Pulley::new([0.0, 0.0], 50.0);
        let b = Pulley::new([400.0, 0.0], 100.0);
        let c = Pulley::new([200.0, 300.0], 40.0);
        let ccw_order = path(&[a, b, c]).unwrap();
        let cw_order = path(&[a, c, b]).unwrap();
        assert!(close(ccw_order.length(), cw_order.length(), 1e-9));
        assert!(close(ccw_order.wrap(1), cw_order.wrap(2), 1e-12));
        let total: f64 = (0..3).map(|i| ccw_order.wrap(i)).sum();
        assert!(close(total, 2.0 * PI, 1e-9));
        // An idler pressing the upper span from outside shortens the wraps
        // of nothing but lengthens the belt; its sweep turns the other way.
        let mut idler = Pulley::new([200.0, 90.0], 30.0);
        idler.back = true;
        let plain = path(&[a, b]).unwrap();
        let with = path(&[a, b, idler]).unwrap();
        assert!(with.sweeps[2] < 0.0, "{:?}", with.sweeps);
        // Listed the other way round it is the same belt.
        assert!(close(
            path(&[a, idler, b]).unwrap().length(),
            with.length(),
            1e-9
        ));
        // Above the span it presses on nothing.
        let mut high = idler;
        high.center[1] = 140.0;
        assert!(path(&[a, b, high]).is_err());
        assert!(with.length() > plain.length());
        // A pulley inside another has no span to it.
        assert!(path(&[a, Pulley::new([20.0, 0.0], 100.0)]).is_err());
    }

    #[test]
    fn offset_keeps_the_spans_parallel() {
        let p = path(&[
            Pulley::new([0.0, 0.0], 50.0),
            Pulley::new([300.0, 0.0], 80.0),
        ])
        .unwrap();
        let o = p.offset(5.0).unwrap();
        // Outer face: same straight spans, arcs 5 mm larger: + 2π·5.
        assert!(close(o.length() - p.length(), 2.0 * PI * 5.0, 1e-9));
        assert!(p.offset(-60.0).is_err());
    }

    #[test]
    fn sliding_pulley_meets_the_length() {
        let ps = [
            Pulley::new([0.0, 0.0], 50.0),
            Pulley::new([300.0, 0.0], 80.0),
        ];
        let target = open_length(160.0, 100.0, 350.0);
        let s = slide_to_length(&ps, 1, [1.0, 0.0], target).unwrap();
        assert!(close(s, 50.0, 1e-6), "{s}");
        let s = slide_to_length(&ps, 1, [-1.0, 0.0], open_length(160.0, 100.0, 250.0)).unwrap();
        assert!(close(s, 50.0, 1e-6), "{s}");
    }

    /// Kimball and Barr §132's example: μ 0.30, 180°, t1 = 200 lb/in², v =
    /// 40 ft/s, leather of 0.035 lb/in³: z = 20.9, C ≈ 0.61, 7.9 hp per
    /// square inch, so 15 hp needs 1.9 in². The book's units go straight in.
    #[test]
    fn kimball_and_barr_belt_example() {
        let g = 32.2; // ft/s²
        let z = 12.0 * 0.035 * 40.0 * 40.0 / g;
        assert!(close(z, 20.9, 0.05), "{z}");
        let c = 1.0 - (-0.30 * PI).exp();
        assert!(close(c, 0.61, 0.005), "{c}");
        let f = effective_pull(200.0, z, 0.30, PI);
        let hp = f * 40.0 / 550.0;
        assert!(close(hp, 7.9, 0.06), "{hp}");
        assert!(close(15.0 / hp, 1.9, 0.02));
        // Table XX: 0.12 cosec(θ/2).
        for (deg, phi) in [(30.0, 0.46), (40.0, 0.35), (45.0, 0.31), (60.0, 0.24)] {
            let v: f64 = groove_friction(0.12, f64::to_radians(deg));
            assert!(close(v, phi, 0.006), "{deg}: {v}");
        }
        // §140: 45° and 180° give C' ≈ 0.61 (the book: "about").
        let c2 = 1.0 - (-groove_friction(0.12, 45f64.to_radians()) * PI).exp();
        assert!(close(c2, 0.62, 0.01), "{c2}");
    }

    #[test]
    fn v_belt_check() {
        let s = v_section("SPA").unwrap();
        let p = path(&[
            Pulley::new([0.0, 0.0], 56.0),
            Pulley::new([450.0, 0.0], 112.0),
        ])
        .unwrap();
        let grooves = [s.groove_angle(112.0), s.groove_angle(224.0)];
        let load = VBeltLoad {
            power: 5500.0,
            speed: 1450.0,
            service: 1.2,
            mu: 0.25,
            allowed: s.allowed,
            mass: s.mass,
            belts: 2,
        };
        let r = v_belt(&p, &grooves, &load).unwrap();
        assert!(close(r.velocity, 2.0 * PI * 0.056 * 1450.0 / 60.0, 1e-9));
        assert!(close(r.pull, 5500.0 * 1.2 / r.velocity, 1e-9));
        // The smallest pulley limits: its wrap and the 34° groove.
        assert!(close(r.wrap, p.wrap(0), 1e-12));
        assert!(close(r.friction, 0.25 / 17f64.to_radians().sin(), 1e-12));
        // Tensions per belt on the point of slipping: (t1 − z) / (t2 − z) = e^(μθ).
        let e = (r.friction * r.wrap).exp();
        assert!(close(
            (r.tight - r.centrifugal) / (r.slack - r.centrifugal),
            e,
            1e-9
        ));
        assert!(close(r.tight - r.slack, r.pull / 2.0, 1e-9));
        assert_eq!(r.needed, (r.pull / r.per_belt).ceil() as usize);
        assert!(close(r.speeds[1], 725.0, 1e-9));
        assert!(close(r.torques[1], -2.0 * r.torques[0], 1e-9));
        assert!(r.shaft_loads[0] > 0.0);
        assert_eq!(
            r40(1000.0, 1250.0),
            vec![1000.0, 1060.0, 1120.0, 1180.0, 1250.0]
        );
    }

    #[test]
    fn synchronous_belt_check() {
        let pr = sync_profile("5M").unwrap();
        assert!(close(pr.pitch_diameter(20), 100.0 / PI, 1e-12));
        assert!(close(pr.outside_diameter(20), 100.0 / PI - 1.143, 1e-12));
        let d1 = pr.pitch_diameter(20) / 2.0;
        let d2 = pr.pitch_diameter(40) / 2.0;
        let p = path(&[Pulley::new([0.0, 0.0], d1), Pulley::new([200.0, 0.0], d2)]).unwrap();
        let load = SyncLoad {
            power: 250.0,
            speed: 1500.0,
            service: 1.4,
            allowed: pr.allowed,
            width: 15.0,
            mass: pr.mass,
            tension: 1.2,
        };
        let r = sync_belt(&p, &[20, 40], &load).unwrap();
        // 20 teeth over ~171° of wrap: 9 in mesh, no reduction.
        assert_eq!(r.in_mesh[0], 9);
        assert_eq!(r.mesh_factor, 1.0);
        assert!(close(r.speeds[1], 750.0, 1e-9));
        assert!(close(r.tight - r.slack, r.pull, 1e-9));
        assert!(close(r.slack - r.centrifugal, 0.2 * r.pull, 1e-9));
        assert!(r.width_needed < 15.0 && r.safety > 1.0, "{r:?}");
    }
}
