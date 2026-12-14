//! The belt and chain library the generators list (spec 6.2-design-calculators
//! §3.8, Inventor's belt library with its category filter): every standard
//! by name and category, each size either one of our tables' rows
//! ([`super::belt::V_SECTIONS`], [`super::belt::SYNC_PROFILES`],
//! [`super::chain::CHAINS`]) or shown without data and the reason.
//!
//! Only names and the widely stated equivalences between standards are
//! here (DIN 7753 part 1 uses the ISO 4184 narrow sections; ISO 606's A
//! series is the ANSI B29.1 series in metric numbers, DIN 8187 its B series,
//! DIN 8188 its A series). Standards that are sold and whose numbers we have
//! from no free source are listed so the user sees them, their sizes
//! disabled (spec §0: the owner decides about sold standards).

/// Which generator a library entry belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    /// V-Belts.
    VBelt,
    /// Synchronous Belts.
    Sync,
    /// Roller Chains.
    Chain,
}

/// One size of one standard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    /// The generator.
    pub drive: Drive,
    /// The standard (`ISO 4184`).
    pub standard: &'static str,
    /// The category the list filters by (`Narrow`).
    pub category: &'static str,
    /// The size's name in that standard (`SPA`, `ANSI 40`).
    pub name: &'static str,
    /// Our table's row (`None`: no data; [`Entry::reason`] says why).
    pub key: Option<&'static str>,
}

/// Why a size has no data: the standard is sold and no free source gives
/// its numbers.
pub const SOLD: &str = "a sold standard: its numbers come from no free source yet, so the size cannot be used (spec 6.2 §0: the owner decides)";

impl Entry {
    /// Why it is shown disabled (`None`: it can be chosen).
    pub fn reason(&self) -> Option<&'static str> {
        self.key.is_none().then_some(SOLD)
    }

    /// `standard name` for lists and results.
    pub fn label(&self) -> String {
        format!("{} {}", self.standard, self.name)
    }
}

const fn e(
    drive: Drive,
    standard: &'static str,
    category: &'static str,
    name: &'static str,
    key: Option<&'static str>,
) -> Entry {
    Entry {
        drive,
        standard,
        category,
        name,
        key,
    }
}

use Drive::{Chain, Sync, VBelt};

/// Narrow V-belts.
pub const NARROW: &str = "Narrow";
/// Classical V-belts.
pub const CLASSICAL: &str = "Classical";
/// Trapezoidal synchronous profiles (inch).
pub const TRAPEZOIDAL: &str = "Trapezoidal";
/// Curvilinear synchronous profiles.
pub const CURVILINEAR: &str = "Curvilinear";
/// Metric trapezoidal synchronous profiles.
pub const METRIC_T: &str = "Metric T";
/// Double-sided synchronous belts.
pub const DOUBLE: &str = "Double-sided";
/// Roller chains of the A (ANSI) series.
pub const A_SERIES: &str = "A series (ANSI)";
/// Roller chains of the B (European) series.
pub const B_SERIES: &str = "B series (European)";
/// Heavy and double-pitch chains.
pub const OTHER_CHAINS: &str = "Heavy and double pitch";

/// Every entry, standard by standard.
pub const LIBRARY: &[Entry] = &[
    // V-belts, narrow.
    e(VBelt, "ISO 4184", NARROW, "SPZ", Some("SPZ")),
    e(VBelt, "ISO 4184", NARROW, "SPA", Some("SPA")),
    e(VBelt, "ISO 4184", NARROW, "SPB", Some("SPB")),
    e(VBelt, "ISO 4184", NARROW, "SPC", Some("SPC")),
    e(VBelt, "DIN 7753", NARROW, "SPZ", Some("SPZ")),
    e(VBelt, "DIN 7753", NARROW, "SPA", Some("SPA")),
    e(VBelt, "DIN 7753", NARROW, "SPB", Some("SPB")),
    e(VBelt, "DIN 7753", NARROW, "SPC", Some("SPC")),
    e(VBelt, "DIN 7753", NARROW, "XPZ", None),
    e(VBelt, "DIN 7753", NARROW, "XPA", None),
    e(VBelt, "DIN 7753", NARROW, "XPB", None),
    e(VBelt, "DIN 7753", NARROW, "XPC", None),
    e(VBelt, "RMA IP-22", NARROW, "3V", None),
    e(VBelt, "RMA IP-22", NARROW, "5V", None),
    e(VBelt, "RMA IP-22", NARROW, "8V", None),
    e(VBelt, "RMA IP-22", NARROW, "3VX", None),
    e(VBelt, "RMA IP-22", NARROW, "5VX", None),
    // V-belts, classical.
    e(VBelt, "ISO 4184", CLASSICAL, "Z", Some("Z")),
    e(VBelt, "ISO 4184", CLASSICAL, "A", Some("A")),
    e(VBelt, "ISO 4184", CLASSICAL, "B", Some("B")),
    e(VBelt, "ISO 4184", CLASSICAL, "C", Some("C")),
    e(VBelt, "ISO 4184", CLASSICAL, "D", Some("D")),
    e(VBelt, "ISO 4184", CLASSICAL, "E", Some("E")),
    e(VBelt, "DIN 2215", CLASSICAL, "5", None),
    e(VBelt, "DIN 2215", CLASSICAL, "6", None),
    e(VBelt, "DIN 2215", CLASSICAL, "8", None),
    e(VBelt, "DIN 2215", CLASSICAL, "10", None),
    e(VBelt, "DIN 2215", CLASSICAL, "13", None),
    e(VBelt, "DIN 2215", CLASSICAL, "17", None),
    e(VBelt, "DIN 2215", CLASSICAL, "20", None),
    e(VBelt, "DIN 2215", CLASSICAL, "22", None),
    e(VBelt, "DIN 2215", CLASSICAL, "25", None),
    e(VBelt, "DIN 2215", CLASSICAL, "32", None),
    e(VBelt, "DIN 2215", CLASSICAL, "40", None),
    e(VBelt, "RMA IP-20", CLASSICAL, "A", None),
    e(VBelt, "RMA IP-20", CLASSICAL, "B", None),
    e(VBelt, "RMA IP-20", CLASSICAL, "C", None),
    e(VBelt, "RMA IP-20", CLASSICAL, "D", None),
    e(VBelt, "RMA IP-20", CLASSICAL, "AX", None),
    e(VBelt, "RMA IP-20", CLASSICAL, "BX", None),
    e(VBelt, "RMA IP-20", CLASSICAL, "CX", None),
    // Synchronous belts.
    e(Sync, "ISO 5296", TRAPEZOIDAL, "MXL", Some("MXL")),
    e(Sync, "ISO 5296", TRAPEZOIDAL, "XXL", None),
    e(Sync, "ISO 5296", TRAPEZOIDAL, "XL", Some("XL")),
    e(Sync, "ISO 5296", TRAPEZOIDAL, "L", Some("L")),
    e(Sync, "ISO 5296", TRAPEZOIDAL, "H", Some("H")),
    e(Sync, "ISO 5296", TRAPEZOIDAL, "XH", Some("XH")),
    e(Sync, "ISO 5296", TRAPEZOIDAL, "XXH", None),
    e(Sync, "HTD", CURVILINEAR, "3M", Some("3M")),
    e(Sync, "HTD", CURVILINEAR, "5M", Some("5M")),
    e(Sync, "HTD", CURVILINEAR, "8M", Some("8M")),
    e(Sync, "HTD", CURVILINEAR, "14M", Some("14M")),
    e(Sync, "DIN 7721", METRIC_T, "T2.5", None),
    e(Sync, "DIN 7721", METRIC_T, "T5", None),
    e(Sync, "DIN 7721", METRIC_T, "T10", None),
    e(Sync, "DIN 7721", METRIC_T, "T20", None),
    e(Sync, "AT", METRIC_T, "AT5", None),
    e(Sync, "AT", METRIC_T, "AT10", None),
    e(Sync, "AT", METRIC_T, "AT20", None),
    e(Sync, "ISO 5296", DOUBLE, "DXL", None),
    e(Sync, "ISO 5296", DOUBLE, "DL", None),
    e(Sync, "ISO 5296", DOUBLE, "DH", None),
    e(Sync, "DIN 7721", DOUBLE, "DT5", None),
    e(Sync, "DIN 7721", DOUBLE, "DT10", None),
    // Roller chains.
    e(Chain, "ISO 606", A_SERIES, "08A", Some("08A")),
    e(Chain, "ISO 606", A_SERIES, "10A", Some("10A")),
    e(Chain, "ISO 606", A_SERIES, "12A", Some("12A")),
    e(Chain, "ISO 606", A_SERIES, "16A", Some("16A")),
    e(Chain, "ISO 606", A_SERIES, "20A", Some("20A")),
    e(Chain, "ISO 606", A_SERIES, "24A", Some("24A")),
    e(Chain, "ANSI B29.1", A_SERIES, "25", None),
    e(Chain, "ANSI B29.1", A_SERIES, "35", None),
    e(Chain, "ANSI B29.1", A_SERIES, "40", Some("08A")),
    e(Chain, "ANSI B29.1", A_SERIES, "50", Some("10A")),
    e(Chain, "ANSI B29.1", A_SERIES, "60", Some("12A")),
    e(Chain, "ANSI B29.1", A_SERIES, "80", Some("16A")),
    e(Chain, "ANSI B29.1", A_SERIES, "100", Some("20A")),
    e(Chain, "ANSI B29.1", A_SERIES, "120", Some("24A")),
    e(Chain, "DIN 8188", A_SERIES, "08A", Some("08A")),
    e(Chain, "DIN 8188", A_SERIES, "10A", Some("10A")),
    e(Chain, "DIN 8188", A_SERIES, "12A", Some("12A")),
    e(Chain, "DIN 8188", A_SERIES, "16A", Some("16A")),
    e(Chain, "DIN 8188", A_SERIES, "20A", Some("20A")),
    e(Chain, "DIN 8188", A_SERIES, "24A", Some("24A")),
    e(Chain, "ISO 606", B_SERIES, "06B", Some("06B")),
    e(Chain, "ISO 606", B_SERIES, "08B", Some("08B")),
    e(Chain, "ISO 606", B_SERIES, "10B", Some("10B")),
    e(Chain, "ISO 606", B_SERIES, "12B", Some("12B")),
    e(Chain, "ISO 606", B_SERIES, "16B", Some("16B")),
    e(Chain, "ISO 606", B_SERIES, "20B", Some("20B")),
    e(Chain, "ISO 606", B_SERIES, "24B", Some("24B")),
    e(Chain, "DIN 8187", B_SERIES, "06B", Some("06B")),
    e(Chain, "DIN 8187", B_SERIES, "08B", Some("08B")),
    e(Chain, "DIN 8187", B_SERIES, "10B", Some("10B")),
    e(Chain, "DIN 8187", B_SERIES, "12B", Some("12B")),
    e(Chain, "DIN 8187", B_SERIES, "16B", Some("16B")),
    e(Chain, "DIN 8187", B_SERIES, "20B", Some("20B")),
    e(Chain, "DIN 8187", B_SERIES, "24B", Some("24B")),
    e(Chain, "ANSI B29.1", OTHER_CHAINS, "60H", None),
    e(Chain, "ANSI B29.1", OTHER_CHAINS, "80H", None),
    e(Chain, "ISO 1275", OTHER_CHAINS, "208A", None),
    e(Chain, "ISO 1275", OTHER_CHAINS, "210A", None),
    e(Chain, "ISO 1275", OTHER_CHAINS, "212A", None),
    e(Chain, "ISO 10190", OTHER_CHAINS, "428", None),
];

/// The entries of one generator, with their indices in [`LIBRARY`].
pub fn entries(drive: Drive) -> impl Iterator<Item = (usize, &'static Entry)> {
    LIBRARY
        .iter()
        .enumerate()
        .filter(move |(_, x)| x.drive == drive)
}

/// The categories of one generator, in the list's order.
pub fn categories(drive: Drive) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for (_, x) in entries(drive) {
        if !out.contains(&x.category) {
            out.push(x.category);
        }
    }
    out
}

/// The first entry of `drive` whose table row is `key` (the standard a
/// drive saved before the library took).
pub fn first_with(drive: Drive, key: &str) -> Option<usize> {
    entries(drive)
        .find(|(_, x)| x.key == Some(key))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every size with data names a row of our tables; every generator has
    /// sizes to choose and categories to filter by; no entry repeats.
    #[test]
    fn every_entry_has_its_row_or_a_reason() {
        for x in LIBRARY {
            match (x.drive, x.key) {
                (VBelt, Some(k)) => assert!(super::super::belt::v_section(k).is_some(), "{k}"),
                (Sync, Some(k)) => assert!(super::super::belt::sync_profile(k).is_some(), "{k}"),
                (Chain, Some(k)) => assert!(super::super::chain::chain(k).is_some(), "{k}"),
                (_, None) => assert!(x.reason().is_some()),
            }
        }
        for d in [VBelt, Sync, Chain] {
            assert!(categories(d).len() >= 2, "{d:?}");
            assert!(entries(d).any(|(_, x)| x.key.is_some()));
        }
        for (i, a) in LIBRARY.iter().enumerate() {
            assert!(
                LIBRARY[i + 1..]
                    .iter()
                    .all(|b| (b.drive, b.standard, b.name) != (a.drive, a.standard, a.name)),
                "{}",
                a.label()
            );
        }
        // Every row of our tables is in the library.
        for s in super::super::belt::V_SECTIONS {
            assert!(first_with(VBelt, s.name).is_some(), "{}", s.name);
        }
        for s in super::super::belt::SYNC_PROFILES {
            assert!(first_with(Sync, s.name).is_some(), "{}", s.name);
        }
        for s in super::super::chain::CHAINS {
            assert!(first_with(Chain, s.name).is_some(), "{}", s.name);
        }
    }
}
