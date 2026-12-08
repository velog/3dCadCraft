//! In-panel warnings (spec 0.21 P9, audit A11): a command panel's warning —
//! the failing preview's or feature's reason, shown as the yellow box at the
//! panel's bottom — also puts a red marker on the row it concerns, or on the
//! header of the collapsed section that holds that row (Inventor 2022–2024).
//!
//! The rows are the panel's label cells (`panels::plabel`): every one drawn
//! registers its text with the section around it (`panels::psection`). The
//! warning box, drawn last, picks the row whose name the warning mentions
//! first ([`pick_row`]), else the row whose value was changed last
//! ([`edited`]); the marker shows from the next frame on, as long as
//! the warning is drawn.

use eframe::egui::{self, Context, Id};

/// A row a panel drew this frame: its section (empty outside one) and label.
#[derive(Clone, Debug, Default, PartialEq)]
struct Row {
    section: String,
    label: String,
}

/// The row a warning concerns.
#[derive(Clone, Debug, Default, PartialEq)]
struct Target {
    /// The frame the warning was drawn in.
    frame: u64,
    section: String,
    label: String,
    /// The row's section was collapsed: the marker goes on its header.
    collapsed: bool,
    text: String,
}

/// This frame's state: rows drawn, collapsed sections, the open section.
#[derive(Clone, Debug, Default)]
struct Frame {
    frame: u64,
    rows: Vec<Row>,
    collapsed: Vec<String>,
    section: String,
}

fn frame_id() -> Id {
    Id::new("panel_warning_frame")
}

fn target_id() -> Id {
    Id::new("panel_warning_target")
}

/// The rows each section showed the last time it was open (a collapsed
/// section's rows are not drawn).
fn known_id() -> Id {
    Id::new("panel_warning_known")
}

fn with_frame<R>(ctx: &Context, f: impl FnOnce(&mut Frame) -> R) -> R {
    let now = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| {
        let fr = d.get_temp_mut_or_default::<Frame>(frame_id());
        if fr.frame != now {
            *fr = Frame {
                frame: now,
                ..Default::default()
            };
        }
        f(fr)
    })
}

/// A section starts (`open`: its rows are drawn this frame).
pub(super) fn begin_section(ctx: &Context, id: &str, open: bool) {
    with_frame(ctx, |f| {
        f.section = id.to_owned();
        if !open {
            f.collapsed.push(id.to_owned());
        }
    });
}

/// The section ends.
pub(super) fn end_section(ctx: &Context) {
    with_frame(ctx, |f| f.section.clear());
}

/// A row's label cell was drawn; the marker to draw beside it, if the
/// current warning concerns it.
pub(super) fn row(ctx: &Context, label: &str) -> Option<String> {
    let label = label.trim();
    if label.is_empty() {
        return None;
    }
    let section = with_frame(ctx, |f| {
        f.rows.push(Row {
            section: f.section.clone(),
            label: label.to_owned(),
        });
        f.section.clone()
    });
    if !section.is_empty() {
        ctx.data_mut(|d| {
            let known = d.get_temp_mut_or_default::<Vec<Row>>(known_id());
            if !known
                .iter()
                .any(|r| r.section == section && r.label == label)
            {
                known.push(Row {
                    section: section.clone(),
                    label: label.to_owned(),
                });
            }
        });
    }
    let t = current(ctx)?;
    (!t.collapsed && t.section == section && t.label == label).then_some(t.text)
}

/// The marker a collapsed section's header carries, if the warning concerns
/// one of its rows.
pub(super) fn header(ctx: &Context, id: &str) -> Option<String> {
    let t = current(ctx)?;
    (t.collapsed && t.section == id).then_some(t.text)
}

/// The warning of the last frame (or this one).
fn current(ctx: &Context) -> Option<Target> {
    let now = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<Target>(target_id()))
        .filter(|t| t.frame + 1 >= now)
}

/// The panel drew warning `text` (after its rows): find the row it concerns.
pub(super) fn warn(ctx: &Context, text: &str) {
    let now = ctx.cumulative_frame_nr();
    let (rows, collapsed) = with_frame(ctx, |f| (f.rows.clone(), f.collapsed.clone()));
    let known: Vec<Row> = ctx
        .data(|d| d.get_temp::<Vec<Row>>(known_id()))
        .unwrap_or_default();
    // Rows drawn now, then the rows of the sections drawn collapsed.
    let mut cands: Vec<(Row, bool)> = rows.into_iter().map(|r| (r, false)).collect();
    for s in &collapsed {
        for r in known.iter().filter(|r| &r.section == s) {
            cands.push((r.clone(), true));
        }
    }
    let labels: Vec<&str> = cands.iter().map(|(r, _)| r.label.as_str()).collect();
    // A warning naming no row concerns the value changed last (a radius too
    // large: "a round of 40 mm reaches ...").
    let last: Option<String> = ctx.data(|d| d.get_temp(edited_id()));
    let pick = pick_row(text, &labels)
        .or_else(|| last.and_then(|l| labels.iter().position(|x| x.trim() == l.trim())));
    let target = pick.map(|k| {
        let (r, collapsed) = &cands[k];
        Target {
            frame: now,
            section: r.section.clone(),
            label: r.label.clone(),
            collapsed: *collapsed,
            text: text.to_owned(),
        }
    });
    ctx.data_mut(|d| match target {
        Some(t) => {
            d.insert_temp(target_id(), t);
        }
        None => d.remove::<Target>(target_id()),
    });
}

fn edited_id() -> Id {
    Id::new("panel_warning_edited")
}

/// A panel's value row `label` was just changed by the user.
pub(super) fn edited(ctx: &Context, label: &str) {
    ctx.data_mut(|d| d.insert_temp(edited_id(), label.to_owned()));
}

/// Draws the red marker of a row (or a header) with the warning as its hover text.
pub(super) fn marker(ui: &mut egui::Ui, text: &str) {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    let k = super::theme::tokens();
    let p = ui.painter();
    p.circle_filled(r.center(), 5.5, k.error);
    p.text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        "!",
        egui::FontId::proportional(10.0),
        k.on_accent,
    );
    resp.on_hover_text(format!("Warning: {text}"));
}

/// The row a warning concerns: of `labels`, the one whose name comes first in
/// `text` (case and a plural `s` aside; ties: the longer name). Labels shorter
/// than three letters are never matched.
pub(super) fn pick_row(text: &str, labels: &[&str]) -> Option<usize> {
    let text = text.to_lowercase();
    let mut best: Option<(usize, usize, usize)> = None; // (position, -len, index)
    for (k, l) in labels.iter().enumerate() {
        let l = l.trim().trim_end_matches(':').trim().to_lowercase();
        let singular = l.strip_suffix('s').unwrap_or(&l).to_owned();
        for word in [l.as_str(), singular.as_str()] {
            if word.chars().count() < 3 {
                continue;
            }
            let Some(at) = find_word(&text, word) else {
                continue;
            };
            let better = match best {
                None => true,
                Some((p, len, _)) => at < p || (at == p && word.len() > len),
            };
            if better {
                best = Some((at, word.len(), k));
            }
        }
    }
    best.map(|(_, _, k)| k)
}

/// Where `word` starts in `text` as a word (no letter right before it).
fn find_word(text: &str, word: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = text[from..].find(word) {
        let at = from + i;
        let before = text[..at].chars().next_back();
        if before.is_none_or(|c| !c.is_alphanumeric()) {
            return Some(at);
        }
        from = at + word.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::pick_row;

    #[test]
    fn the_row_named_first_in_the_warning_is_marked() {
        let rows = ["Profile", "Axis", "Angle", "Faces"];
        assert_eq!(
            pick_row("Revolve: the profile crosses the axis", &rows),
            Some(0)
        );
        assert_eq!(pick_row("The axis lies in the profile", &rows), Some(1));
        assert_eq!(
            pick_row("Shell: a face cannot be removed", &rows),
            Some(3),
            "plural"
        );
        assert_eq!(pick_row("Kernel error 1001", &rows), None);
    }

    #[test]
    fn short_labels_and_parts_of_words_do_not_match() {
        assert_eq!(
            pick_row("Extrusion: distance too small", &["To", "Distance"]),
            Some(1)
        );
        // "angle" inside "rectangle" is not the Angle row.
        assert_eq!(pick_row("the rectangle is open", &["Angle"]), None);
    }

    #[test]
    fn a_longer_name_wins_at_the_same_place() {
        assert_eq!(
            pick_row("Distance B is zero", &["Distance", "Distance B"]),
            Some(1)
        );
    }
}
