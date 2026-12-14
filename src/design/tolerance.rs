//! Dimension chains (spec 6.2-mechanical-calculators §3.1): the Tolerance
//! Calculator and the stack-ups of Tolerance Analysis (spec
//! 3.5a-tolerance-analysis). GUI-free.
//!
//! A closed linear chain: the closing dimension is the sum of the members,
//! each counted with its sense (an increasing member makes the closing
//! dimension larger, a decreasing one smaller).
//!
//! **Worst case** (arithmetic): every member at the limit that pushes the
//! closing dimension the same way at once. The largest closing value is the
//! increasing members' largest values less the decreasing members' smallest
//! ones, and the closing tolerance is the sum of all tolerances. This is plain
//! arithmetic of limits (the method Inventor's Help gives for its calculator).
//!
//! **Statistical** (root sum square): the members vary independently, each
//! about the middle of its zone with the zone as ±3σ. The closing dimension's
//! mean is the signed sum of the members' means and its variance the sum of
//! their variances, so its ±3σ half zone is `√Σ(Ti/2)²` — the propagation of
//! uncorrelated errors of a sum (NIST/SEMATECH *e-Handbook of Statistical
//! Methods*, §2.5.5, a public-domain work of the US government).
//!
//! **Design (inverse task)**: the closing limits are required. Either one
//! member is the *resultant* (its limits follow from the rest), or the
//! closing tolerance is shared out: equal tolerances, or equal precision —
//! every member the same multiple of its tolerance unit `i = 0.45 ∛D +
//! 0.001 D` (µm, D in mm), the unit the ISO system of limits builds its grades
//! on (widely published, the same family of numbers as `drawing::fits`).
//!
//! Units: mm.

/// How a member acts on the closing dimension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sense {
    /// A larger member makes the closing dimension larger.
    #[default]
    Increasing,
    /// A larger member makes the closing dimension smaller.
    Decreasing,
}

impl Sense {
    /// +1 or −1.
    pub fn sign(self) -> f64 {
        match self {
            Sense::Increasing => 1.0,
            Sense::Decreasing => -1.0,
        }
    }
}

/// A member's part in a design calculation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Role {
    /// Its limits are given.
    #[default]
    Normal,
    /// Its limits are calculated from the required closing limits.
    Resultant,
}

/// One member of a chain.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// Its name (`A1`, a dimension's name).
    pub name: String,
    /// Nominal size, mm.
    pub nominal: f64,
    /// Upper deviation, mm.
    pub upper: f64,
    /// Lower deviation, mm.
    pub lower: f64,
    /// Increasing or decreasing.
    pub sense: Sense,
    /// Normal or resultant.
    pub role: Role,
}

impl Member {
    /// A member `nominal` (+upper / lower).
    pub fn new(name: &str, nominal: f64, upper: f64, lower: f64, sense: Sense) -> Member {
        Member {
            name: name.into(),
            nominal,
            upper,
            lower,
            sense,
            role: Role::Normal,
        }
    }

    /// The member with an ISO 286 tolerance code ("H7", "g6") at its nominal
    /// size (`None`: an unknown code or a size past the tables).
    pub fn with_fit(mut self, code: &str) -> Option<Member> {
        let (u, l) = crate::drawing::fits::deviations(code, self.nominal)?;
        self.upper = u;
        self.lower = l;
        Some(self)
    }

    /// Its tolerance (upper − lower).
    pub fn tolerance(&self) -> f64 {
        self.upper - self.lower
    }

    /// The middle of its zone.
    pub fn mean(&self) -> f64 {
        self.nominal + 0.5 * (self.upper + self.lower)
    }

    /// Its largest and smallest size.
    pub fn limits(&self) -> (f64, f64) {
        (self.nominal + self.upper, self.nominal + self.lower)
    }
}

/// The closing dimension of a chain.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    /// Nominal closing size Σ s·N.
    pub nominal: f64,
    /// Worst case: largest closing size.
    pub max: f64,
    /// Worst case: smallest closing size.
    pub min: f64,
    /// Worst case tolerance Σ T.
    pub tolerance: f64,
    /// Mean closing size Σ s·mean.
    pub mean: f64,
    /// Statistical tolerance 2·√Σ(T/2)² (the ±3σ zone).
    pub rss_tolerance: f64,
    /// Per member: share of the worst-case tolerance T/ΣT and of the
    /// statistical variance T²/ΣT², in per cent.
    pub contributions: Vec<(f64, f64)>,
}

impl Stack {
    /// Worst case upper / lower deviation from the nominal.
    pub fn deviations(&self) -> (f64, f64) {
        (self.max - self.nominal, self.min - self.nominal)
    }

    /// Statistical limits (mean ± half the RSS zone).
    pub fn rss_limits(&self) -> (f64, f64) {
        (
            self.mean + 0.5 * self.rss_tolerance,
            self.mean - 0.5 * self.rss_tolerance,
        )
    }
}

fn check_members(members: &[Member]) -> Result<(), String> {
    if members.is_empty() {
        return Err("the chain has no members".into());
    }
    for m in members {
        if !(m.nominal.is_finite() && m.upper.is_finite() && m.lower.is_finite()) {
            return Err(format!("{}: a value is not a number", m.name));
        }
        if m.upper < m.lower {
            return Err(format!(
                "{}: the upper deviation is below the lower one",
                m.name
            ));
        }
    }
    Ok(())
}

/// The closing dimension of `members` (every member counted, whatever its
/// role).
pub fn analyse(members: &[Member]) -> Result<Stack, String> {
    check_members(members)?;
    let mut nominal = 0.0;
    let mut max = 0.0;
    let mut min = 0.0;
    let mut mean = 0.0;
    let mut t = 0.0;
    let mut t2 = 0.0;
    for m in members {
        let s = m.sense.sign();
        let (hi, lo) = m.limits();
        nominal += s * m.nominal;
        mean += s * m.mean();
        if s > 0.0 {
            max += hi;
            min += lo;
        } else {
            max -= lo;
            min -= hi;
        }
        t += m.tolerance();
        t2 += m.tolerance().powi(2);
    }
    let contributions = members
        .iter()
        .map(|m| {
            let tm = m.tolerance();
            (
                if t > 0.0 { 100.0 * tm / t } else { 0.0 },
                if t2 > 0.0 { 100.0 * tm * tm / t2 } else { 0.0 },
            )
        })
        .collect();
    Ok(Stack {
        nominal,
        max,
        min,
        tolerance: t,
        mean,
        rss_tolerance: t2.sqrt(),
        contributions,
    })
}

/// Which method a design calculation follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Method {
    /// Worst case: tolerances add.
    #[default]
    WorstCase,
    /// Statistical: squares of tolerances add.
    Statistical,
}

/// How the closing tolerance is shared when no member is the resultant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Share {
    /// Every member the same tolerance.
    #[default]
    Equal,
    /// Every member the same multiple of its tolerance unit.
    Precision,
}

/// The required closing dimension.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closing {
    /// Nominal size, mm.
    pub nominal: f64,
    /// Upper deviation, mm.
    pub upper: f64,
    /// Lower deviation, mm.
    pub lower: f64,
}

impl Closing {
    /// Its tolerance.
    pub fn tolerance(&self) -> f64 {
        self.upper - self.lower
    }
    /// The middle of its zone.
    pub fn mean(&self) -> f64 {
        self.nominal + 0.5 * (self.upper + self.lower)
    }
}

/// The ISO tolerance unit of size `d` (mm), µm: `0.45 ∛D + 0.001 D`.
pub fn tolerance_unit(d: f64) -> f64 {
    let d = d.abs().max(1.0);
    0.45 * d.cbrt() + 0.001 * d
}

/// The finest ISO grade (IT5…IT16) whose tolerance at `size` is no larger
/// than `t` (mm); `None` when even IT5 is larger or the size is past the
/// tables.
pub fn grade_within(t: f64, size: f64) -> Option<u8> {
    (5..=16).rev().find(|&g| {
        crate::drawing::fits::it(g, size.abs().max(0.1)).is_some_and(|v| v / 1000.0 <= t + 1e-12)
    })
}

/// The result of a design calculation.
#[derive(Clone, Debug, PartialEq)]
pub struct Design {
    /// The members with the limits found (the resultant's, or every
    /// member's shared tolerance placed symmetrically about its mean).
    pub members: Vec<Member>,
    /// The chain they give.
    pub stack: Stack,
    /// The tolerance each member gets (mm), in order.
    pub tolerances: Vec<f64>,
    /// The ISO grade each fits within (when shared out).
    pub grades: Vec<Option<u8>>,
}

/// The inverse task: the members' limits that meet `closing` by `method`.
/// One member whose role is [`Role::Resultant`] takes what the others leave;
/// without one, the closing tolerance is shared by `share` (the members'
/// means stay; their zones are centred on them).
pub fn design(
    members: &[Member],
    closing: Closing,
    method: Method,
    share: Share,
) -> Result<Design, String> {
    check_members(members)?;
    let tc = closing.tolerance();
    if !(tc.is_finite() && tc > 0.0) {
        return Err("the closing dimension needs a tolerance".into());
    }
    let resultant: Vec<usize> = members
        .iter()
        .enumerate()
        .filter(|(_, m)| m.role == Role::Resultant)
        .map(|(i, _)| i)
        .collect();
    if resultant.len() > 1 {
        return Err("only one member can be the resultant".into());
    }
    let mut out = members.to_vec();
    let mut grades = vec![None; out.len()];
    if let Some(&r) = resultant.first() {
        let others = members.iter().enumerate().filter(|(i, _)| *i != r);
        let (mut n, mut mean, mut t, mut t2) = (0.0, 0.0, 0.0, 0.0);
        for (_, m) in others {
            let s = m.sense.sign();
            n += s * m.nominal;
            mean += s * m.mean();
            t += m.tolerance();
            t2 += m.tolerance().powi(2);
        }
        let tr = match method {
            Method::WorstCase => tc - t,
            Method::Statistical => {
                let left = tc * tc - t2;
                if left > 0.0 { left.sqrt() } else { -1.0 }
            }
        };
        if tr <= 0.0 {
            return Err(format!(
                "no tolerance is left for {}: the other members already use the closing tolerance (widen it)",
                members[r].name
            ));
        }
        let s = members[r].sense.sign();
        let nominal = s * (closing.nominal - n);
        if nominal <= 0.0 {
            return Err(format!(
                "{} would be {nominal:.3} mm: the closing nominal does not fit the chain",
                members[r].name
            ));
        }
        let m_mean = s * (closing.mean() - mean);
        let m = &mut out[r];
        m.nominal = nominal;
        m.upper = m_mean + 0.5 * tr - nominal;
        m.lower = m_mean - 0.5 * tr - nominal;
        grades[r] = grade_within(tr, nominal);
    } else {
        let k = out.len() as f64;
        let units: Vec<f64> = out.iter().map(|m| tolerance_unit(m.nominal)).collect();
        let tol: Vec<f64> = match (share, method) {
            (Share::Equal, Method::WorstCase) => vec![tc / k; out.len()],
            (Share::Equal, Method::Statistical) => vec![tc / k.sqrt(); out.len()],
            (Share::Precision, Method::WorstCase) => {
                let sum: f64 = units.iter().sum();
                units.iter().map(|u| tc * u / sum).collect()
            }
            (Share::Precision, Method::Statistical) => {
                let sum: f64 = units.iter().map(|u| u * u).sum::<f64>().sqrt();
                units.iter().map(|u| tc * u / sum).collect()
            }
        };
        // Means: each member keeps its own; the closing mean is then met by
        // moving every member's mean by the same share of the difference.
        let now: f64 = out.iter().map(|m| m.sense.sign() * m.mean()).sum();
        let shift = (closing.mean() - now) / k;
        for (i, m) in out.iter_mut().enumerate() {
            let mean = m.mean() + m.sense.sign() * shift;
            m.upper = mean + 0.5 * tol[i] - m.nominal;
            m.lower = mean - 0.5 * tol[i] - m.nominal;
            grades[i] = grade_within(tol[i], m.nominal);
        }
    }
    let stack = analyse(&out)?;
    let tolerances = out.iter().map(Member::tolerance).collect();
    Ok(Design {
        members: out,
        stack,
        tolerances,
        grades,
    })
}

/// Members of a stack along a direction from points of parallel faces
/// (Tolerance Analysis): `positions[k]` is face k's distance along the
/// direction; member k runs from face k to face k + 1, increasing when it
/// points along the direction. `tols[k]` = (upper, lower) of member k.
pub fn from_positions(positions: &[f64], tols: &[(f64, f64)]) -> Result<Vec<Member>, String> {
    if positions.len() < 2 {
        return Err("pick at least two parallel faces".into());
    }
    let mut out = Vec::new();
    for (k, w) in positions.windows(2).enumerate() {
        let d = w[1] - w[0];
        if d.abs() < 1e-9 {
            return Err(format!("faces {} and {} lie in one plane", k + 1, k + 2));
        }
        let (u, l) = tols.get(k).copied().unwrap_or((0.0, 0.0));
        out.push(Member::new(
            &format!("A{}", k + 1),
            d.abs(),
            u,
            l,
            if d > 0.0 {
                Sense::Increasing
            } else {
                Sense::Decreasing
            },
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// 32 ± 1.5 less 8 ± 1: 24, 26.5 … 21.5, tolerance 5 (plain arithmetic
    /// of limits).
    #[test]
    fn worst_case_of_two() {
        let m = [
            Member::new("A", 32.0, 1.5, -1.5, Sense::Increasing),
            Member::new("B", 8.0, 1.0, -1.0, Sense::Decreasing),
        ];
        let s = analyse(&m).unwrap();
        assert!(close(s.nominal, 24.0));
        assert!(close(s.max, 26.5) && close(s.min, 21.5));
        assert!(close(s.tolerance, 5.0));
        // RSS: 2·√(1.5² + 1²) = 3.6056.
        assert!((s.rss_tolerance - 2.0 * (1.5f64.powi(2) + 1.0).sqrt()).abs() < 1e-9);
        let c: f64 = s.contributions.iter().map(|c| c.0).sum();
        assert!(close(c, 100.0));
        assert!(close(s.contributions[0].1, 100.0 * 9.0 / 13.0));
    }

    /// Asymmetric deviations move the mean, and the worst case takes the
    /// decreasing member's opposite limits.
    #[test]
    fn asymmetric_limits() {
        let m = [
            Member::new("A", 50.0, 0.1, 0.0, Sense::Increasing),
            Member::new("B", 20.0, 0.0, -0.05, Sense::Decreasing),
            Member::new("C", 29.0, 0.02, -0.02, Sense::Decreasing),
        ];
        let s = analyse(&m).unwrap();
        assert!(close(s.nominal, 1.0));
        assert!(close(s.max, 50.1 - 19.95 - 28.98));
        assert!(close(s.min, 50.0 - 20.0 - 29.02));
        assert!(close(s.mean, 50.05 - 19.975 - 29.0));
    }

    /// A fit code gives ISO 286 deviations (Ø50 H7: 0 … +25 µm).
    #[test]
    fn fit_codes() {
        let m = Member::new("H", 50.0, 0.0, 0.0, Sense::Increasing)
            .with_fit("H7")
            .unwrap();
        assert!(close(m.upper, 0.025) && close(m.lower, 0.0));
        assert!(
            Member::new("X", 50.0, 0.0, 0.0, Sense::Increasing)
                .with_fit("Q9")
                .is_none()
        );
    }

    /// The resultant takes what the others leave, and the chain then meets
    /// the closing limits exactly.
    #[test]
    fn resultant_member() {
        let mut m = vec![
            Member::new("A", 100.0, 0.1, -0.1, Sense::Increasing),
            Member::new("B", 60.0, 0.05, -0.05, Sense::Decreasing),
            Member::new("C", 39.0, 0.0, 0.0, Sense::Decreasing),
        ];
        m[2].role = Role::Resultant;
        let c = Closing {
            nominal: 1.0,
            upper: 0.5,
            lower: 0.0,
        };
        let d = design(&m, c, Method::WorstCase, Share::Equal).unwrap();
        assert!(close(d.tolerances[2], 0.2));
        assert!(close(d.stack.max, 1.5) && close(d.stack.min, 1.0));
        // Statistically more is left: √(0.5² − 0.2² − 0.1²).
        let s = design(&m, c, Method::Statistical, Share::Equal).unwrap();
        assert!(close(s.tolerances[2], (0.25f64 - 0.04 - 0.01).sqrt()));
        assert!(close(s.stack.rss_tolerance, 0.5));
        // Too tight a closing tolerance has no solution.
        let tight = Closing {
            nominal: 1.0,
            upper: 0.1,
            lower: 0.0,
        };
        assert!(design(&m, tight, Method::WorstCase, Share::Equal).is_err());
    }

    /// Shared out: equal tolerances add up to the closing tolerance (worst
    /// case) or its square (statistical); equal precision follows the units.
    #[test]
    fn shared_tolerances() {
        let m = vec![
            Member::new("A", 100.0, 0.0, 0.0, Sense::Increasing),
            Member::new("B", 10.0, 0.0, 0.0, Sense::Decreasing),
            Member::new("C", 89.0, 0.0, 0.0, Sense::Decreasing),
        ];
        let c = Closing {
            nominal: 1.0,
            upper: 0.3,
            lower: 0.0,
        };
        let w = design(&m, c, Method::WorstCase, Share::Equal).unwrap();
        assert!(close(w.stack.tolerance, 0.3));
        assert!(close(w.stack.max, 1.3) && close(w.stack.min, 1.0));
        let s = design(&m, c, Method::Statistical, Share::Equal).unwrap();
        assert!(close(s.stack.rss_tolerance, 0.3));
        let p = design(&m, c, Method::WorstCase, Share::Precision).unwrap();
        assert!(close(p.stack.tolerance, 0.3));
        assert!(p.tolerances[0] > p.tolerances[1]);
        let ratio = p.tolerances[0] / p.tolerances[1];
        assert!(close(ratio, tolerance_unit(100.0) / tolerance_unit(10.0)));
        // IT grades: 0.1 mm at Ø100 is within IT9 (87 µm), not IT10 (140).
        assert_eq!(grade_within(0.1, 100.0), Some(9));
    }

    /// Faces along a direction make members with their senses.
    #[test]
    fn positions_make_members() {
        let m = from_positions(&[0.0, 40.0, 30.0, 5.0], &[(0.1, -0.1)]).unwrap();
        assert_eq!(m.len(), 3);
        assert_eq!(m[0].sense, Sense::Increasing);
        assert_eq!(m[1].sense, Sense::Decreasing);
        assert!(close(analyse(&m).unwrap().nominal, 5.0));
        assert!(from_positions(&[1.0], &[]).is_err());
    }

    /// The tolerance unit (µm) at 1, 10, 100 mm.
    #[test]
    fn units() {
        assert!((tolerance_unit(10.0) - (0.45 * 10f64.cbrt() + 0.01)).abs() < 1e-12);
        assert!(tolerance_unit(100.0) > tolerance_unit(10.0));
    }
}
