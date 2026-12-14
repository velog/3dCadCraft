//! Bolted Connection's strength calculation (spec 6.2-bolted-connection
//! §3.7, Inventor's Calculation and Fatigue Calculation tabs) from free
//! sources only:
//!
//! - R. T. Barrett, *Fastener Design Manual*, NASA RP-1228 (1990): the torque
//!   coefficient (nut factor) K from the thread and the friction under the
//!   head (p. 18, Table VI), the bolt load of a preloaded joint
//!   `Fb = Fi + Kb/(Kb + Kc)·Fe` (p. 13), the pull-out load of a tapped hole
//!   `P = π·dm·Fs·L/3` (p. 21), shear and bearing allowables from the tensile
//!   ones (`Fsu = 0.6 Ftu` steels, `0.55 Ftu` stainless, `Fby = 1.5 Fty`,
//!   p. 21).
//! - J. A. Chambers, *Preloaded Joint Analysis Methodology for Space Flight
//!   Systems*, NASA TM-106943 (1995): preload from torque with its
//!   uncertainty and a 5 % relaxation (eq. 1, 11–13), the tensile stress
//!   area (eq. 4), bolt and joint stiffness by 45° compression cones (eq.
//!   31–41), the loading plane factor n and the load factor φ (eq. 18–30),
//!   the separation margin (eq. 66–68), the thread shear areas (eq. 63, 76),
//!   the bearing area under the head (eq. 75) and the shear yield
//!   `Fsy = 0.577 Fty`.
//! - J. Goodman, *Mechanics Applied to Engineering* (1904): the straight line
//!   from the fatigue limit to the tensile strength for a stress amplitude
//!   about a mean stress (the Fatigue tab).
//!
//! Bolt strengths: the property class names their nominal values (class
//! `a.b`: Rm = 100·a MPa, Re = Rm·b/10); RP-1228 Table V gives Grade 8's
//! (150 ksi, 120 ksi) and TM-106943 Tables I–II A-286's and 300 series
//! CRES's.
//!
//! Inventor's four modes: Check Calculation shows the preload the loads need
//! and whether the bolt carries it; Bolt Diameter / Number / Material Design
//! find the smallest diameter, the fewest bolts or the weakest material that
//! passes every check. Checks only warn (owner's rule): nothing here refuses.
//!
//! Units: N, mm, MPa, N·mm.

use serde::{Deserialize, Serialize};

use super::record::{ResultRow, Revision, Status};

/// The thread's half angle (60° threads).
const HALF_ANGLE: f64 = std::f64::consts::FRAC_PI_6;
/// TM-106943 eq. 11: the preload a metal joint loses by embedding.
pub const RELAXATION: f64 = 0.05;
/// The modulus of a steel bolt, MPa.
pub const STEEL_E: f64 = 205_000.0;
/// TM-106943 eq. 68: the recommended safety against separation of a
/// structural joint.
pub const SEPARATION_SAFETY: f64 = 1.2;

/// What the calculation is asked for (Inventor's Type of Strength
/// Calculation, in the panel's order).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// The smallest diameter that passes.
    Diameter,
    /// The fewest bolts that pass.
    Number,
    /// The weakest bolt material that passes.
    Material,
    /// The connection as it is.
    #[default]
    Check,
}

impl Mode {
    /// The mode of the panel's row `i`.
    pub fn from_index(i: usize) -> Mode {
        match i {
            0 => Mode::Diameter,
            1 => Mode::Number,
            2 => Mode::Material,
            _ => Mode::Check,
        }
    }
}

/// A bolt material: its tensile strength, yield and modulus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    /// Its name in the panel.
    pub name: &'static str,
    /// Tensile strength Rm (Ftu), MPa.
    pub rm: f64,
    /// Yield strength Re (Fty), MPa.
    pub re: f64,
    /// Young's modulus, MPa.
    pub e: f64,
    /// A stainless steel (RP-1228: `Fsu = 0.55 Ftu` instead of 0.6).
    pub stainless: bool,
}

/// ksi in MPa.
const KSI: f64 = 6.894_757;

/// A property class `a.b`: its nominal values.
const fn class(name: &'static str, a: f64, b: f64) -> Grade {
    Grade {
        name,
        rm: 100.0 * a,
        re: 100.0 * a * b / 10.0,
        e: STEEL_E,
        stainless: false,
    }
}

/// The bolt materials, weakest first (Bolt Material Design walks them up).
pub const GRADES: &[Grade] = &[
    class("4.6", 4.0, 6.0),
    class("4.8", 4.0, 8.0),
    class("5.6", 5.0, 6.0),
    class("5.8", 5.0, 8.0),
    class("6.8", 6.0, 8.0),
    class("8.8", 8.0, 8.0),
    class("9.8", 9.0, 8.0),
    class("10.9", 10.0, 9.0),
    class("12.9", 12.0, 9.0),
    Grade {
        name: "SAE Grade 8",
        rm: 150.0 * KSI,
        re: 120.0 * KSI,
        e: STEEL_E,
        stainless: false,
    },
    Grade {
        name: "A-286",
        rm: 130.0 * KSI,
        re: 85.0 * KSI,
        e: 201_000.0,
        stainless: true,
    },
    Grade {
        name: "300 Series CRES",
        rm: 73.0 * KSI,
        re: 26.0 * KSI,
        e: 193_000.0,
        stainless: true,
    },
];

/// The bolt material named `name`.
pub fn grade(name: &str) -> Option<&'static Grade> {
    GRADES.iter().find(|g| g.name == name)
}

/// The loads and what the joint must do (the Calculation tab's Loads).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loads {
    /// The largest force along the bolts on the whole connection, N.
    pub axial: f64,
    /// The largest force across them, N.
    pub tangential: f64,
    /// The clamping force left under load, per unit of a bolt's axial load
    /// (Inventor's tightness factor, 0.5–1.5; 1 when nothing must seal).
    pub tightness: f64,
    /// The loading plane factor n (TM-106943 eq. 18; Inventor's force input
    /// factor).
    pub input_factor: f64,
    /// Friction between the plates (they carry the tangential force).
    pub joint_friction: f64,
    /// The safety every strength check must reach.
    pub safety: f64,
    /// The preload's scatter about its nominal value u (±0.25 for a hand
    /// torque wrench, TM-106943).
    pub scatter: f64,
}

impl Default for Loads {
    fn default() -> Self {
        Loads {
            axial: 2000.0,
            tangential: 0.0,
            tightness: 1.0,
            input_factor: 0.5,
            joint_friction: 0.15,
            safety: 1.5,
            scatter: 0.25,
        }
    }
}

/// One layer the bolt clamps (a plate or a washer).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// Thickness along the bolt, mm.
    pub thickness: f64,
    /// Young's modulus, MPa.
    pub e: f64,
    /// Yield strength, MPa.
    pub re: f64,
    /// A washer (the head or nut bears on the plates through it).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub washer: bool,
}

/// The joint as the panel's stack gives it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    /// The size's name (`M8`).
    pub size: String,
    /// Nominal (major) diameter d, mm.
    pub d: f64,
    /// Pitch p, mm.
    pub p: f64,
    /// A Unified inch thread (its stress area takes the inch convention).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unified: bool,
    /// What the bolt clamps, head side first.
    pub layers: Vec<Layer>,
    /// The bearing diameter under the head and the nut, mm (1.5 d typical).
    pub bearing: f64,
    /// The clearance hole, mm.
    pub hole: f64,
    /// The engaged thread: the nut's height, or the thread in the tapped part.
    pub engagement: f64,
    /// The part the bolt is threaded into (Blind), else a nut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tapped: Option<Layer>,
    /// The plates' functional width, mm (0: wide enough).
    pub width: f64,
}

/// The bolt and its material (the Calculation tab's Bolt rows).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bolt {
    /// Bolts sharing the loads.
    pub count: u32,
    /// The material's name.
    pub grade: String,
    /// Tensile strength, MPa.
    pub rm: f64,
    /// Yield strength, MPa.
    pub re: f64,
    /// Modulus, MPa.
    pub e: f64,
    /// The thread pressure allowed, MPa.
    pub allowed_pressure: f64,
    /// Friction between the threads μ.
    pub thread_friction: f64,
    /// Friction under the head (or nut) μc.
    pub head_friction: f64,
}

impl Bolt {
    /// A bolt of `grade` with the usual frictions.
    pub fn of(g: &Grade) -> Bolt {
        Bolt {
            count: 1,
            grade: g.name.to_owned(),
            rm: g.rm,
            re: g.re,
            e: g.e,
            allowed_pressure: 160.0,
            thread_friction: 0.15,
            head_friction: 0.15,
        }
    }

    fn stainless(&self) -> bool {
        grade(&self.grade).is_some_and(|g| g.stainless)
    }
}

/// The Fatigue Calculation tab.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fatigue {
    /// Checked at all.
    pub on: bool,
    /// The external load reverses (± max) rather than pulsing (0 … max).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alternating: bool,
    /// The bolt material's fatigue limit (stress amplitude of a smooth
    /// specimen at zero mean), MPa.
    pub limit: f64,
    /// The thread's fatigue stress concentration Kf.
    pub kf: f64,
    /// The safety the amplitude must keep.
    pub safety: f64,
}

impl Default for Fatigue {
    fn default() -> Self {
        Fatigue {
            on: false,
            alternating: false,
            limit: 400.0,
            kf: 3.0,
            safety: 1.5,
        }
    }
}

/// Everything the calculation reads (stored with the connection and in its
/// calculation record).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoltCase {
    /// What is asked for.
    #[serde(default)]
    pub mode: Mode,
    /// The loads.
    pub loads: Loads,
    /// The joint.
    pub joint: Joint,
    /// The bolt.
    pub bolt: Bolt,
    /// The fatigue check.
    #[serde(default)]
    pub fatigue: Fatigue,
}

/// The thread's diameters (ISO 68 / ASME B1.1 basic profile).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thread {
    /// Pitch diameter d2 (the mean diameter dm of RP-1228).
    pub d2: f64,
    /// The external thread's minor diameter d3.
    pub d3: f64,
    /// The internal thread's minor diameter D1.
    pub d1: f64,
    /// The stress diameter ds = (d2 + d3) / 2.
    pub ds: f64,
    /// The tensile stress area At = π ds² / 4 (TM-106943 eq. 4).
    pub at: f64,
}

/// The diameters of a thread `d` × `p`. A Unified thread's stress area is
/// `π/4 (d − 0.9743 p)²` (TM-106943 eq. 4), a metric one's
/// `π/4 (d − 0.9382 p)²`: both are (d2 + d3)/2 of their basic external
/// minor diameter.
pub fn thread(d: f64, p: f64, unified: bool) -> Thread {
    let d2 = d - 0.649_519 * p;
    let d3 = if unified {
        d - 1.299_038 * p
    } else {
        d - 1.226_869 * p
    };
    let ds = (d2 + d3) / 2.0;
    Thread {
        d2,
        d3,
        d1: d - 1.082_532 * p,
        ds,
        at: std::f64::consts::PI / 4.0 * ds * ds,
    }
}

/// The friction term of the thread `(tan ψ + μ sec α)/(1 − μ tan ψ sec α)`.
fn thread_term(d2: f64, p: f64, mu: f64) -> f64 {
    let tan_lead = p / (std::f64::consts::PI * d2);
    let sec = 1.0 / HALF_ANGLE.cos();
    (tan_lead + mu * sec) / (1.0 - mu * tan_lead * sec)
}

/// RP-1228's torque coefficient
/// `K = dm/(2d)·(tan ψ + μ sec α)/(1 − μ tan ψ sec α) + μc·rc/d`, the head
/// friction acting at the mean radius rc of its bearing ring (RP-1228's
/// 0.625 d for a 1.5 d head over a d hole).
pub fn nut_factor(d: f64, p: f64, mu: f64, mu_c: f64, bearing: f64, hole: f64) -> f64 {
    let d2 = d - 0.649_519 * p;
    d2 / (2.0 * d) * thread_term(d2, p, mu) + mu_c * (bearing + hole) / (4.0 * d)
}

/// The bolt's stiffness `Kb = A·Eb / L` on its nominal section (TM-106943
/// eq. 32), N/mm.
pub fn bolt_stiffness(d: f64, e: f64, grip: f64) -> f64 {
    std::f64::consts::PI / 4.0 * d * d * e / grip
}

/// The clamped plates' stiffness by two 45° cones from bearing diameter
/// `dw` (TM-106943 eq. 38, Shigley's frustums):
/// `Kj = π E d / (2 ln[(L + dw − d)(dw + d) / ((L + dw + d)(dw − d))])`,
/// at most that of a sleeve of the functional width `w` (0: no limit).
pub fn joint_stiffness(d: f64, e: f64, grip: f64, dw: f64, hole: f64, w: f64) -> f64 {
    let dw = dw.max(d * 1.000_001);
    let arg = ((grip + dw - d) * (dw + d)) / ((grip + dw + d) * (dw - d));
    let cone = std::f64::consts::PI * e * d / (2.0 * arg.ln());
    if w > hole {
        let sleeve = e * std::f64::consts::PI / 4.0 * (w * w - hole * hole) / grip;
        cone.min(sleeve)
    } else {
        cone
    }
}

/// The smallest and largest preload of a nominal one `f_nom` with scatter
/// `u` (TM-106943 eq. 12–13 with eq. 11, no thermal load):
/// `Fmin = Fnom (1 − u) / 1.05`, `Fmax = Fnom (1 + u)`.
pub fn preload_bounds(f_nom: f64, u: f64) -> (f64, f64) {
    (f_nom * (1.0 - u) / (1.0 + RELAXATION), f_nom * (1.0 + u))
}

/// RP-1228's pull-out load of a tapped hole `P = π dm Fs L / 3` (mean
/// diameter `dm`, the material's shear strength `fs`, engaged length `l`).
pub fn pullout(dm: f64, fs: f64, l: f64) -> f64 {
    std::f64::consts::PI * dm * fs * l / 3.0
}

/// One check: its value, the limit and whether it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    /// The result's label.
    pub name: &'static str,
    /// The value.
    pub value: f64,
    /// The limit it is held to.
    pub limit: f64,
    /// Holds when the value is at least the limit (a safety) rather than at
    /// most (a pressure).
    pub at_least: bool,
}

impl Check {
    /// Whether it holds.
    pub fn ok(&self) -> bool {
        if self.at_least {
            self.value >= self.limit
        } else {
            self.value <= self.limit
        }
    }
}

/// What the calculation found.
#[derive(Clone, Debug, PartialEq)]
pub struct Analysis {
    /// The thread.
    pub thread: Thread,
    /// The torque coefficient K.
    pub k: f64,
    /// The clamped length, mm (a tapped part adds half its engaged thread).
    pub grip: f64,
    /// The plates' modulus over the grip, MPa (TM-106943 eq. 40).
    pub e_joint: f64,
    /// Bolt stiffness, N/mm.
    pub kb: f64,
    /// Joint stiffness, N/mm.
    pub kj: f64,
    /// Load factor φ = Kb / (Kb + Kj).
    pub phi: f64,
    /// One bolt's axial load, N.
    pub fa: f64,
    /// One bolt's tangential load, N.
    pub ft: f64,
    /// The clamping force the joint needs under load, N.
    pub clamp: f64,
    /// The smallest preload after scatter and relaxation that gives it, N.
    pub f_min: f64,
    /// The nominal preload (the tightening target), N.
    pub f_nom: f64,
    /// The largest preload (nominal + scatter), N.
    pub f_max: f64,
    /// The tightening moment T = K·d·F, N·mm.
    pub torque: f64,
    /// The largest bolt force in service F = Fmax + n·φ·Fa, N.
    pub f_work: f64,
    /// Tensile stress while tightening, MPa.
    pub sigma_v: f64,
    /// Torsion stress while tightening, MPa.
    pub tau: f64,
    /// Their von Mises sum.
    pub sigma_red: f64,
    /// The stress from the largest force in service, MPa.
    pub sigma_max: f64,
    /// The pressure on the engaged flanks, MPa.
    pub pressure: f64,
    /// The load the bolt's thread shears off at, N.
    pub strip_bolt: f64,
    /// The load the nut's or tapped part's thread shears off at, N.
    pub strip_inner: f64,
    /// The pressure under the head and nut, MPa.
    pub head_pressure: f64,
    /// The plate's limit for it (1.5 Re), MPa.
    pub head_limit: f64,
    /// The preload over the load that would separate the plates.
    pub separation: f64,
    /// Fatigue: amplitude, mean, allowed amplitude (when checked).
    pub fatigue: Option<[f64; 3]>,
}

/// The joint of `c` analysed. Errors only for inputs no joint has (a zero
/// diameter, no plates).
pub fn analyse(c: &BoltCase) -> Result<Analysis, String> {
    let j = &c.joint;
    let b = &c.bolt;
    let l = &c.loads;
    if !(j.d > 0.0 && j.p > 0.0 && j.p < j.d) {
        return Err(format!("no thread {} × {}", j.d, j.p));
    }
    if b.count == 0 {
        return Err("the number of bolts must be 1 or more".into());
    }
    let clamped: f64 = j.layers.iter().map(|x| x.thickness).sum();
    if clamped <= 0.0 {
        return Err("nothing is clamped".into());
    }
    let th = thread(j.d, j.p, j.unified);
    let k = nut_factor(
        j.d,
        j.p,
        b.thread_friction,
        b.head_friction,
        j.bearing,
        j.hole,
    );
    // TM-106943 eq. 40 over the clamped layers; a tapped part adds half its
    // engaged thread (at most d) to the cones' length (configuration 3).
    let mut grip = clamped;
    let mut flex: f64 = j.layers.iter().map(|x| x.thickness / x.e.max(1.0)).sum();
    if let Some(t) = &j.tapped {
        let extra = j.engagement.min(j.d) / 2.0;
        grip += extra;
        flex += extra / t.e.max(1.0);
    }
    let e_joint = grip / flex;
    let kb = bolt_stiffness(j.d, b.e, grip);
    let kj = joint_stiffness(j.d, e_joint, grip, j.bearing, j.hole, j.width);
    let phi = kb / (kb + kj);
    let n = l.input_factor.clamp(0.0, 1.0);
    let z = f64::from(b.count);
    let fa = l.axial.max(0.0) / z;
    let ft = l.tangential.abs() / z;
    // The joint must keep `tightness · Fa` (sealing) and carry the
    // tangential force by friction, whichever needs more, after the load
    // took (1 − nφ)·Fa off the plates (TM-106943 eq. 67).
    let slip = if ft > 0.0 {
        ft / l.joint_friction.max(1e-6)
    } else {
        0.0
    };
    let clamp = (l.tightness.max(0.0) * fa).max(slip);
    let f_min = clamp + (1.0 - n * phi) * fa;
    // eq. 13 with eq. 11: Fmin = Fnom (1 − u) − 0.05 Fmin.
    let u = l.scatter.clamp(0.0, 0.9);
    let f_nom = (1.0 + RELAXATION) * f_min / (1.0 - u);
    let (_, f_max) = preload_bounds(f_nom, u);
    let torque = k * j.d * f_nom;
    let f_work = f_max + n * phi * fa;
    let sigma_v = f_max / th.at;
    let thread_torque = f_max * th.d2 / 2.0 * thread_term(th.d2, j.p, b.thread_friction);
    let tau = 16.0 * thread_torque / (std::f64::consts::PI * th.ds.powi(3));
    let sigma_red = (sigma_v * sigma_v + 3.0 * tau * tau).sqrt();
    let sigma_max = f_work / th.at;
    // The flanks carry the force over m / p turns of depth H1 = 5H/8.
    let turns = (j.engagement / j.p).max(1e-9);
    let pressure = f_work / (std::f64::consts::PI * th.d2 * 0.541_266 * j.p * turns);
    // Thread shear: the bolt's over D1 (TM-106943 eq. 63); a nut of the
    // bolt's class over d (eq. 76); a tapped part by RP-1228's pull-out
    // load at its shear yield (TM: 0.577 Fty).
    let fsu = if b.stainless() { 0.55 } else { 0.6 } * b.rm;
    let le = j.engagement.max(0.0);
    let strip_bolt = fsu * 5.0 * std::f64::consts::PI * le * th.d1 / 8.0;
    let strip_inner = match &j.tapped {
        Some(t) => pullout(th.d2, 0.577 * t.re, le),
        None => fsu * 3.0 * std::f64::consts::PI * le * j.d / 4.0,
    };
    // Under the head (TM-106943 eq. 75) against the softer outer plate's
    // bearing yield (RP-1228: 1.5 Fty).
    let ring = std::f64::consts::PI / 4.0 * (j.bearing * j.bearing - j.hole * j.hole);
    let head_pressure = if ring > 0.0 {
        f_work / ring
    } else {
        f64::INFINITY
    };
    let plates: Vec<&Layer> = j.layers.iter().filter(|x| !x.washer).collect();
    let outer = [
        plates.first(),
        if j.tapped.is_some() {
            None
        } else {
            plates.last()
        },
    ];
    let head_limit = 1.5
        * outer
            .iter()
            .flatten()
            .map(|x| x.re)
            .fold(f64::INFINITY, f64::min);
    let relief = (1.0 - n * phi) * fa;
    let separation = if relief > 0.0 {
        f_min / relief
    } else {
        f64::INFINITY
    };
    let fatigue = c.fatigue.on.then(|| {
        let f = &c.fatigue;
        let delta = n * phi * fa;
        let (amp, mean) = if f.alternating {
            (delta / th.at, f_max / th.at)
        } else {
            (delta / (2.0 * th.at), (f_max + delta / 2.0) / th.at)
        };
        // Goodman's line from Se/Kf at zero mean to Rm.
        let allowed = (f.limit / f.kf.max(1.0) * (1.0 - mean / b.rm)).max(0.0);
        [amp, mean, allowed]
    });
    Ok(Analysis {
        thread: th,
        k,
        grip,
        e_joint,
        kb,
        kj,
        phi,
        fa,
        ft,
        clamp,
        f_min,
        f_nom,
        f_max,
        torque,
        f_work,
        sigma_v,
        tau,
        sigma_red,
        sigma_max,
        pressure,
        strip_bolt,
        strip_inner,
        head_pressure,
        head_limit,
        separation,
        fatigue,
    })
}

/// The checks of `a` under `c`'s required safeties. The bolt itself is
/// held to TM-106943's way: the highest preload must not yield it while it
/// is tightened (tension with the thread's torsion), and in service the
/// required safety multiplies only the external load's share
/// (`Re·At ≥ Fv,max + S·n·φ·Fa`, eq. 17 and 53): a preload of 60–90 % of
/// yield is the point of a preloaded joint, so a safety on the whole force
/// would refuse every good joint.
pub fn checks(c: &BoltCase, a: &Analysis) -> Vec<Check> {
    let s = c.loads.safety;
    let re = c.bolt.re;
    let safety = |name, v: f64| Check {
        name,
        value: v,
        limit: s,
        at_least: true,
    };
    let mut v = vec![
        Check {
            name: "Safety in Tightening",
            value: re / a.sigma_red,
            limit: 1.0,
            at_least: true,
        },
        Check {
            name: "Safety in Operation",
            value: re * a.thread.at
                / (a.f_max + s * c.loads.input_factor.clamp(0.0, 1.0) * a.phi * a.fa),
            limit: 1.0,
            at_least: true,
        },
        Check {
            name: "Thread Pressure",
            value: a.pressure,
            limit: c.bolt.allowed_pressure,
            at_least: false,
        },
        safety("Bolt Thread Stripping Safety", a.strip_bolt / a.f_work),
        safety(
            if c.joint.tapped.is_some() {
                "Tapped Thread Stripping Safety"
            } else {
                "Nut Thread Stripping Safety"
            },
            a.strip_inner / a.f_work,
        ),
        Check {
            name: "Pressure under the Head",
            value: a.head_pressure,
            limit: a.head_limit,
            at_least: false,
        },
    ];
    if a.fa > 0.0 {
        v.push(Check {
            name: "Separation Safety",
            value: a.separation,
            limit: SEPARATION_SAFETY,
            at_least: true,
        });
    }
    if let Some([amp, _, allowed]) = a.fatigue {
        v.push(Check {
            name: "Fatigue Safety",
            value: if amp > 0.0 {
                allowed / amp
            } else {
                f64::INFINITY
            },
            limit: c.fatigue.safety,
            at_least: true,
        });
    }
    v
}

/// Whether `c` passes every check.
pub fn passes(c: &BoltCase) -> bool {
    analyse(c).is_ok_and(|a| checks(c, &a).iter().all(Check::ok))
}

/// A thread size a design mode may choose.
#[derive(Clone, Debug, PartialEq)]
pub struct Size {
    /// `M10`.
    pub name: String,
    /// Nominal diameter, mm.
    pub d: f64,
    /// Pitch, mm.
    pub p: f64,
    /// Its clearance hole, mm.
    pub hole: f64,
}

/// `c` with the bolt of size `s`: the bearing diameter, the engaged thread
/// and a tapped part's thread scale with the diameter.
pub fn with_size(c: &BoltCase, s: &Size) -> BoltCase {
    let mut n = c.clone();
    let r = s.d / c.joint.d;
    n.joint.size = s.name.clone();
    n.joint.d = s.d;
    n.joint.p = s.p;
    n.joint.hole = s.hole;
    n.joint.bearing = c.joint.bearing * r;
    n.joint.engagement = c.joint.engagement * r;
    if let Some(t) = &c.joint.tapped {
        n.joint.engagement = n.joint.engagement.min(t.thickness.max(c.joint.engagement));
    }
    n
}

/// Bolt Diameter Design: the smallest of `sizes` (smallest first) that
/// passes.
pub fn design_diameter<'a>(c: &BoltCase, sizes: &'a [Size]) -> Option<&'a Size> {
    sizes.iter().find(|s| passes(&with_size(c, s)))
}

/// Bolt Number Design: the fewest bolts (up to `max`) that pass.
pub fn design_number(c: &BoltCase, max: u32) -> Option<u32> {
    (1..=max).find(|&z| {
        let mut n = c.clone();
        n.bolt.count = z;
        passes(&n)
    })
}

/// `c` with bolt material `g` (its strengths and modulus).
pub fn with_grade(c: &BoltCase, g: &Grade) -> BoltCase {
    let mut n = c.clone();
    n.bolt.grade = g.name.to_owned();
    n.bolt.rm = g.rm;
    n.bolt.re = g.re;
    n.bolt.e = g.e;
    n
}

/// Bolt Material Design: the property class of the lowest strength that
/// passes (the classes 4.6 … 12.9 only: the others are special materials).
pub fn design_material(c: &BoltCase) -> Option<&'static Grade> {
    let mut classes: Vec<&Grade> = GRADES.iter().filter(|g| g.name.contains('.')).collect();
    classes.sort_by(|a, b| a.re.total_cmp(&b.re).then(a.rm.total_cmp(&b.rm)));
    classes.into_iter().find(|g| passes(&with_grade(c, g)))
}

fn newton(v: f64) -> String {
    format!("{v:.0} N")
}

fn mpa(v: f64) -> String {
    format!("{v:.1} MPa")
}

/// The results as report rows and the warnings (Summary of Messages).
/// `proposal` is the design mode's answer, already found.
pub fn rows(c: &BoltCase, a: &Analysis) -> (Vec<ResultRow>, Vec<String>) {
    let j = &c.joint;
    let b = &c.bolt;
    let l = &c.loads;
    let n = l.input_factor;
    let mut r = Vec::new();
    r.push(
        ResultRow::new(
            "Thread",
            format!(
                "{} × {}: d2 {:.3}, d3 {:.3}, ds {:.3} mm",
                j.size, j.p, a.thread.d2, a.thread.d3, a.thread.ds
            ),
        )
        .formula(
            "d2 = d − 0.6495 p, d3 = d − 1.2269 p (metric) / 1.2990 p (Unified), ds = (d2 + d3)/2",
        ),
    );
    r.push(
        ResultRow::new("Tensile Stress Area", format!("{:.2} mm²", a.thread.at)).formula(format!(
            "At = π ds² / 4 = π · {:.3}² / 4 = {:.2} mm²",
            a.thread.ds, a.thread.at
        )),
    );
    r.push(
        ResultRow::new("Nut Factor", format!("{:.3}", a.k)).formula(format!(
            "K = d2/(2d)·(tan ψ + μ sec α)/(1 − μ tan ψ sec α) + μc (dw + dh)/(4d), μ = {}, μc = {}, dw = {:.1}, dh = {:.1} → {:.3}",
            b.thread_friction, b.head_friction, j.bearing, j.hole, a.k
        )),
    );
    r.push(
        ResultRow::new("Bolt Stiffness", format!("{:.0} N/mm", a.kb)).formula(format!(
            "Kb = π d² E / (4 L) = π · {}² · {:.0} / (4 · {:.2}) = {:.0} N/mm",
            j.d, b.e, a.grip, a.kb
        )),
    );
    r.push(
        ResultRow::new("Joint Stiffness", format!("{:.0} N/mm", a.kj)).formula(format!(
            "Kj = π E d / (2 ln[(L + dw − d)(dw + d)/((L + dw + d)(dw − d))]), E = {:.0} MPa, L = {:.2} mm → {:.0} N/mm",
            a.e_joint, a.grip, a.kj
        )),
    );
    r.push(
        ResultRow::new("Load Factor", format!("{:.3}", a.phi)).formula(format!(
            "φ = Kb / (Kb + Kj) = {:.0} / ({:.0} + {:.0}) = {:.3}; the bolt takes n φ = {:.3} of the axial load",
            a.kb,
            a.kb,
            a.kj,
            a.phi,
            n * a.phi
        )),
    );
    r.push(
        ResultRow::new("Required Clamping Force", newton(a.clamp)).formula(format!(
            "Fk = max(k · Fa, Ft / μj) = max({} · {:.0}, {:.0} / {}) = {:.0} N",
            l.tightness, a.fa, a.ft, l.joint_friction, a.clamp
        )),
    );
    r.push(
        ResultRow::new("Prestress Force", newton(a.f_nom)).formula(format!(
            "Fmin = Fk + (1 − n φ) Fa = {:.0} N; Fv = 1.05 Fmin / (1 − u) = {:.0} N (u = {:.2})",
            a.f_min, a.f_nom, l.scatter
        )),
    );
    r.push(
        ResultRow::new("Maximum Prestress Force", newton(a.f_max))
            .formula(format!("Fv,max = Fv (1 + u) = {:.0} N", a.f_max)),
    );
    r.push(
        ResultRow::new("Working Force", newton(a.f_work)).formula(format!(
            "Fmax = Fv,max + n φ Fa = {:.0} + {:.3} · {:.0} = {:.0} N",
            a.f_max,
            n * a.phi,
            a.fa,
            a.f_work
        )),
    );
    r.push(
        ResultRow::new("Tightening Moment", format!("{:.2} N·m", a.torque / 1000.0)).formula(
            format!(
                "Mu = K d Fv = {:.3} · {} · {:.0} = {:.2} N·m",
                a.k,
                j.d,
                a.f_nom,
                a.torque / 1000.0
            ),
        ),
    );
    r.push(
        ResultRow::new("Number of Bolts", format!("{}", b.count)).formula(format!(
            "Fa = {:.0} / {} = {:.0} N per bolt",
            l.axial, b.count, a.fa
        )),
    );
    r.push(
        ResultRow::new("Tensile Stress", mpa(a.sigma_v)).formula(format!(
            "σt = Fv,max / At = {:.0} / {:.2}",
            a.f_max, a.thread.at
        )),
    );
    r.push(
        ResultRow::new("Torsion Stress", mpa(a.tau))
            .formula("τ = 16 Mt / (π ds³), Mt = Fv,max d2/2 (tan ψ + μ sec α)/(1 − μ tan ψ sec α)"),
    );
    r.push(
        ResultRow::new("Reduced Stress", mpa(a.sigma_red)).formula(format!(
            "σred = √(σt² + 3τ²) = √({:.1}² + 3·{:.1}²)",
            a.sigma_v, a.tau
        )),
    );
    r.push(
        ResultRow::new("Stress from Maximum Force", mpa(a.sigma_max)).formula(format!(
            "σmax = Fmax / At = {:.0} / {:.2}",
            a.f_work, a.thread.at
        )),
    );
    let mut warnings = Vec::new();
    for ch in checks(c, a) {
        let shown = if ch.value.is_finite() {
            if ch.at_least {
                format!("{:.2} (≥ {:.2})", ch.value, ch.limit)
            } else {
                format!("{:.1} MPa (≤ {:.1} MPa)", ch.value, ch.limit)
            }
        } else {
            "—".to_owned()
        };
        let ok = ch.ok();
        r.push(ResultRow::new(ch.name, shown).status(if ok { Status::Ok } else { Status::Fail }));
        if !ok {
            warnings.push(match ch.name {
                "Safety in Tightening" => format!(
                    "the bolt yields while tightening: safety {:.2} below {:.2}",
                    ch.value, ch.limit
                ),
                "Safety in Operation" => format!(
                    "the bolt is overloaded in service: safety {:.2} below {:.2}",
                    ch.value, ch.limit
                ),
                "Thread Pressure" => format!(
                    "the thread pressure {:.0} MPa exceeds {:.0} MPa: a longer nut or engagement",
                    ch.value, ch.limit
                ),
                "Pressure under the Head" => format!(
                    "the head presses {:.0} MPa into the plate, which bears {:.0} MPa: add a washer",
                    ch.value, ch.limit
                ),
                "Separation Safety" => format!(
                    "the plates come close to separating: safety {:.2} below {:.2}",
                    ch.value, ch.limit
                ),
                "Fatigue Safety" => format!(
                    "the bolt's thread may fail in fatigue: safety {:.2} below {:.2}",
                    ch.value, ch.limit
                ),
                other => format!(
                    "{} {:.2} below {:.2}",
                    other.to_lowercase(),
                    ch.value,
                    ch.limit
                ),
            });
        }
    }
    if let Some([amp, mean, allowed]) = a.fatigue {
        r.push(
            ResultRow::new("Stress Amplitude", mpa(amp)).formula(format!(
                "σa = n φ Fa / ({}At) = {:.1} MPa",
                if c.fatigue.alternating { "" } else { "2 " },
                amp
            )),
        );
        r.push(ResultRow::new("Mean Stress", mpa(mean)));
        r.push(
            ResultRow::new("Allowed Amplitude", mpa(allowed)).formula(format!(
                "σA = Se / Kf · (1 − σm / Rm) = {} / {} · (1 − {:.0} / {:.0}) = {:.1} MPa",
                c.fatigue.limit, c.fatigue.kf, mean, b.rm, allowed
            )),
        );
    }
    if l.axial <= 0.0 && l.tangential == 0.0 {
        warnings.push("no load: enter the forces the connection carries".into());
    }
    if a.f_nom > 0.9 * b.re * a.thread.at {
        warnings.push(format!(
            "the preload needs {:.0} % of the bolt's yield load: a larger bolt or more bolts",
            100.0 * a.f_nom / (b.re * a.thread.at)
        ));
    }
    (r, warnings)
}

/// The design mode's answer as a row (and a warning when nothing passes).
pub fn proposal(c: &BoltCase, sizes: &[Size]) -> Option<(ResultRow, Option<String>)> {
    match c.mode {
        Mode::Check => None,
        Mode::Diameter => Some(match design_diameter(c, sizes) {
            Some(s) => (ResultRow::new("Proposed Diameter", s.name.clone()), None),
            None => (
                ResultRow::new("Proposed Diameter", "none").status(Status::Fail),
                Some("no diameter of the thread type passes every check".into()),
            ),
        }),
        Mode::Number => Some(match design_number(c, 100) {
            Some(z) => (
                ResultRow::new("Proposed Number of Bolts", z.to_string()),
                None,
            ),
            None => (
                ResultRow::new("Proposed Number of Bolts", "none").status(Status::Fail),
                Some("no number of bolts up to 100 passes every check".into()),
            ),
        }),
        Mode::Material => Some(match design_material(c) {
            Some(g) => (ResultRow::new("Proposed Bolt Material", g.name), None),
            None => (
                ResultRow::new("Proposed Bolt Material", "none").status(Status::Fail),
                Some("no property class up to 12.9 passes every check".into()),
            ),
        }),
    }
}

/// The method in one line (under the results).
pub const NOTE: &str = "NASA RP-1228 nut factor, NASA TM-106943 preloaded joint (45° cones, loading plane n), \
                         Goodman line for fatigue";

/// The calculation of `c` as a saved revision (its inputs `inputs`, the
/// sizes a Diameter Design may choose from).
pub fn revision(c: &BoltCase, inputs: serde_json::Value, sizes: &[Size]) -> Revision {
    let mut rev = Revision::new("Bolted Connection", inputs).explained_by(super::record::BOLTED);
    let j = &c.joint;
    let l = &c.loads;
    let b = &c.bolt;
    rev.input("Thread", "d × p", &format!("{} × {}", j.size, j.p), "mm");
    rev.input(
        "Clamped Length",
        "L",
        &format!("{:.2}", j.layers.iter().map(|x| x.thickness).sum::<f64>()),
        "mm",
    );
    rev.input("Engaged Thread", "m", &format!("{:.2}", j.engagement), "mm");
    rev.input("Max. Axial Force", "Fa", &format!("{:.0}", l.axial), "N");
    rev.input(
        "Max. Tangent Force",
        "Ft",
        &format!("{:.0}", l.tangential),
        "N",
    );
    rev.input("Tightness Factor", "k", &format!("{}", l.tightness), "");
    rev.input(
        "Force Input Factor",
        "n",
        &format!("{}", l.input_factor),
        "",
    );
    rev.input(
        "Joint Friction Factor",
        "μj",
        &format!("{}", l.joint_friction),
        "",
    );
    rev.input("Required Safety Factor", "S", &format!("{}", l.safety), "");
    rev.input(
        "Preload Scatter",
        "u",
        &format!("{:.0}", 100.0 * l.scatter),
        "%",
    );
    rev.input("Number of Bolts", "z", &b.count.to_string(), "");
    rev.input("Bolt Material", "", &b.grade, "");
    rev.input("Yield Strength", "Re", &format!("{:.0}", b.re), "MPa");
    rev.input("Tensile Strength", "Rm", &format!("{:.0}", b.rm), "MPa");
    rev.input(
        "Thread Friction Factor",
        "μ",
        &format!("{}", b.thread_friction),
        "",
    );
    rev.input(
        "Head Friction Factor",
        "μc",
        &format!("{}", b.head_friction),
        "",
    );
    match analyse(c) {
        Ok(a) => {
            let (rows, warnings) = rows(c, &a);
            rev.results = rows;
            for w in warnings {
                rev.message(w, Status::Warning);
            }
        }
        Err(e) => rev.message(e, Status::Fail),
    }
    if let Some((row, w)) = proposal(c, sizes) {
        rev.result(row);
        if let Some(w) = w {
            rev.message(w, Status::Warning);
        }
    }
    rev.message(NOTE, Status::Info);
    rev
}

#[cfg(test)]
mod tests {
    use super::*;

    const IN: f64 = 25.4;

    fn steel(t: f64) -> Layer {
        Layer {
            thickness: t,
            e: 210_000.0,
            re: 235.0,
            washer: false,
        }
    }

    /// Two 10 mm steel plates, M10 8.8 with a nut.
    pub(super) fn m10() -> BoltCase {
        BoltCase {
            mode: Mode::Check,
            loads: Loads {
                axial: 5_000.0,
                ..Loads::default()
            },
            joint: Joint {
                size: "M10".into(),
                d: 10.0,
                p: 1.5,
                unified: false,
                layers: vec![steel(10.0), steel(10.0)],
                bearing: 15.0,
                hole: 11.0,
                engagement: 8.4,
                tapped: None,
                width: 0.0,
            },
            bolt: Bolt::of(grade("8.8").unwrap()),
            fatigue: Fatigue::default(),
        }
    }

    /// RP-1228 Table VI: K for equal frictions, reproduced by the formula
    /// for a 1/2-20 UNF thread (a 1.5 d head over a d hole: 0.625 μc) to
    /// the table's rounding.
    #[test]
    fn nut_factor_of_rp1228_table_vi() {
        for (mu, k) in [(0.05, 0.074), (0.10, 0.133), (0.15, 0.189), (0.20, 0.250)] {
            let d = 0.5 * IN;
            let ours = nut_factor(d, IN / 20.0, mu, mu, 1.5 * d, d);
            assert!((ours / k - 1.0).abs() < 0.015, "μ {mu}: {ours} vs {k}");
        }
    }

    /// TM-106943 eq. 4 and Table I: 1/4-28 has At = 0.0364 in².
    #[test]
    fn stress_area_of_tm106943() {
        let t = thread(0.25 * IN, IN / 28.0, true);
        assert!(
            (t.at / (IN * IN) - 0.0364).abs() < 0.0001,
            "{}",
            t.at / (IN * IN)
        );
        // ISO: M10 has 58.0 mm².
        assert!((thread(10.0, 1.5, false).at - 57.99).abs() < 0.05);
    }

    /// The cone with dw = 1.5 d is TM-106943's 5 (L + 0.5 d)/(L + 2.5 d).
    #[test]
    fn cones_reduce_to_the_short_form() {
        let (d, l, e) = (10.0, 20.0, 210_000.0);
        let short =
            std::f64::consts::PI * e * d / (2.0 * (5.0 * (l + 0.5 * d) / (l + 2.5 * d)).ln());
        let ours = joint_stiffness(d, e, l, 1.5 * d, 11.0, 0.0);
        assert!((ours / short - 1.0).abs() < 1e-9);
        // A narrow sleeve stiffens nothing beyond its own section.
        let narrow = joint_stiffness(d, e, l, 1.5 * d, 11.0, 14.0);
        assert!(narrow < ours);
    }

    /// A light load: every check holds, the load factor is small, the
    /// preload covers the clamp, scatter and relaxation.
    #[test]
    fn a_light_load_passes() {
        let c = m10();
        let a = analyse(&c).unwrap();
        assert!(a.phi > 0.1 && a.phi < 0.4, "{}", a.phi);
        assert!((a.f_min - (a.clamp + (1.0 - 0.5 * a.phi) * a.fa)).abs() < 1e-6);
        assert!((a.f_nom * 0.75 - 1.05 * a.f_min).abs() < 1e-6);
        assert!(
            checks(&c, &a).iter().all(Check::ok),
            "{:#?}",
            checks(&c, &a)
        );
        assert!(passes(&c));
    }

    /// The design modes find what passes and propose the smallest.
    #[test]
    fn the_design_modes_find_the_smallest_that_passes() {
        let mut c = m10();
        c.loads.axial = 30_000.0;
        assert!(!passes(&c));
        let sizes: Vec<Size> = [
            (8.0, 1.25, 9.0),
            (10.0, 1.5, 11.0),
            (12.0, 1.75, 13.5),
            (16.0, 2.0, 17.5),
            (20.0, 2.5, 22.0),
            (24.0, 3.0, 26.0),
        ]
        .iter()
        .map(|&(d, p, h)| Size {
            name: format!("M{d}"),
            d,
            p,
            hole: h,
        })
        .collect();
        let s = design_diameter(&c, &sizes).expect("a size passes");
        assert!(s.d > 10.0);
        let smaller = sizes.iter().take_while(|x| x.d < s.d);
        for x in smaller {
            assert!(!passes(&with_size(&c, x)));
        }
        let z = design_number(&c, 50).unwrap();
        assert!(z > 1);
        let mut fewer = c.clone();
        fewer.bolt.count = z - 1;
        assert!(!passes(&fewer));
        let mut light = m10();
        light.loads.axial = 3_000.0;
        let g = design_material(&light).unwrap();
        assert!(g.re <= 640.0, "{}", g.name);
    }

    /// Tangential load needs clamping by friction; a stiff tapped block
    /// changes the thread stripping check to the block's.
    #[test]
    fn friction_and_tapped_parts() {
        let mut c = m10();
        c.loads.axial = 0.0;
        c.loads.tangential = 3000.0;
        let a = analyse(&c).unwrap();
        assert!((a.clamp - 3000.0 / 0.15).abs() < 1e-6);
        let mut t = m10();
        t.joint.layers = vec![steel(10.0)];
        t.joint.tapped = Some(Layer {
            thickness: 30.0,
            e: 70_000.0,
            re: 200.0,
            washer: false,
        });
        t.joint.engagement = 12.0;
        let a = analyse(&t).unwrap();
        let names: Vec<_> = checks(&t, &a).into_iter().map(|c| c.name).collect();
        assert!(names.contains(&"Tapped Thread Stripping Safety"));
        let th = thread(10.0, 1.5, false);
        assert!(
            (a.strip_inner - std::f64::consts::PI * th.d2 * 0.577 * 200.0 * 12.0 / 3.0).abs()
                < 1e-6
        );
    }

    /// Fatigue: Goodman's allowed amplitude falls with the mean stress.
    #[test]
    fn fatigue_by_goodman() {
        let mut c = m10();
        c.fatigue.on = true;
        let a = analyse(&c).unwrap();
        let [amp, mean, allowed] = a.fatigue.unwrap();
        assert!(amp > 0.0 && mean > amp);
        assert!((allowed - c.fatigue.limit / c.fatigue.kf * (1.0 - mean / c.bolt.rm)).abs() < 1e-9);
        c.fatigue.alternating = true;
        let b = analyse(&c).unwrap();
        assert!((b.fatigue.unwrap()[0] - 2.0 * amp).abs() < 1e-9);
    }

    /// A report lists every check and keeps its warnings as messages.
    #[test]
    fn the_revision_holds_results_and_messages() {
        let mut c = m10();
        c.loads.axial = 80_000.0;
        let rev = revision(&c, serde_json::to_value(&c).unwrap(), &[]);
        assert!(rev.results.iter().any(|r| r.label == "Safety in Operation"));
        assert!(rev.messages.iter().any(|m| m.status == Status::Warning));
        let back: BoltCase = serde_json::from_value(rev.inputs.clone()).unwrap();
        assert_eq!(back, c);
    }
}
