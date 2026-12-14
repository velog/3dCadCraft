//! One browser node per generator run (spec 6.2-design-calculators §4e,
//! Inventor: the components a Design Accelerator generator makes are grouped
//! under one node, with Edit using Design Accelerator and Delete on it).
//!
//! A run is recorded by what its OK changed: [`record`] compares the project
//! before and after it and lists the occurrences, relationships, motion links
//! and design-file documents it added, the features it cut into parts that
//! were there before (teeth, keyways, hub grooves, pin holes; the coordinate
//! systems it made to seat elements on, in the assembly's tools part) and the
//! existing parts it used (Feature and Existing insertion kinds). Nothing is
//! asked of the generators themselves, so every generator is grouped the same
//! way. [`delete`] removes all of it in one step (all or nothing, rule 5):
//! the occurrences, the relationships and motion links, the cut features, the
//! documents no occurrence places any more, and the run's record.
//!
//! GUI-free; the browser node is `gui/generated.rs`.

use std::rc::Rc;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::relation::GeomRef;
use super::tree::{self, Linked};
use crate::document::{AssemblyDocument, DocRef, DocumentData, DocumentId, Project};
use crate::kernel::Transform3;
use crate::part::PartDocument;

/// Features a run cut into a part that was there before it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeneratedCut {
    /// The part (in the top file's terms; a linked file's part too).
    pub component: DocRef,
    /// The features' ids, in the order they were added.
    pub features: Vec<String>,
}

/// What one generator run made.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GeneratedSet {
    /// Stable id (never reused in the assembly).
    pub id: u32,
    /// The node's name (`Spur Gears:1`).
    pub name: String,
    /// The generator's command id (`design.spur_gear`).
    pub command: String,
    /// Occurrences the run placed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrences: Vec<u32>,
    /// Occurrences that were there before and stand for an element (a part
    /// the teeth were cut into, an existing pulley): never removed by
    /// [`delete`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub existing: Vec<u32>,
    /// Relationships it added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<u32>,
    /// Motion links it added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<u32>,
    /// Features it cut into parts that were there before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cuts: Vec<GeneratedCut>,
    /// Documents of the design file it made (the generated parts).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub documents: Vec<DocumentId>,
    /// The generator's input when no part of the run keeps it (a run that
    /// only cut features, or calculated only: No Model / Virtual).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<crate::design::Element>,
    /// The picks of such a run, by selector key, so Edit makes it again on
    /// the same geometry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picks: Vec<(String, GeomRef)>,
}

impl GeneratedSet {
    /// Whether the run left nothing in the model (calculation only).
    pub fn is_virtual(&self) -> bool {
        self.occurrences.is_empty() && self.cuts.is_empty() && self.existing.is_empty()
    }
}

fn asm_in(p: &Project, id: DocumentId) -> Option<&AssemblyDocument> {
    match p.document(id).map(|d| &d.data) {
        Some(DocumentData::Assembly(a)) => Some(a),
        _ => None,
    }
}

fn asm_in_mut(p: &mut Project, id: DocumentId) -> Result<&mut AssemblyDocument, String> {
    match p.document_mut(id).map(|d| &mut d.data) {
        Some(DocumentData::Assembly(a)) => Ok(a),
        _ => Err("not an assembly".into()),
    }
}

/// The feature ids of part `r` as `p` (and its linked files) hold it.
fn feature_ids(p: &Project, linked: &Linked, r: DocRef) -> Option<Vec<String>> {
    let part = match r.library {
        None => match p.document(r.document).map(|d| &d.data) {
            Some(DocumentData::Part(x)) => x,
            _ => return None,
        },
        Some(lib) => {
            let file: &Project = match p.linked_edits.get(&lib) {
                Some(f) => f,
                None => linked.get(lib)?,
            };
            match file.document(r.document).map(|d| &d.data) {
                Some(DocumentData::Part(x)) => x,
                _ => return None,
            }
        }
    };
    Some(part.features.iter().map(|f| f.id().to_owned()).collect())
}

/// Every part an occurrence of `asm` (at any depth) places, in the top
/// file's terms, with the top occurrence holding it.
fn parts_placed(
    p: &Project,
    linked: &Linked,
    asm_id: DocumentId,
    asm: &AssemblyDocument,
) -> Vec<(DocRef, u32)> {
    let mut out: Vec<(DocRef, u32)> = Vec::new();
    for leaf in tree::leaves(p, linked, DocRef::local(asm_id), asm) {
        let r = leaf.component;
        if !out.iter().any(|(x, _)| *x == r) {
            out.push((r, leaf.path.first().copied().unwrap_or(0)));
        }
    }
    // The tools part is hidden, so it is no leaf: its seats count too.
    if let Some(f) = &asm.features
        && let Some(o) = asm.find(f.occurrence)
        && !out.iter().any(|(x, _)| *x == o.component)
    {
        out.push((o.component, o.id));
    }
    out
}

/// What the run that turned `before` into `after` made in assembly
/// `asm_id` (`linked`: the linked files as `before` reads them). `command`
/// names the generator, `existing` the occurrences that stand for an element
/// without being cut (Existing); occurrences whose part was cut are added to
/// them.
pub fn record(
    before: &Project,
    after: &Project,
    linked: &Linked,
    asm_id: DocumentId,
    command: &str,
    existing: &[u32],
) -> GeneratedSet {
    let (Some(a0), Some(a1)) = (asm_in(before, asm_id), asm_in(after, asm_id)) else {
        return GeneratedSet::default();
    };
    // The assembly's tools part (its seats' coordinate systems) is shared by
    // every run: never one run's occurrence or document, its new features
    // are the run's cuts.
    let tools_after = a1.features.as_ref().map(|f| f.occurrence);
    let tools_doc = tools_after
        .and_then(|t| a1.find(t))
        .filter(|o| o.component.library.is_none())
        .map(|o| o.component.document);
    let occurrences: Vec<u32> = a1
        .occurrences
        .iter()
        .map(|o| o.id)
        .filter(|id| a0.find(*id).is_none() && Some(*id) != tools_after)
        .collect();
    let constraints: Vec<u32> = a1
        .constraints
        .iter()
        .map(|c| c.id)
        .filter(|id| a0.constraint(*id).is_none())
        .collect();
    let links: Vec<u32> = a1
        .motion
        .links
        .iter()
        .map(|l| l.id)
        .filter(|id| !a0.motion.links.iter().any(|l| l.id == *id))
        .collect();
    let documents: Vec<DocumentId> = after
        .documents()
        .iter()
        .map(|d| d.id)
        .filter(|id| before.document(*id).is_none() && Some(*id) != tools_doc)
        .collect();
    let mut cuts = Vec::new();
    let mut used: Vec<u32> = existing.to_vec();
    let tools = a0.features.as_ref().map(|f| f.occurrence);
    // The tools part may be made by the run itself (its first seat).
    let mut placed = parts_placed(before, linked, asm_id, a0);
    if let (None, Some(t)) = (tools, tools_after)
        && let Some(o) = a1.find(t)
    {
        placed.push((o.component, t));
    }
    for (r, top) in placed {
        if r.library.is_none() && documents.contains(&r.document) {
            continue;
        }
        let Some(after_ids) = feature_ids(after, linked, r) else {
            continue;
        };
        let before_ids = feature_ids(before, linked, r).unwrap_or_default();
        let new: Vec<String> = after_ids
            .into_iter()
            .filter(|f| !before_ids.contains(f))
            .collect();
        if new.is_empty() {
            continue;
        }
        if Some(top) != tools && Some(top) != tools_after && !used.contains(&top) {
            used.push(top);
        }
        cuts.push(GeneratedCut {
            component: r,
            features: new,
        });
    }
    used.retain(|o| a1.find(*o).is_some() && !occurrences.contains(o));
    GeneratedSet {
        id: 0,
        name: String::new(),
        command: command.to_owned(),
        occurrences,
        existing: used,
        constraints,
        links,
        cuts,
        documents,
        element: None,
        picks: Vec::new(),
    }
}

/// Adds `set` to assembly `asm_id` as a new node named `<title>:<n>`; its id.
pub fn add(
    project: &mut Project,
    asm_id: DocumentId,
    mut set: GeneratedSet,
    title: &str,
) -> Option<u32> {
    let a = asm_in_mut(project, asm_id).ok()?;
    let id = a.generated.iter().map(|s| s.id).max().unwrap_or(0) + 1;
    let n = (1..)
        .find(|n| !a.generated.iter().any(|s| s.name == format!("{title}:{n}")))
        .unwrap_or(1);
    set.id = id;
    set.name = format!("{title}:{n}");
    a.generated.push(set);
    Some(id)
}

/// Edit of run `id`: what the edit's OK changed (`before` → `project`) joins
/// the run, and what is gone leaves it.
pub fn extend(
    project: &mut Project,
    before: &Project,
    linked: &Linked,
    asm_id: DocumentId,
    id: u32,
) {
    let more = record(before, project, linked, asm_id, "", &[]);
    let Ok(a) = asm_in_mut(project, asm_id) else {
        return;
    };
    let Some(k) = a.generated.iter().position(|s| s.id == id) else {
        return;
    };
    let mut s = a.generated[k].clone();
    fn join<T: PartialEq + Copy>(v: &mut Vec<T>, more: &[T]) {
        for x in more {
            if !v.contains(x) {
                v.push(*x);
            }
        }
    }
    join(&mut s.occurrences, &more.occurrences);
    join(&mut s.existing, &more.existing);
    join(&mut s.constraints, &more.constraints);
    join(&mut s.links, &more.links);
    join(&mut s.documents, &more.documents);
    for c in more.cuts {
        match s.cuts.iter_mut().find(|x| x.component == c.component) {
            Some(x) => x.features.extend(c.features),
            None => s.cuts.push(c),
        }
    }
    prune_set(&mut s, a);
    a.generated[k] = s;
}

/// Drops from `s` what assembly `a` no longer has.
fn prune_set(s: &mut GeneratedSet, a: &AssemblyDocument) {
    s.occurrences.retain(|o| a.find(*o).is_some());
    s.existing.retain(|o| a.find(*o).is_some());
    s.constraints.retain(|c| a.constraint(*c).is_some());
    s.links
        .retain(|l| a.motion.links.iter().any(|x| x.id == *l));
}

/// The run occurrence `occ` belongs to (made by it or standing in it).
pub fn of_occurrence(a: &AssemblyDocument, occ: u32) -> Option<&GeneratedSet> {
    a.generated
        .iter()
        .find(|s| s.occurrences.contains(&occ) || s.existing.contains(&occ))
}

/// A part of `project` (or of a linked file: its pending edit first) as it
/// stands, for a generator to cut into on a worker.
pub fn part_copy(project: &Project, linked: &Linked, r: DocRef) -> Option<PartDocument> {
    match r.library {
        None => match project.document(r.document).map(|d| &d.data) {
            Some(DocumentData::Part(p)) => Some(p.clone()),
            _ => None,
        },
        Some(lib) => {
            let file: &Project = match project.linked_edits.get(&lib) {
                Some(f) => f,
                None => linked.get(lib)?,
            };
            match file.document(r.document).map(|d| &d.data) {
                Some(DocumentData::Part(p)) => Some(p.clone()),
                _ => None,
            }
        }
    }
}

/// Writes `part` back as part `r`: a document of `project`, or of a linked
/// file (into `project.linked_edits`, saved with the assembly, and into
/// `linked`, so later reads see it).
pub fn put_part(
    project: &mut Project,
    linked: &mut Linked,
    r: DocRef,
    part: PartDocument,
) -> Result<(), String> {
    with_part_mut(project, linked, r, move |p| {
        *p = part;
        Ok(())
    })
}

fn with_part_mut<R>(
    project: &mut Project,
    linked: &mut Linked,
    r: DocRef,
    f: impl FnOnce(&mut PartDocument) -> Result<R, String>,
) -> Result<R, String> {
    let Some(lib) = r.library else {
        return match project.document_mut(r.document).map(|d| &mut d.data) {
            Some(DocumentData::Part(p)) => f(p),
            _ => Err("the part is missing".into()),
        };
    };
    let mut file = match project.linked_edits.get(&lib) {
        Some(p) => (**p).clone(),
        None => linked
            .get(lib)
            .cloned()
            .ok_or("a linked part file is not loaded")?,
    };
    let out = match file.document_mut(r.document).map(|d| &mut d.data) {
        Some(DocumentData::Part(p)) => f(p)?,
        _ => return Err("the part is missing from its linked file".into()),
    };
    linked.insert(lib, Rc::new(file.clone()));
    project.linked_edits.insert(lib, Arc::new(file));
    Ok(out)
}

/// The part a pick lies on (at any depth; a linked file's part too), its
/// placement in the assembly and a copy of it: where a generator cuts a
/// Feature (teeth, a keyway, a hub groove).
#[derive(Clone, Debug)]
pub struct CutTarget {
    /// The part, in the top file's terms.
    pub component: DocRef,
    /// The first-level occurrence holding it.
    pub top: u32,
    /// Part coordinates → assembly coordinates.
    pub world: Transform3,
    /// The part as it stands.
    pub part: PartDocument,
}

/// The [`CutTarget`] of `pick` in assembly `asm`.
pub fn cut_target(
    project: &Project,
    linked: &Linked,
    asm: &AssemblyDocument,
    pick: &GeomRef,
) -> Result<CutTarget, String> {
    let top = pick.occurrence();
    let o = asm
        .find(top)
        .ok_or("the picked component no longer exists")?;
    let n = tree::nested(project, linked, asm, top, pick.sub())?;
    if n.component.variant.is_some() {
        return Err("the part stands in a variant: cut it in its own file".into());
    }
    let part = part_copy(project, linked, n.component.base())
        .ok_or("the pick is not on a part of this file or of a linked file")?;
    Ok(CutTarget {
        component: n.component.base(),
        top,
        world: o.transform * n.at,
        part,
    })
}

/// Deletes run `id` of assembly `asm_id` with everything it made: its
/// occurrences (their relationships go with them), its relationships and
/// motion links, the features it cut (latest first), its coordinate-system
/// seats, the documents no occurrence places any more, a pin's hole record.
/// Existing parts it used stay. Returns the `linked` the change leaves (cuts
/// in linked files go into `project.linked_edits`). All or nothing.
pub fn delete(
    project: &mut Project,
    linked: &Linked,
    asm_id: DocumentId,
    id: u32,
) -> Result<Linked, String> {
    let mut trial = project.clone();
    let mut lk = linked.clone();
    let a = asm_in_mut(&mut trial, asm_id)?;
    let k = a
        .generated
        .iter()
        .position(|s| s.id == id)
        .ok_or("the generated set no longer exists")?;
    let s = a.generated.remove(k);
    for &o in &s.occurrences {
        a.remove(o);
    }
    a.constraints.retain(|c| !s.constraints.contains(&c.id));
    let gone = |a: &AssemblyDocument, c: u32| a.constraint(c).is_none();
    let keep: Vec<bool> = a
        .motion
        .links
        .iter()
        .map(|l| !s.links.contains(&l.id) && !gone(a, l.driver) && !gone(a, l.driven))
        .collect();
    let mut it = keep.iter();
    a.motion.links.retain(|_| *it.next().unwrap_or(&true));
    a.pin_holes.retain(|p| !s.occurrences.contains(&p.pin));
    for f in a.folders.iter_mut() {
        f.items.retain(|o| !s.occurrences.contains(o));
    }
    a.folders.retain(|f| !f.items.is_empty());
    for g in a.generated.iter_mut() {
        g.occurrences.retain(|o| !s.occurrences.contains(o));
        g.existing.retain(|o| !s.occurrences.contains(o));
    }
    for c in s.cuts.iter().rev() {
        // A part since deleted from the file has nothing to undo.
        if part_copy(&trial, &lk, c.component).is_none() {
            continue;
        }
        with_part_mut(&mut trial, &mut lk, c.component, |p| {
            for f in c.features.iter().rev() {
                let Some(k) = p.features.iter().position(|x| x.id() == f) else {
                    continue;
                };
                p.delete_features(
                    k,
                    crate::part::history::DeleteOptions {
                        consumed_sketches: true,
                        dependents: false,
                    },
                )
                .map_err(|e| format!("{f}: {e}"))?;
            }
            Ok(())
        })?;
    }
    // Documents of the run that nothing places any more.
    for d in &s.documents {
        let placed = trial.documents().iter().any(|x| match &x.data {
            DocumentData::Assembly(a) => a
                .occurrences
                .iter()
                .any(|o| o.component.library.is_none() && o.component.document == *d),
            _ => false,
        });
        if !placed && trial.document(*d).is_some() {
            trial.remove_document(*d).map_err(|e| e.to_string())?;
        }
    }
    *project = trial;
    Ok(lk)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::elements;

    fn asm(p: &Project, id: DocumentId) -> &AssemblyDocument {
        asm_in(p, id).expect("assembly")
    }

    fn box_part() -> PartDocument {
        let mut p = PartDocument::with_box("Box1", [20.0, 20.0, 20.0]).expect("box");
        p.regenerate().expect("regenerate");
        p
    }

    /// A run that placed a part on a coordinate system and cut a feature
    /// into a part that was there: recorded, then deleted with all of it,
    /// the existing part kept.
    #[test]
    fn a_run_is_recorded_and_deleted_whole() {
        let mut p = Project::new("Gen");
        let asm_id = p.add_document("Asm", DocumentData::Assembly(AssemblyDocument::default()));
        let base = p.add_document("Base", DocumentData::Part(box_part()));
        let base_occ = asm_in_mut(&mut p, asm_id).expect("asm").place(
            DocRef::local(base),
            "Base",
            Transform3::identity(),
            true,
        );
        let before = p.clone();
        // The run: a new part seated on a UCS, a cut in the base part.
        let at = Transform3::new(
            crate::kernel::Vector3::new(40.0, 0.0, 0.0),
            crate::kernel::Vector3::zeros(),
        );
        let made = p.add_document("Gear", DocumentData::Part(box_part()));
        let occ =
            asm_in_mut(&mut p, asm_id)
                .expect("asm")
                .place(DocRef::local(made), "Gear", at, false);
        let (ax, st) = elements::ucs_seat(&mut p, asm_id, &at).expect("ucs");
        let q = p.clone();
        let a = asm_in_mut(&mut p, asm_id).expect("asm");
        elements::seat(&q, a, occ, ax, st).expect("seat");
        let mut cut = box_part();
        let k = crate::design::key::size_for(20.0).expect("key");
        let frame = Transform3::new(
            crate::kernel::Vector3::new(0.0, 0.0, 10.0),
            crate::kernel::Vector3::zeros(),
        );
        crate::design::gear_model::cut_hub_groove(&mut cut, &frame, 4.0, k.b.min(6.0), 2.0)
            .expect("groove");
        let mut lk = Linked::new();
        put_part(&mut p, &mut lk, DocRef::local(base), cut).expect("put");
        let set = record(&before, &p, &Linked::new(), asm_id, "design.test", &[]);
        assert_eq!(set.occurrences, vec![occ]);
        assert_eq!(set.existing, vec![base_occ]);
        assert_eq!(set.constraints.len(), 2);
        assert_eq!(
            set.documents,
            vec![made],
            "the gear (the tools part is shared)"
        );
        // The groove (UCS + extrusion) in the base part; the seat's UCS in the
        // tools part.
        assert_eq!(set.cuts.len(), 2);
        assert_eq!(set.cuts[0].features.len(), 2);
        assert_eq!(set.cuts[1].features.len(), 1);
        let id = add(&mut p, asm_id, set, "Test").expect("added");
        assert_eq!(asm(&p, asm_id).generated[0].name, "Test:1");
        assert_eq!(
            of_occurrence(asm(&p, asm_id), base_occ).map(|s| s.id),
            Some(id)
        );
        delete(&mut p, &Linked::new(), asm_id, id).expect("delete");
        let a = asm(&p, asm_id);
        assert!(a.generated.is_empty());
        assert!(a.find(occ).is_none() && a.find(base_occ).is_some());
        assert!(a.constraints.is_empty());
        assert!(p.document(made).is_none(), "the gear's document goes");
        let Some(DocumentData::Part(b)) = p.document(base).map(|d| &d.data) else {
            panic!("base gone");
        };
        assert_eq!(b.features.len(), 1, "only the box is left");
    }

    /// A run whose cut part was deleted since: its record goes, and a second
    /// delete is refused.
    #[test]
    fn a_run_whose_part_is_gone_deletes_its_record() {
        let mut p = Project::new("Gen");
        let asm_id = p.add_document("Asm", DocumentData::Assembly(AssemblyDocument::default()));
        let mut s = GeneratedSet::default();
        s.cuts.push(GeneratedCut {
            component: DocRef::local(DocumentId::new_random()),
            features: vec!["X1".into()],
        });
        let id = add(&mut p, asm_id, s, "Test").expect("added");
        let before = asm(&p, asm_id).generated.clone();
        // The part is gone: nothing to undo there, the record goes.
        delete(&mut p, &Linked::new(), asm_id, id).expect("delete");
        assert!(asm(&p, asm_id).generated.is_empty());
        assert_eq!(before.len(), 1);
        assert!(delete(&mut p, &Linked::new(), asm_id, id).is_err());
    }
}
