//! The fit a generated hub's bore is meant to be made to (audit 2026-12-11):
//! the generators cut a gear's, pulley's or cam's bore at the shaft's nominal
//! diameter and leave its tolerance to a note, as a drawing would — the
//! geometry stays nominal, the document's Properties get a custom property
//! *Bore Fit* (`Ø20 H7 (+0.021 / 0)`) that a drawing's text can show.
//!
//! H7 is the hole of the hole-basis system's usual hub fits (H7/k6, H7/m6,
//! H7/n6, H7/p6 with the shaft's own tolerance deciding the kind of fit), as
//! the freely available summaries of the ISO system of limits and fits list
//! them (for instance the *Engineering fit* article of Wikipedia). The limits
//! come from the tolerance grades and deviations already used by Edit
//! Dimension (`drawing::fits`). The shaft's tolerance is the user's choice
//! and is not noted.

use crate::document::iprops::{CustomProperty, PropValue};
use crate::document::{DocumentId, Project};

/// The fit a generated bore is noted with.
pub const BORE_FIT: &str = "H7";

/// The name of the custom property the note goes into.
pub const BORE_FIT_PROPERTY: &str = "Bore Fit";

/// The note of a bore Ø`d` made to `code`: `Ø20 H7 (+0.021 / 0)`. `None`
/// for no bore (`d` ≤ 0), an unknown code or a size past the tables (500 mm).
pub fn note(d: f64, code: &str) -> Option<String> {
    if d.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return None;
    }
    let (upper, lower) = crate::drawing::fits::deviations(code, d)?;
    let dev = |v: f64| {
        if v.abs() < 5e-7 {
            "0".to_owned()
        } else {
            format!("{v:+.3}")
        }
    };
    Some(format!(
        "Ø{} {code} ({} / {})",
        crate::part::hole::num(d, 3),
        dev(upper),
        dev(lower)
    ))
}

/// Writes the [`BORE_FIT`] note of a Ø`d` bore into document `doc`'s
/// Properties (custom property [`BORE_FIT_PROPERTY`], replaced when there).
/// Nothing for no bore. Returns whether a note was written.
pub fn write(project: &mut Project, doc: DocumentId, d: f64) -> bool {
    write_as(project, doc, d, BORE_FIT, BORE_FIT_PROPERTY)
}

/// Writes the note of a Ø`d` hole made to `code` into document `doc`'s
/// custom property `property` (replaced when there): a pin's *Pin Hole
/// Fit*. Returns whether a note was written.
pub fn write_as(
    project: &mut Project,
    doc: DocumentId,
    d: f64,
    code: &str,
    property: &str,
) -> bool {
    let Some(text) = note(d, code) else {
        return false;
    };
    let Some(x) = project.document_mut(doc) else {
        return false;
    };
    let custom = &mut x.properties.custom;
    let value = PropValue::Text(text);
    match custom.iter_mut().find(|c| c.name == property) {
        Some(c) => c.value = value,
        None => custom.push(CustomProperty {
            name: property.into(),
            value,
        }),
    }
    true
}

/// The bore a generator gave `part`: its stored `bore` (Spur Gears: from the
/// picked shaft) or its panel's *Bore* row (the cams). `None`: no bore.
pub fn bore_of(part: &crate::part::PartDocument) -> Option<f64> {
    let e = part.element.as_ref()?;
    e.extra
        .get("bore")
        .copied()
        .or_else(|| e.values.iter().find(|v| v.label == "Bore")?.num)
        .filter(|&d| d > 0.0)
}

/// The note written into document `doc`, if any.
pub fn read(project: &Project, doc: DocumentId) -> Option<String> {
    project
        .document(doc)?
        .properties
        .custom
        .iter()
        .find(|c| c.name == BORE_FIT_PROPERTY)
        .map(|c| c.value.text())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ISO 286 H7: 0 / +IT7 (Ø20: IT7 = 21 µm; Ø40: 25 µm; Ø23.5: 21 µm,
    /// the 18–30 step; Ø12: 18 µm).
    #[test]
    fn h7_notes() {
        assert_eq!(note(20.0, "H7").as_deref(), Some("Ø20 H7 (+0.021 / 0)"));
        assert_eq!(note(40.0, "H7").as_deref(), Some("Ø40 H7 (+0.025 / 0)"));
        assert_eq!(note(23.5, "H7").as_deref(), Some("Ø23.5 H7 (+0.021 / 0)"));
        assert_eq!(note(12.0, "H7").as_deref(), Some("Ø12 H7 (+0.018 / 0)"));
        assert_eq!(note(0.0, "H7"), None);
        assert_eq!(note(600.0, "H7"), None);
    }

    #[test]
    fn written_once_and_replaced() {
        let mut p = Project::new("T");
        let d = p.add_document(
            "Gear",
            crate::document::DocumentData::Part(crate::part::PartDocument::default()),
        );
        assert!(write(&mut p, d, 20.0));
        assert!(write(&mut p, d, 25.0));
        let doc = p.document(d).unwrap();
        assert_eq!(doc.properties.custom.len(), 1);
        assert_eq!(read(&p, d).as_deref(), Some("Ø25 H7 (+0.021 / 0)"));
        assert!(!write(&mut p, d, 0.0));
    }
}
