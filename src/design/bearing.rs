//! Rolling bearing life (spec 6.2-design-calculators §3.5).
//!
//! Source: B. J. Hamrock, W. J. Anderson, *Rolling-Element Bearings*, NASA
//! Reference Publication 1105, 1983 (public domain), §12: the basic life
//! L = (C / Fe)^m with m = 3 for ball (elliptical contacts) and 10/3 for roller
//! bearings (rectangular contacts), the equivalent load Fe = X·Fr + Y·Fa, the
//! Weibull relation of survival and life (eq. 76) and the adjusted life
//! LA = D·E·F·G·H·L10 (§12.5). The Weibull slopes are those NASA RP-1152 uses
//! for bearings in its system-life example (§5.3): 10/9 for ball and 3/2 for
//! roller bearings. ISO 281's modified life (a_ISO) is not in these sources.
//! Forces in N, lives in millions of revolutions unless named in hours.

/// Ball or roller bearing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// Point (elliptical) contacts.
    #[default]
    Ball,
    /// Line (rectangular) contacts.
    Roller,
}

impl Kind {
    /// The load-life exponent m of L = (C / Fe)^m.
    pub fn exponent(self) -> f64 {
        match self {
            Kind::Ball => 3.0,
            Kind::Roller => 10.0 / 3.0,
        }
    }

    /// The Weibull slope e of the lives' scatter.
    pub fn weibull(self) -> f64 {
        match self {
            Kind::Ball => 10.0 / 9.0,
            Kind::Roller => 1.5,
        }
    }
}

/// Equivalent load Fe = X·Fr + Y·Fa (§12.4; X and Y from the bearing's
/// catalogue), never below the radial load alone.
pub fn equivalent_load(fr: f64, fa: f64, x: f64, y: f64) -> f64 {
    (x * fr + y * fa).max(fr)
}

/// Basic L10 life, millions of revolutions: (C / Fe)^m.
pub fn l10(c: f64, fe: f64, kind: Kind) -> f64 {
    if fe <= 0.0 {
        return f64::INFINITY;
    }
    (c / fe).powf(kind.exponent())
}

/// A life in millions of revolutions as hours at `rpm`.
pub fn hours(life: f64, rpm: f64) -> f64 {
    life * 1e6 / (rpm * 60.0)
}

/// The life at reliability `s` (0..1) from the 90 % life, by eq. 76:
/// ln ln(1/S) = e ln(L/A), so L_S = L10 (ln(1/S) / ln(1/0.9))^(1/e).
pub fn life_at(l10: f64, s: f64, kind: Kind) -> f64 {
    l10 * ((1.0 / s).ln() / (1.0f64 / 0.9).ln()).powf(1.0 / kind.weibull())
}

/// The dynamic capacity a bearing needs for life `l` (millions of revolutions)
/// under Fe: C = Fe · L^(1/m).
pub fn required_capacity(fe: f64, l: f64, kind: Kind) -> f64 {
    fe * l.powf(1.0 / kind.exponent())
}

/// The results of one bearing's check.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BearingLife {
    /// Equivalent load, N.
    pub fe: f64,
    /// Basic L10 life, millions of revolutions.
    pub l10: f64,
    /// The same in hours.
    pub l10_hours: f64,
    /// Life at the required reliability, adjusted (LA), hours.
    pub adjusted_hours: f64,
    /// The capacity the required life needs, N.
    pub required_c: f64,
}

/// The whole check: loads, speed, capacity, the product of the life
/// adjustment factors D·E·F·G·H, the required reliability and life (hours).
#[allow(clippy::too_many_arguments)]
pub fn check(
    fr: f64,
    fa: f64,
    x: f64,
    y: f64,
    c: f64,
    rpm: f64,
    kind: Kind,
    factors: f64,
    reliability: f64,
    required_hours: f64,
) -> Result<BearingLife, String> {
    if c.is_nan() || c <= 0.0 {
        return Err("the basic dynamic load rating C must be positive".into());
    }
    if rpm.is_nan() || rpm <= 0.0 {
        return Err("the speed must be positive".into());
    }
    if !(fr >= 0.0 && fa >= 0.0) || fr + fa <= 0.0 {
        return Err("give a radial or an axial load".into());
    }
    if !(reliability > 0.0 && reliability < 1.0) {
        return Err("the reliability must lie between 0 and 100 %".into());
    }
    let fe = equivalent_load(fr, fa, x, y);
    let l = l10(c, fe, kind);
    let adjusted = factors * life_at(l, reliability, kind);
    // The L10 the required life at this reliability needs.
    let need_l10 = required_hours * rpm * 60.0 / 1e6 / factors / life_at(1.0, reliability, kind);
    Ok(BearingLife {
        fe,
        l10: l,
        l10_hours: hours(l, rpm),
        adjusted_hours: hours(adjusted, rpm),
        required_c: required_capacity(fe, need_l10, kind),
    })
}

/// What the seat of a bearing Ø`d` × Ø`D` shows (spec
/// 6.2-design-calculators §3.5 *Bearing seat*): the geometry alone, no
/// catalogue's abutment table. The rings meet the rolling elements on either
/// side of the pitch circle (d + D) / 2, so a shoulder bearing on the inner
/// ring must stay below it and one on the outer ring above it; a housing bore
/// narrower than the outer ring does not take the bearing.
#[derive(Clone, Debug, PartialEq)]
pub struct SeatCheck {
    /// Result rows: name, text, whether it holds.
    pub rows: Vec<(&'static str, String, bool)>,
    /// What does not hold, for the messages.
    pub warnings: Vec<String>,
}

/// A housing bore wider than the outer ring by more than this is loose (mm).
pub const LOOSE: f64 = 0.5;

/// The seat's check. `shoulder`: the start face's smallest and largest
/// diameter about the bearing's axis (`None`: no start face, or none that
/// rings the axis); `housing`: the picked bore's diameter and how far its
/// axis lies from the bearing's (largest distance along the width, mm).
pub fn seat_check(
    d: f64,
    od: f64,
    shoulder: Option<(f64, f64)>,
    housing: Option<(f64, f64)>,
) -> SeatCheck {
    let mut c = SeatCheck {
        rows: Vec::new(),
        warnings: Vec::new(),
    };
    let pitch = (d + od) / 2.0;
    let tol = 1e-3;
    if let Some((lo, hi)) = shoulder {
        // A face reaching in below the outer ring's land: a housing's
        // shoulder; one reaching out from the bore: the shaft's.
        if lo > pitch - tol {
            c.rows.push((
                "Housing Shoulder",
                format!("Ø{lo:.2} (Ø{pitch:.2} … Ø{od:.2} bears on the outer ring only)"),
                true,
            ));
        } else if lo > (d + pitch) / 2.0 && lo < od - tol {
            let ok = lo >= pitch - tol;
            c.rows.push((
                "Housing Shoulder",
                format!("Ø{lo:.2} (Ø{pitch:.2} … Ø{od:.2} bears on the outer ring only)"),
                ok,
            ));
            if !ok {
                c.warnings.push(format!(
                    "the housing's shoulder Ø{lo:.2} reaches below the pitch circle Ø{pitch:.2}: it rubs the inner ring"
                ));
            }
        } else {
            let ok = hi > d + tol && hi <= pitch + tol;
            c.rows.push((
                "Shaft Shoulder",
                format!("Ø{hi:.2} (Ø{d:.2} … Ø{pitch:.2} bears on the inner ring only)"),
                ok,
            ));
            if hi <= d + tol {
                c.warnings.push(format!(
                    "the start face Ø{hi:.2} is no shoulder: it does not rise above the bore Ø{d:.2}"
                ));
            } else if hi > pitch + tol {
                c.warnings.push(format!(
                    "the shaft's shoulder Ø{hi:.2} reaches past the pitch circle Ø{pitch:.2}: it rubs the outer ring or the cage"
                ));
            }
        }
    }
    if let Some((bore, off)) = housing {
        let tight = bore < od - tol;
        let loose = bore > od + LOOSE;
        c.rows.push((
            "Housing Bore",
            format!("Ø{bore:.2} for the outer ring Ø{od:.2}"),
            !tight && !loose,
        ));
        if tight {
            c.warnings.push(format!(
                "the housing's bore Ø{bore:.2} is smaller than the outer ring Ø{od:.2}: the bearing does not go in"
            ));
        } else if loose {
            c.warnings.push(format!(
                "the housing's bore Ø{bore:.2} is {:.2} mm wider than the outer ring: loose",
                bore - od
            ));
        }
        if off > 0.01 {
            c.rows.push((
                "Housing Axis",
                format!("{off:.3} mm off the shaft's"),
                false,
            ));
            c.warnings.push(format!(
                "the housing's bore is {off:.3} mm off the shaft's axis"
            ));
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs()
    }

    /// L = (C / Fe)^m: a ball bearing at half its rating lives 8 million
    /// revolutions, a roller bearing 2^(10/3); the required capacity inverts it.
    #[test]
    fn basic_life() {
        assert!(close(l10(20_000.0, 10_000.0, Kind::Ball), 8.0, 1e-12));
        assert!(close(
            l10(20_000.0, 10_000.0, Kind::Roller),
            2f64.powf(10.0 / 3.0),
            1e-12
        ));
        let c = required_capacity(3000.0, 500.0, Kind::Roller);
        assert!(close(l10(c, 3000.0, Kind::Roller), 500.0, 1e-12));
        assert!(close(hours(60.0, 1000.0), 1000.0, 1e-12));
        // Fe never drops below Fr.
        assert_eq!(equivalent_load(1000.0, 0.0, 0.56, 1.5), 1000.0);
        assert!(close(
            equivalent_load(1000.0, 800.0, 0.56, 1.5),
            1760.0,
            1e-12
        ));
    }

    /// Eq. 76 at the slopes of RP-1152 §5.3: a ball bearing at 95 % lives
    /// (ln(1/0.95) / ln(1/0.9))^(9/10) = 0.5232 of its L10, a roller bearing
    /// (…)^(2/3) = 0.6188; at 90 % the L10 itself.
    #[test]
    fn reliability() {
        assert!(close(life_at(1.0, 0.9, Kind::Ball), 1.0, 1e-12));
        assert!(close(life_at(1.0, 0.95, Kind::Ball), 0.5232, 1e-3));
        assert!(close(life_at(1.0, 0.95, Kind::Roller), 0.6188, 1e-3));
        // The same Weibull relation as the system life of RP-1152 (eq. 75)
        // for one component.
        let one = crate::design::gear::system_life(&[(1200.0, 10.0 / 9.0)], 0.95);
        assert!(close(one, life_at(1200.0, 0.95, Kind::Ball), 1e-6));
    }

    #[test]
    fn whole_check() {
        let r = check(
            4000.0,
            1000.0,
            0.56,
            1.6,
            30_000.0,
            1500.0,
            Kind::Ball,
            1.0,
            0.9,
            10_000.0,
        )
        .unwrap();
        assert!(close(r.fe, 4000.0, 1e-12));
        assert!(close(r.l10, 7.5f64.powi(3), 1e-12));
        assert!(close(r.l10_hours, 421.875 * 1e6 / 90_000.0, 1e-9));
        // 10 000 h at 1500 rpm = 900 million revolutions: C = 4000 · 900^(1/3).
        assert!(close(r.required_c, 4000.0 * 900f64.cbrt(), 1e-9));
        assert!(check(1.0, 0.0, 1.0, 0.0, 0.0, 1.0, Kind::Ball, 1.0, 0.9, 1.0).is_err());
    }

    /// The seat's checks: a 6204-sized bearing (20 × 47), pitch Ø33.5.
    #[test]
    fn seat_checks() {
        let ok = seat_check(20.0, 47.0, Some((20.0, 26.0)), Some((47.0, 0.0)));
        assert!(ok.warnings.is_empty(), "{:?}", ok.warnings);
        assert_eq!(ok.rows.len(), 2);
        // A shoulder past the pitch circle, a bore too small.
        let bad = seat_check(20.0, 47.0, Some((20.0, 40.0)), Some((46.0, 0.0)));
        assert_eq!(bad.warnings.len(), 2, "{:?}", bad.warnings);
        assert!(bad.warnings[1].contains("smaller than the outer ring"));
        // No shoulder: the start face is the shaft's end.
        let flat = seat_check(20.0, 47.0, Some((0.0, 20.0)), None);
        assert!(flat.warnings[0].contains("no shoulder"));
        // A housing's shoulder (an inward lip) above / below the pitch.
        assert!(
            seat_check(20.0, 47.0, Some((38.0, 60.0)), None)
                .warnings
                .is_empty()
        );
        assert_eq!(
            seat_check(20.0, 47.0, Some((30.0, 60.0)), None)
                .warnings
                .len(),
            1
        );
        // Loose and off the axis.
        let w = seat_check(20.0, 47.0, None, Some((48.0, 0.05))).warnings;
        assert_eq!(w.len(), 2, "{w:?}");
    }
}
