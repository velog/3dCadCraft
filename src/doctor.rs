//! **Design Doctor** (spec 0.22): every problem of a document in one list, GUI-free.
//!
//! It finds nothing of its own: each row comes from what already knows about the problem —
//! Sketch Doctor's [`Sketch::diagnose`](crate::sketch::Sketch::diagnose) per sketch, a sketch's
//! `health` (lost placement or projection), `PartDocument::feature_health` (sick features, sick
//! 3D sketches, Suppress if conditions that cannot be evaluated), the assembly solve's
//! [`Solved::sick`] (lost geometry, relationships that cannot be met), Pattern Component's
//! health and a drawing's orphaned annotations. Each row says what it concerns, why, and which
//! treatments the GUI can offer; the safe ones are Sketch Doctor's (applied through
//! [`Sketch::treat`](crate::sketch::Sketch::treat), checked like a constraint commit).
//!
//! The status-bar marker counts the same rows as the window: [`sketch_health_count`] (Sketch
//! Doctor on every sketch, `feature_health`) and [`body_issues`], which the GUI caches by the
//! document's state and the body's signature (rule 20: computed when they change, never per frame).
//! [`quick_count`] is the health-only count (no diagnosis).

use std::collections::HashMap;

use crate::assembly::solve::Solved;
use crate::document::AssemblyDocument;
use crate::part::PartDocument;
use crate::sketch::{DoctorOptions, Point2, ProblemKind, Treatment};

/// How bad a problem is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Something does not build, solve or resolve.
    Error,
    /// The document builds, but something is likely to break or is not as meant.
    Warning,
}

impl Severity {
    /// The word for the list.
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "Error",
            Severity::Warning => "Warning",
        }
    }
}

/// What a problem concerns (by index *and* id: the index to act at once, the id to check that
/// the list still matches the document).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    /// A 2D sketch of the part (`PartDocument::sketches[index]`).
    Sketch {
        /// Its index in `PartDocument::sketches`.
        index: usize,
        /// Its id.
        id: String,
    },
    /// A 3D sketch of the part (by id).
    Sketch3d {
        /// Its id.
        id: String,
    },
    /// A feature of the part (`PartDocument::features[index]`).
    Feature {
        /// Its index in `PartDocument::features`.
        index: usize,
        /// Its id.
        id: String,
    },
    /// A body of the part by its persistent name (Repair Bodies' Find Errors).
    Body {
        /// The body's persistent name.
        name: String,
    },
    /// Something of the part known only by the id `feature_health` gives it.
    PartItem {
        /// The id.
        id: String,
    },
    /// An assembly relationship (constraint or joint) by id.
    Relationship(u32),
    /// A Pattern Component by id.
    ComponentPattern(u32),
    /// The assembly as a whole (its relationships do not all hold).
    Assembly,
    /// An annotation of the active drawing sheet by id.
    Annotation(u32),
}

/// The browser group a row belongs to (the window's sections).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Area {
    /// 2D and 3D sketches.
    Sketches,
    /// Features.
    Features,
    /// Bodies (Repair Bodies' Find Errors).
    Bodies,
    /// Assembly relationships.
    Relationships,
    /// Component patterns.
    Patterns,
    /// Drawing annotations.
    Annotations,
}

impl Area {
    /// The section's title.
    pub fn title(self) -> &'static str {
        match self {
            Area::Sketches => "Sketches",
            Area::Features => "Features",
            Area::Bodies => "Bodies",
            Area::Relationships => "Relationships",
            Area::Patterns => "Component patterns",
            Area::Annotations => "Annotations",
        }
    }
}

/// A treatment the window can offer for a row.
#[derive(Clone, Debug, PartialEq)]
pub enum Remedy {
    /// One of Sketch Doctor's repairs on the row's sketch.
    Sketch(Treatment),
    /// Open the sketch (Edit Sketch).
    EditSketch,
    /// Open the feature's panel (Edit Feature).
    EditFeature,
    /// Suppress the feature and its dependents (Suppress Features).
    SuppressFeature,
    /// Open the relationship in its panel.
    EditRelationship,
    /// Suppress the relationship.
    SuppressRelationship,
    /// Delete the relationship.
    DeleteRelationship,
    /// Open the component pattern in its panel.
    EditPattern,
    /// Open Repair Bodies on its Find Errors tab.
    RepairBodies,
}

impl Remedy {
    /// The button's text.
    pub fn label(&self) -> &'static str {
        match self {
            Remedy::Sketch(t) => t.label(),
            Remedy::EditSketch => "Edit Sketch",
            Remedy::EditFeature => "Edit Feature",
            Remedy::SuppressFeature => "Suppress Feature",
            Remedy::EditRelationship => "Edit Relationship",
            Remedy::SuppressRelationship => "Suppress Relationship",
            Remedy::DeleteRelationship => "Delete Relationship",
            Remedy::EditPattern => "Edit Pattern",
            Remedy::RepairBodies => "Repair Bodies",
        }
    }

    /// Whether it changes the document (else it only opens something).
    pub fn changes(&self) -> bool {
        matches!(
            self,
            Remedy::Sketch(_)
                | Remedy::SuppressFeature
                | Remedy::SuppressRelationship
                | Remedy::DeleteRelationship
        )
    }
}

/// One problem of the document.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    /// What it concerns.
    pub subject: Subject,
    /// Its section of the list.
    pub area: Area,
    /// Error or warning.
    pub severity: Severity,
    /// The subject's display name (`Sketch2`, `Extrusion1`, `Mate:3`).
    pub name: String,
    /// What is wrong, short (`Open end`, `Sick feature`).
    pub title: String,
    /// Why, in a sentence.
    pub cause: String,
    /// The sketch problem's kind (Sketch Doctor's rows), for the row's picture.
    pub sketch_kind: Option<ProblemKind>,
    /// Where to look in the sketch (Sketch Doctor's rows).
    pub at: Option<Point2>,
    /// Treatments, the recommended one first.
    pub remedies: Vec<Remedy>,
    /// The first remedy is safe to apply without asking (Fix All Safe).
    pub safe: bool,
}

impl Issue {
    /// One line for the list.
    pub fn text(&self) -> String {
        format!("{}: {}", self.name, self.title)
    }

    /// The remedy Fix All Safe would apply.
    pub fn safe_remedy(&self) -> Option<&Remedy> {
        self.remedies.first().filter(|_| self.safe)
    }
}

/// Sketch Doctor's options for sketch `i` of `part`: every test, the sketch's reference
/// (projected) curves left out, as the open sketch's panel does.
pub fn sketch_options(part: &PartDocument, i: usize) -> DoctorOptions {
    let mut o = DoctorOptions::default();
    if let Some(ps) = part.sketches.get(i) {
        o.ignore = ps
            .sketch
            .entities()
            .map(|(e, _)| e)
            .filter(|e| ps.is_reference(*e))
            .collect();
    }
    o
}

/// The problems of sketch `i`: its health, then Sketch Doctor's findings.
pub fn sketch_issues(part: &PartDocument, i: usize) -> Vec<Issue> {
    let Some(ps) = part.sketches.get(i) else {
        return Vec::new();
    };
    let subject = Subject::Sketch {
        index: i,
        id: ps.id.clone(),
    };
    let mut out = Vec::new();
    if let Some(h) = &ps.health {
        out.push(Issue {
            subject: subject.clone(),
            area: Area::Sketches,
            severity: Severity::Error,
            name: ps.name.clone(),
            title: "Sick sketch".into(),
            cause: format!(
                "{h}. The sketch keeps its last good place; Redefine it on other geometry or edit what it projects."
            ),
            sketch_kind: None,
            at: None,
            remedies: vec![Remedy::EditSketch],
            safe: false,
        });
    }
    // A sketch with only reference geometry or nothing at all has nothing to diagnose.
    if ps.sketch.entities().next().is_none() {
        return out;
    }
    for p in ps.sketch.diagnose(&sketch_options(part, i)) {
        let mut remedies: Vec<Remedy> = p.treatments.iter().cloned().map(Remedy::Sketch).collect();
        remedies.push(Remedy::EditSketch);
        out.push(Issue {
            subject: subject.clone(),
            area: Area::Sketches,
            severity: if p.kind.is_error() {
                Severity::Error
            } else {
                Severity::Warning
            },
            name: ps.name.clone(),
            title: p.text(),
            cause: sketch_cause(p.kind).into(),
            sketch_kind: Some(p.kind),
            at: Some(p.at),
            safe: p.safe && !p.treatments.is_empty(),
            remedies,
        });
    }
    out
}

/// A sentence on why a sketch problem matters (shorter than Sketch Doctor's explanation).
fn sketch_cause(kind: ProblemKind) -> &'static str {
    match kind {
        ProblemKind::Gap => "Two ends almost meet: the outline is not closed and gives no profile.",
        ProblemKind::EndNearCurve => "An end stops just short of (or a hair past) another curve.",
        ProblemKind::OpenLoop => "A chain of curves whose ends are open bounds no area.",
        ProblemKind::Dangling => "A curve sticks out of a closed region into an open end.",
        ProblemKind::Overshoot => "A curve runs past the corner it should end in.",
        ProblemKind::OpenEnd => "A curve connected to nothing, outside every closed loop.",
        ProblemKind::Duplicate => "The same curve is drawn twice; profiles may come out wrong.",
        ProblemKind::Overlap => "Two curves lie partly on each other.",
        ProblemKind::Tiny => "A curve shorter than the limit, often left by an import.",
        ProblemKind::SelfIntersection => "A loop crosses itself and cannot be one profile.",
        ProblemKind::LooseCoincidence => "Points lie on one another without being tied.",
        ProblemKind::Redundant => "Constraints repeat what others already say.",
        ProblemKind::Conflict => "The constraints cannot all hold: the sketch does not solve.",
    }
}

/// Every problem of a part: its sketches (health and Sketch Doctor), 3D sketches and features
/// (`feature_health`). Runs Sketch Doctor on every sketch, so it is for the window's Analyze,
/// not for every frame.
pub fn part_issues(part: &PartDocument) -> Vec<Issue> {
    let mut out = Vec::new();
    for i in 0..part.sketches.len() {
        out.extend(sketch_issues(part, i));
    }
    out.extend(health_issues(part));
    out.extend(body_issues(part));
    out
}

/// Repair Bodies' Find Errors on every body of the part (spec 7.7d): one row per body and kind
/// of error. A surface body's free outline is no error (its openings are left out), but a gap
/// to another surface is (not stitched); mesh bodies are not checked.
pub fn body_issues(part: &PartDocument) -> Vec<Issue> {
    use crate::part::repair::{self, ErrorKind, Health};
    let names = repair::candidates(part);
    if names.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for r in repair::find_errors(&part.body, &names) {
        if matches!(r.health, Health::Healthy | Health::NotChecked) {
            continue;
        }
        for kind in ErrorKind::ALL {
            // A surface's own outline is no hole in it.
            if r.surface && kind == ErrorKind::Opening {
                continue;
            }
            let found: Vec<_> = r.of(kind).collect();
            let Some(first) = found.first() else {
                continue;
            };
            let worst = found
                .iter()
                .map(|f| f.severity)
                .max()
                .unwrap_or(first.severity);
            out.push(Issue {
                subject: Subject::Body {
                    name: r.body.clone(),
                },
                area: Area::Bodies,
                severity: if worst == repair::Severity::Error {
                    Severity::Error
                } else {
                    Severity::Warning
                },
                name: r.body.clone(),
                title: format!("{} ({})", kind.folder(), found.len()),
                cause: format!(
                    "{} ({}). Repair Bodies' {} mends it.",
                    first.text,
                    r.health.label(),
                    kind.repair()
                ),
                sketch_kind: None,
                at: None,
                remedies: vec![Remedy::RepairBodies],
                safe: false,
            });
        }
    }
    out
}

/// The problems `feature_health` holds (sick features and 3D sketches, Suppress if conditions),
/// in history order; cheap.
pub fn health_issues(part: &PartDocument) -> Vec<Issue> {
    let mut out = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for s in &part.sketches3d {
        if let Some(h) = part.feature_health.get(&s.id) {
            seen.push(&s.id);
            out.push(Issue {
                subject: Subject::Sketch3d { id: s.id.clone() },
                area: Area::Sketches,
                severity: Severity::Error,
                name: s.name.clone(),
                title: "Sick 3D sketch".into(),
                cause: format!("{h}."),
                sketch_kind: None,
                at: None,
                remedies: vec![Remedy::EditSketch],
                safe: false,
            });
        }
    }
    for (k, f) in part.features.iter().enumerate() {
        let Some(h) = part.feature_health.get(f.id()) else {
            continue;
        };
        seen.push(f.id());
        let condition = h.starts_with("Suppress if");
        out.push(Issue {
            subject: Subject::Feature {
                index: k,
                id: f.id().to_owned(),
            },
            area: Area::Features,
            severity: if condition {
                Severity::Warning
            } else {
                Severity::Error
            },
            name: f.name().to_owned(),
            title: if condition {
                "Condition cannot be evaluated".into()
            } else {
                "Sick feature".into()
            },
            cause: if condition {
                format!("{h}. The feature is built as if the condition were false.")
            } else {
                format!("{h}. The feature is skipped; the rest of the part still builds.")
            },
            sketch_kind: None,
            at: None,
            remedies: vec![Remedy::EditFeature, Remedy::SuppressFeature],
            safe: false,
        });
    }
    let mut rest: Vec<(&String, &String)> = part
        .feature_health
        .iter()
        .filter(|(id, _)| !seen.contains(&id.as_str()))
        .collect();
    rest.sort();
    for (id, h) in rest {
        out.push(Issue {
            subject: Subject::PartItem { id: id.clone() },
            area: Area::Features,
            severity: Severity::Error,
            name: id.clone(),
            title: "Problem".into(),
            cause: format!("{h}."),
            sketch_kind: None,
            at: None,
            remedies: Vec::new(),
            safe: false,
        });
    }
    out
}

/// Every problem of an assembly after the solve `solved`: relationships that lost their
/// geometry or cannot be met, an assembly that does not solve, patterns that could not place
/// their copies (`patterns`: id → why).
pub fn assembly_issues(
    a: &AssemblyDocument,
    solved: &Solved,
    patterns: &HashMap<u32, String>,
) -> Vec<Issue> {
    let mut out = Vec::new();
    let occ_name = |id: u32| {
        a.find(id)
            .map_or_else(|| format!("component {id}"), |o| o.name.clone())
    };
    for (id, why) in &solved.sick {
        let (name, parts) = match a.constraint(*id) {
            Some(c) => (
                c.name.clone(),
                format!(
                    " ({} and {})",
                    occ_name(c.a.occurrence()),
                    occ_name(c.b.occurrence())
                ),
            ),
            None => (format!("Relationship {id}"), String::new()),
        };
        let unmet = why.contains("cannot be met");
        out.push(Issue {
            subject: Subject::Relationship(*id),
            area: Area::Relationships,
            severity: Severity::Error,
            name,
            title: if unmet {
                "Cannot be met".into()
            } else {
                "Sick relationship".into()
            },
            cause: if unmet {
                format!(
                    "{why}{parts}. The other relationships hold the components elsewhere: edit or suppress one of them."
                )
            } else {
                format!("{why}{parts}. Pick the geometry again in Edit, or delete the relationship.")
            },
            sketch_kind: None,
            at: None,
            remedies: vec![
                Remedy::EditRelationship,
                Remedy::SuppressRelationship,
                Remedy::DeleteRelationship,
            ],
            safe: false,
        });
    }
    let active = a.constraints.iter().any(|c| !c.suppressed);
    if active && !solved.converged && solved.sick.is_empty() {
        out.push(Issue {
            subject: Subject::Assembly,
            area: Area::Relationships,
            severity: Severity::Warning,
            name: "Assembly".into(),
            title: "Relationships do not all hold".into(),
            cause: format!(
                "The last solve stopped {:.4} away from meeting every relationship; some of them may contradict each other.",
                solved.residual
            ),
            sketch_kind: None,
            at: None,
            remedies: Vec::new(),
            safe: false,
        });
    }
    let mut ids: Vec<&u32> = patterns.keys().collect();
    ids.sort();
    for id in ids {
        let name = a
            .patterns
            .iter()
            .find(|p| p.id == *id)
            .map_or_else(|| format!("Pattern {id}"), |p| p.name.clone());
        out.push(Issue {
            subject: Subject::ComponentPattern(*id),
            area: Area::Patterns,
            severity: Severity::Error,
            name,
            title: "Copies not placed".into(),
            cause: format!("{}.", patterns[id]),
            sketch_kind: None,
            at: None,
            remedies: vec![Remedy::EditPattern],
            safe: false,
        });
    }
    out
}

/// The orphaned annotations of a drawing sheet (`orphans`: annotation id, its name, why).
pub fn annotation_issues(orphans: &[(u32, String, String)]) -> Vec<Issue> {
    orphans
        .iter()
        .map(|(id, name, why)| Issue {
            subject: Subject::Annotation(*id),
            area: Area::Annotations,
            severity: Severity::Warning,
            name: name.clone(),
            title: "Orphaned annotation".into(),
            cause: format!("{why}. It is kept and marked on the sheet; reattach it or delete it."),
            sketch_kind: None,
            at: None,
            remedies: Vec::new(),
            safe: false,
        })
        .collect()
}

/// How many rows [`part_issues`] gives for the sketches and `feature_health` (Sketch Doctor runs on
/// every sketch: call it when the part changed, not every frame). With `body_issues(part).len()` it
/// is the window's row count.
pub fn sketch_health_count(part: &PartDocument) -> usize {
    (0..part.sketches.len())
        .map(|i| sketch_issues(part, i).len())
        .sum::<usize>()
        + health_issues(part).len()
}

/// The health-only count: sick sketches and `feature_health` entries (no Sketch Doctor run).
pub fn quick_count(part: &PartDocument) -> usize {
    part.sketches.iter().filter(|s| s.health.is_some()).count() + part.feature_health.len()
}

/// Fix All Safe on a part: every sketch's safe Sketch Doctor repairs (each checked like a
/// constraint commit, ids found again after each), then the sketches that changed solved again.
/// Returns how many repairs were made; the caller regenerates.
pub fn fix_all_safe(part: &mut PartDocument) -> usize {
    let mut fixed = 0;
    for i in 0..part.sketches.len() {
        let o = sketch_options(part, i);
        let n = part.sketches[i].sketch.fix_all_safe(&o);
        if n > 0 {
            part.solve_sketch(i);
            fixed += n;
        }
    }
    fixed
}

/// Applies Sketch Doctor's `t` to sketch `i` of `part` and solves it (rule 5: refused = the
/// sketch as it was). The caller regenerates.
pub fn treat_sketch(part: &mut PartDocument, i: usize, t: &Treatment) -> Result<(), String> {
    let ps = part
        .sketches
        .get_mut(i)
        .ok_or_else(|| "the sketch no longer exists".to_owned())?;
    ps.sketch.treat(t).map_err(|e| e.to_string())?;
    part.solve_sketch(i);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::PartSketch;
    use crate::sketch::{Point2, Sketch};

    /// A part with a box and a sketch: an open L of two lines plus a gap of 0.05 mm.
    fn part_with_open_sketch() -> PartDocument {
        let mut part = PartDocument::with_box("Box1", [10.0, 10.0, 10.0]).expect("box");
        let mut sk = Sketch::default();
        sk.add_line(Point2::new(0.0, 0.0), Point2::new(20.0, 0.0));
        sk.add_line(Point2::new(20.05, 0.0), Point2::new(20.05, 20.0));
        let mut ps = PartSketch::new("Sketch9", sk);
        ps.id = "Sketch9".into();
        part.sketches.push(ps);
        part
    }

    #[test]
    fn a_clean_part_has_no_issue() {
        let part = PartDocument::with_box("Box1", [10.0, 10.0, 10.0]).expect("box");
        assert!(part_issues(&part).is_empty());
        assert_eq!(quick_count(&part), 0);
    }

    #[test]
    fn sketch_problems_come_from_sketch_doctor() {
        let part = part_with_open_sketch();
        let i = part.sketches.len() - 1;
        let issues = part_issues(&part);
        let direct = part.sketches[i].sketch.diagnose(&sketch_options(&part, i));
        let ours: Vec<&Issue> = issues
            .iter()
            .filter(|x| matches!(&x.subject, Subject::Sketch { index, .. } if *index == i))
            .collect();
        assert_eq!(ours.len(), direct.len());
        assert!(
            ours.iter()
                .any(|x| x.sketch_kind == Some(ProblemKind::Gap) && x.safe)
        );
        assert!(
            ours.iter()
                .all(|x| x.area == Area::Sketches && x.name == "Sketch9")
        );
        // Every sketch row offers Edit Sketch last.
        assert!(
            ours.iter()
                .all(|x| x.remedies.last() == Some(&Remedy::EditSketch))
        );
        // Sketch Doctor's findings are not health: the marker stays cheap and silent.
        assert_eq!(quick_count(&part), 0);
    }

    #[test]
    fn fix_all_safe_closes_the_gap_and_the_problem_goes() {
        let mut part = part_with_open_sketch();
        let i = part.sketches.len() - 1;
        let before = sketch_issues(&part, i);
        let n = fix_all_safe(&mut part);
        assert!(n >= 1);
        let after = sketch_issues(&part, i);
        assert!(
            !after
                .iter()
                .any(|x| x.sketch_kind == Some(ProblemKind::Gap)),
            "{after:?}"
        );
        assert!(after.len() < before.len());
    }

    #[test]
    fn a_refused_treatment_leaves_the_sketch_as_it_was() {
        let mut part = part_with_open_sketch();
        let i = part.sketches.len() - 1;
        let before = serde_json::to_string(&part.sketches[i].sketch).expect("json");
        // A constraint that does not exist cannot be removed.
        let r = treat_sketch(&mut part, i, &Treatment::Remove(Default::default()));
        assert!(r.is_err());
        let after = serde_json::to_string(&part.sketches[i].sketch).expect("json");
        assert_eq!(before, after);
    }

    #[test]
    fn sick_features_and_sketches_are_listed_in_history_order() {
        let mut part = part_with_open_sketch();
        let fid = part.features[0].id().to_owned();
        part.feature_health
            .insert(fid.clone(), "the face Box1:Top is gone".into());
        part.feature_health
            .insert("Ghost7".into(), "something lost".into());
        part.sketches[0].health = Some("its face is gone".into());
        let issues = part_issues(&part);
        let feature = issues
            .iter()
            .find(|x| matches!(&x.subject, Subject::Feature { id, .. } if *id == fid))
            .expect("feature row");
        assert_eq!(feature.severity, Severity::Error);
        assert_eq!(
            feature.remedies,
            vec![Remedy::EditFeature, Remedy::SuppressFeature]
        );
        assert!(feature.cause.contains("Box1:Top"));
        assert!(issues.iter().any(|x| x.subject
            == Subject::PartItem {
                id: "Ghost7".into()
            }));
        assert!(
            issues
                .iter()
                .any(|x| matches!(&x.subject, Subject::Sketch { index: 0, .. })
                    && x.title == "Sick sketch")
        );
        assert_eq!(quick_count(&part), 3);
        // The marker counts what the window lists, Sketch Doctor's rows included.
        assert_eq!(
            sketch_health_count(&part) + body_issues(&part).len(),
            issues.len()
        );
        assert!(sketch_health_count(&part) > quick_count(&part));
    }

    #[test]
    fn a_condition_that_cannot_be_read_is_a_warning() {
        let mut part = PartDocument::with_box("Box1", [10.0, 10.0, 10.0]).expect("box");
        let fid = part.features[0].id().to_owned();
        part.feature_health
            .insert(fid, "Suppress if: unknown name 'w'".into());
        let issues = health_issues(&part);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].severity, Severity::Warning);
    }

    #[test]
    fn sick_relationships_and_patterns_are_listed() {
        let a = AssemblyDocument::default();
        let solved = Solved {
            sick: vec![
                (4, "its face Extrusion1:Top is gone".into()),
                (5, "it cannot be met, off by 2.000".into()),
            ],
            ..Default::default()
        };
        let mut patterns = HashMap::new();
        patterns.insert(9, "the place Mate:2 is gone".to_owned());
        let issues = assembly_issues(&a, &solved, &patterns);
        assert_eq!(issues.len(), 3);
        assert_eq!(issues[0].title, "Sick relationship");
        assert_eq!(issues[1].title, "Cannot be met");
        assert_eq!(issues[2].subject, Subject::ComponentPattern(9));
        assert!(issues[0].remedies.contains(&Remedy::DeleteRelationship));
    }

    #[test]
    fn an_assembly_without_relationships_never_reports_a_failed_solve() {
        let a = AssemblyDocument::default();
        let solved = Solved::default();
        assert!(assembly_issues(&a, &solved, &HashMap::new()).is_empty());
    }

    #[test]
    fn orphans_are_warnings() {
        let rows = annotation_issues(&[(3, "Dimension 3".into(), "its edge is gone".into())]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].severity, Severity::Warning);
        assert_eq!(rows[0].subject, Subject::Annotation(3));
    }
}
