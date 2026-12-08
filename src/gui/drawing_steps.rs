//! **Next** and **Back** in the drawing commands with several inputs (rule 21,
//! spec 0.21 A12): Projected View, Section / Detail / Auxiliary View, General
//! Dimension, Centerline, Hole and Thread Note, Leader Text and Balloon. The
//! inputs are clicks on the sheet in a fixed order; Back takes the picks from
//! the chosen input on away (they are clicked again), Next ends what can be
//! ended (a section line). The right click over the sheet opens this menu
//! instead of ending the command at once; the old right-click action is the
//! menu's **Done** / **Restart** entry.

use eframe::egui;

use super::CadCraftApp;
use super::drawing::DrwTool;
use super::steps::input;
use crate::command::flow::{Flow, PickKind as K, colors};

/// One input of a drawing command: key, label, how many picks it holds.
type Step = (&'static str, &'static str, usize);

/// The inputs of drawing tool `t` and the index of the one it waits for
/// (`None`: the tool has no steps to go through).
pub(super) fn tool_steps(t: &DrwTool) -> Option<(Vec<Step>, usize)> {
    let one = |b: bool| usize::from(b);
    Some(match t {
        DrwTool::Projected(p) => (
            vec![
                ("parent", "Parent View", one(p.is_some())),
                ("place", "Location", 0),
            ],
            one(p.is_some()),
        ),
        DrwTool::Section(d) => {
            let (parent, pts, done) = d.step_state();
            let at = if !parent {
                0
            } else if !done {
                1
            } else {
                2
            };
            (
                vec![
                    ("parent", "Parent View", one(parent)),
                    ("line", "Section Line", pts),
                    ("place", "Location", 0),
                ],
                at,
            )
        }
        DrwTool::Detail(d) => {
            let s = d.step_state();
            let at = s.iter().position(|b| !b).unwrap_or(3);
            (
                vec![
                    ("parent", "Parent View", one(s[0])),
                    ("center", "Center", one(s[1])),
                    ("size", "Fence Size", one(s[2])),
                    ("place", "Location", 0),
                ],
                at,
            )
        }
        DrwTool::Auxiliary(d) => (
            vec![
                ("edge", "Edge", one(d.has_edge())),
                ("place", "Location", 0),
            ],
            one(d.has_edge()),
        ),
        DrwTool::Dimension(d) => {
            let n = d.picked();
            (
                vec![("geometry", "Geometry", n), ("place", "Location", 0)],
                one(n > 0),
            )
        }
        DrwTool::Centerline(p) => (
            vec![
                ("first", "First Circle", one(p.is_some())),
                ("second", "Second Circle", 0),
            ],
            one(p.is_some()),
        ),
        DrwTool::HoleNote(p) => (
            vec![("hole", "Hole", one(p.is_some())), ("place", "Location", 0)],
            one(p.is_some()),
        ),
        DrwTool::LeaderText(p) => (
            vec![
                ("arrow", "Leader Start", one(p.is_some())),
                ("place", "Text Location", 0),
            ],
            one(p.is_some()),
        ),
        DrwTool::Balloon(p) => (
            vec![
                ("component", "Component", one(p.is_some())),
                ("place", "Location", 0),
            ],
            one(p.is_some()),
        ),
        _ => return None,
    })
}

impl CadCraftApp {
    /// The open drawing command's inputs as a [`Flow`] (rule 21).
    pub(super) fn drw_flow(&self) -> Option<Flow> {
        let (steps, at) = tool_steps(self.drw.tool.as_ref()?)?;
        let active = steps.get(at).map(|s| s.0);
        let v = steps
            .iter()
            .enumerate()
            .map(|(k, (key, label, n))| {
                input(
                    key,
                    label,
                    &[K::Edge, K::Point],
                    *key != "line",
                    // The input waited for is required; the place is a click
                    // that ends the command, never "missing".
                    k < at,
                    *n,
                    colors::DIRECTION,
                )
            })
            .collect();
        Some(Flow::new(v, active))
    }

    /// Input `key` of the open drawing command becomes the one waited for:
    /// an earlier one drops the picks from it on; a later one ends the
    /// current input where it can (the section line).
    pub(super) fn drw_step_activate(&mut self, key: &str) -> bool {
        let Some(tool) = self.drw.tool.clone() else {
            return false;
        };
        let Some((steps, at)) = tool_steps(&tool) else {
            return false;
        };
        let Some(k) = steps.iter().position(|s| s.0 == key) else {
            return true;
        };
        let next = if k > at {
            match tool {
                DrwTool::Section(mut d) => {
                    d.finish();
                    Some(DrwTool::Section(d))
                }
                _ => None,
            }
        } else if k < at {
            Some(match tool {
                DrwTool::Projected(_) => DrwTool::Projected(None),
                DrwTool::Section(mut d) => {
                    d.back_to(k);
                    DrwTool::Section(d)
                }
                DrwTool::Detail(mut d) => {
                    d.back_to(k);
                    DrwTool::Detail(d)
                }
                DrwTool::Auxiliary(mut d) => {
                    d.back_to_edge();
                    DrwTool::Auxiliary(d)
                }
                DrwTool::Dimension(_) => DrwTool::Dimension(Box::default()),
                DrwTool::Centerline(_) => DrwTool::Centerline(None),
                DrwTool::HoleNote(_) => DrwTool::HoleNote(None),
                DrwTool::LeaderText(_) => DrwTool::LeaderText(None),
                DrwTool::Balloon(_) => DrwTool::Balloon(None),
                other => other,
            })
        } else {
            None
        };
        if let Some(t) = next {
            self.drw.tool = Some(t);
        }
        true
    }

    /// The right-click menu of a drawing command with inputs: Next, Back,
    /// then Done (what the right click did before) and Cancel. Returns
    /// whether Done was chosen.
    pub(super) fn drw_step_menu(&mut self, ui: &mut egui::Ui, done: &str) -> bool {
        self.step_menu(ui);
        ui.separator();
        let mut chosen = false;
        if ui.button(done).clicked() {
            chosen = true;
            ui.close();
        }
        if ui.button("Cancel (Esc)").clicked() {
            self.drw.tool = None;
            ui.close();
        }
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_projected_view_goes_from_its_parent_to_its_place() {
        let (s, at) = tool_steps(&DrwTool::Projected(None)).unwrap_or_default();
        assert_eq!((s.len(), at), (2, 0));
        let (s, at) = tool_steps(&DrwTool::Projected(Some(3))).unwrap_or_default();
        assert_eq!((s[0].2, at), (1, 1));
    }

    #[test]
    fn a_section_view_waits_for_its_parent_line_and_place() {
        let (s, at) = tool_steps(&DrwTool::Section(Default::default())).unwrap_or_default();
        assert_eq!(
            s.iter().map(|s| s.0).collect::<Vec<_>>(),
            ["parent", "line", "place"]
        );
        assert_eq!(at, 0);
    }

    #[test]
    fn tools_of_one_click_have_no_steps() {
        assert!(tool_steps(&DrwTool::Text).is_none());
        assert!(tool_steps(&DrwTool::CenterMark).is_none());
    }
}
