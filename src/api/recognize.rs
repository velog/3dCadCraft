//! `recognize_features` (spec 7.7b, spec 0.7 §3.3): the Recognize Features command of an imported
//! part. Lists what was found — hole groups, rounds and chamfers, pockets / slots / steps /
//! bosses, the base — or applies the chosen items as features, as one Undo step.

use serde_json::{Value, json};

use super::args::{Args, p3};
use super::part::{feature_answer, part_mut, perr};
use super::session::{ApiError, Session};
use super::tools::{obj, part_prop};
use crate::part::recognize::{self, Found, Item};
use crate::part::standards::Standards;

/// The schema.
pub fn schema() -> Value {
    obj(
        json!({
            "part": part_prop(),
            "blends": {"type": "boolean", "description": "Search rounds and chamfers (default true)"},
            "shapes": {"type": "boolean", "description": "Search pockets, slots, steps and bosses (default true)"},
            "base": {"type": "boolean", "description": "Make the base again as an Extrude or Revolve instead of the import (default true)"},
            "patterns": {"type": "boolean", "description": "One hole + a pattern where the centres make one, else one Hole with several centres (default true)"},
            "apply": {"type": "boolean", "description": "Add the features (one Undo step); without it the items are only listed"},
            "items": {"type": "array", "items": {"type": "integer", "minimum": 0}, "description": "With apply: the item indices to add, as listed (default: every listed item)"}
        }),
        &[],
    )
}

/// A flag whose default is true.
fn on(a: &Args, key: &str) -> Result<bool, ApiError> {
    match a.get(key) {
        None => Ok(true),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(a.err(format!("'{key}' must be true or false"))),
    }
}

/// Item `i`'s kind as the answer names it.
fn kind(found: &Found, i: usize) -> &'static str {
    match found.item(i) {
        Some(Item::Group(_)) => "holes",
        Some(Item::Blend(_)) => "blend",
        Some(Item::Shape(_)) => "shape",
        Some(Item::Base) => "base",
        None => "",
    }
}

/// `recognize_features`.
pub fn run(s: &mut Session, a: &Args) -> Result<Value, ApiError> {
    let (blends, shapes, base, patterns) = (
        on(a, "blends")?,
        on(a, "shapes")?,
        on(a, "base")?,
        on(a, "patterns")?,
    );
    let apply = a.flag("apply")?;
    let part = part_mut(s, a)?;
    if recognize::import_ids(part).is_empty() {
        return Err(a.err("the part has no imported body (import a STEP file first)"));
    }
    let found = recognize::find(part, Standards::global());
    let shown: Vec<usize> = (0..found.items())
        .filter(|&i| match found.item(i) {
            Some(Item::Group(_)) => true,
            Some(Item::Blend(_)) => blends,
            Some(Item::Shape(_)) => shapes,
            Some(Item::Base) => base,
            None => false,
        })
        .collect();
    let items: Vec<Value> = shown
        .iter()
        .map(|&i| {
            json!({
                "index": i,
                "kind": kind(&found, i),
                "label": found.item_label(i),
                "faces": found.item_faces(i).len(),
            })
        })
        .collect();
    let left: Vec<Value> = found
        .left
        .iter()
        .map(|l| json!({"reason": l.reason, "at": p3(&l.at), "faces": l.faces.len()}))
        .collect();
    let mut v = json!({"items": items, "left": left});
    if !apply {
        s.unchanged = true;
        return Ok(v);
    }
    let accepted: Vec<usize> = match a.get("items") {
        None => shown.clone(),
        Some(x) => {
            let list = x
                .as_array()
                .ok_or_else(|| a.err("'items' must be a list of item indices"))?;
            let mut out = Vec::new();
            for n in list {
                let i = n
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|i| shown.contains(i))
                    .ok_or_else(|| a.err(format!("no item {n} (see the listed indices)")))?;
                if !out.contains(&i) {
                    out.push(i);
                }
            }
            out
        }
    };
    if accepted.is_empty() {
        return Err(a.err("nothing to add: no item was found or chosen"));
    }
    let prop = recognize::propose(part, &found, &accepted, patterns).map_err(|e| perr(a, e))?;
    if prop.added.is_empty() {
        let why = prop
            .dropped
            .first()
            .map(|d| d.1.clone())
            .unwrap_or_default();
        return Err(a.err(format!("no item could be added: {why}")));
    }
    *part = prop.part;
    part.sync_parameters();
    let last = prop.added.last().cloned().unwrap_or_default();
    let mut answer = feature_answer(part, &last);
    answer["added"] = json!(prop.added);
    answer["dropped"] = json!(
        prop.dropped
            .iter()
            .map(|(i, e)| json!({"index": i, "label": found.item_label(*i), "reason": e}))
            .collect::<Vec<_>>()
    );
    v["applied"] = answer;
    Ok(v)
}
