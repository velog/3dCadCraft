//! A command's tool palette (spec 0.21 P10, Inventor 2022's selection palette): a small
//! column of icon buttons for the selection helpers of the open command (Fillet's Edge /
//! Loop / Feature / Solid), docked to the outer edge of the command's panel. Dragging it
//! takes it into the view, where it stays where it was put; a double click on its grip
//! docks it again. The choice itself stays the panel's (the palette only sets it).

use eframe::egui;

use super::icons::Icon;
use super::ribbon;

/// One button of a palette.
pub(super) struct Item {
    pub icon: Icon,
    pub tip: &'static str,
    pub on: bool,
}

/// Where a palette stands: docked beside the panel, or at a place in the view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Place {
    #[default]
    Docked,
    Free(egui::Pos2),
}

/// The docked place of a palette `size` wide for a panel whose rectangle is `panel`:
/// outside the panel's edge that faces the view (its left edge for a panel on the right of
/// the window), level with `top`.
pub(super) fn docked_at(panel: egui::Rect, screen: egui::Rect, top: f32, width: f32) -> egui::Pos2 {
    let x = if panel.center().x > screen.center().x {
        panel.left() - width - 6.0
    } else {
        panel.right() + 6.0
    };
    egui::pos2(x, top)
}

/// Draws palette `id` for the panel being drawn in `ui` (level with the next row) and
/// returns the index of the button clicked this frame.
pub(super) fn show(ui: &egui::Ui, id: &str, title: &str, items: &[Item]) -> Option<usize> {
    let ctx = ui.ctx().clone();
    let key = egui::Id::new(("tool_palette", id));
    let mut place: Place = ctx.data(|d| d.get_temp(key)).unwrap_or_default();
    // A column of mini buttons with a grip on top.
    const WIDTH: f32 = 30.0;
    let docked = docked_at(ui.clip_rect(), ctx.content_rect(), ui.cursor().top(), WIDTH);
    let pos = match place {
        Place::Docked => docked,
        Place::Free(p) => p,
    };
    let mut clicked = None;
    let area = egui::Area::new(key)
        .order(egui::Order::Foreground)
        .current_pos(pos)
        .movable(false)
        .show(&ctx, |ui| {
            egui::Frame::popup(ui.style())
                .inner_margin(2.0)
                .show(ui, |ui| {
                    ui.set_width(WIDTH - 4.0);
                    let grip = ui
                        .add(
                            egui::Label::new(egui::RichText::new("::").small().weak())
                                .sense(egui::Sense::click_and_drag()),
                        )
                        .on_hover_cursor(egui::CursorIcon::Grab)
                        .on_hover_text(format!(
                            "{title}: drag into the view; double-click to dock it beside the panel"
                        ));
                    if grip.dragged() {
                        let at = match place {
                            Place::Docked => docked,
                            Place::Free(p) => p,
                        };
                        place = Place::Free(at + grip.drag_delta());
                    }
                    if grip.double_clicked() {
                        place = Place::Docked;
                    }
                    for (k, it) in items.iter().enumerate() {
                        if ribbon::icon_button(
                            ui,
                            it.icon,
                            "",
                            ribbon::Size::Mini,
                            true,
                            it.on,
                            false,
                        )
                        .on_hover_text(it.tip)
                        .clicked()
                        {
                            clicked = Some(k);
                        }
                    }
                });
        });
    // A free palette stays on the screen.
    if let Place::Free(p) = place {
        let screen = ctx.content_rect();
        let size = area.response.rect.size();
        let x =
            p.x.clamp(screen.left(), (screen.right() - size.x).max(screen.left()));
        let y =
            p.y.clamp(screen.top(), (screen.bottom() - size.y).max(screen.top()));
        place = Place::Free(egui::pos2(x, y));
    }
    ctx.data_mut(|d| d.insert_temp(key, place));
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The palette docks on the side of the panel that faces the view.
    #[test]
    fn the_palette_docks_towards_the_view() {
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1400.0, 900.0));
        let right = egui::Rect::from_min_max(egui::pos2(1100.0, 100.0), egui::pos2(1400.0, 900.0));
        let left = egui::Rect::from_min_max(egui::pos2(0.0, 100.0), egui::pos2(250.0, 900.0));
        assert_eq!(
            docked_at(right, screen, 200.0, 30.0),
            egui::pos2(1064.0, 200.0)
        );
        assert_eq!(
            docked_at(left, screen, 200.0, 30.0),
            egui::pos2(256.0, 200.0)
        );
    }
}
