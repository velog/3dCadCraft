//! The mini-toolbar of an open command (spec 0.21 V7, Inventor's mini-toolbar): the command's
//! main value, OK, Apply, Next and Cancel in a small bar in the view beside the command's last
//! click, so a command can be finished without going to its panel. Its buttons are the panel's
//! keys (Ctrl+Enter, Esc, `steps::step_next`), so every panel answers them as it answers the
//! keyboard and the right-click menu (rule 21); Apply is shown when the panel draws one
//! (`keys::panel_apply`). The value is the panel's first number (`cursor_value::fields`): its
//! box is a `value_field` whose commit goes to the panel's own field, like the value next to
//! the cursor (rule 13). Application Options › Display › Mini-toolbar turns it off;
//! a drag on its grip moves it, a double click puts it back beside the last click.

use eframe::egui;

use super::CadCraftApp;
use super::icons::Icon;
use super::ribbon;

/// Where the bar stands for the open command.
#[derive(Clone, Debug, Default)]
pub(super) struct MiniBarState {
    /// The command it was placed for (a new command starts beside its own clicks).
    command: Option<&'static str>,
    /// The command's last click in the view.
    click: Option<egui::Pos2>,
    /// Where the user dragged it to (`None`: beside the last click).
    dragged: Option<egui::Pos2>,
}

/// The bar's top left corner for a bar of `size` in `view`: beside the last click
/// (`click`, below and to the right of it, clear of the value next to the cursor), else at the bottom middle of the view; always
/// inside the view.
pub(super) fn place(view: egui::Rect, click: Option<egui::Pos2>, size: egui::Vec2) -> egui::Pos2 {
    let want = match click {
        // Below the value next to the cursor, which stands just right of the click.
        Some(c) => c + egui::vec2(24.0, 56.0),
        None => egui::pos2(
            view.center().x - size.x / 2.0,
            view.bottom() - size.y - 48.0,
        ),
    };
    clamp_in(view, want, size)
}

fn clamp_in(view: egui::Rect, p: egui::Pos2, size: egui::Vec2) -> egui::Pos2 {
    egui::pos2(
        p.x.clamp(view.left(), (view.right() - size.x).max(view.left())),
        p.y.clamp(view.top(), (view.bottom() - size.y).max(view.top())),
    )
}

impl CadCraftApp {
    /// Once a frame after the view: the bar of the open command, if any.
    pub(super) fn mini_bar_ui(&mut self, ctx: &egui::Context) {
        let s = self.open_state();
        let command = s.command.filter(|_| {
            self.mini_toolbar && !s.sketch_tool && !self.is_drawing() && !self.home.shown
                // A generator's window has its own OK row and values: the
                // bar beside the click covered the window's rows.
                && !self
                    .part_planned
                    .as_ref()
                    .is_some_and(|d| super::gear_key::in_window(d) || super::shaft::is_shaft(d))
        });
        if command != self.mini_bar.command {
            self.mini_bar = MiniBarState {
                command,
                ..Default::default()
            };
            // An Apply asked of the command before must not reach the next one.
            super::keys::forget_apply(ctx);
        }
        let Some(command) = command else {
            return;
        };
        let view = self.viewport_rect;
        // The command's clicks on the view itself (not on a window, a menu or this bar).
        if let Some(p) = ctx.input(|i| {
            i.pointer
                .primary_released()
                .then(|| i.pointer.interact_pos())
                .flatten()
        }) && view.contains(p)
            && ctx
                .layer_id_at(p)
                .is_some_and(|l| l.order == egui::Order::Background)
        {
            self.mini_bar.click = Some(p);
        }
        let id = egui::Id::new("mini_toolbar");
        let size = ctx
            .memory(|m| m.area_rect(id))
            .map_or(egui::vec2(120.0, 30.0), |r| r.size());
        let pos = match self.mini_bar.dragged {
            Some(p) => clamp_in(view, p, size),
            None => place(view, self.mini_bar.click, size),
        };
        let ready = self.step_flow().is_none_or(|f| f.ready());
        let steps = self.step_flow().is_some();
        let self_next = self.step_can_next(ctx);
        let apply_offer = super::keys::apply_offered(ctx);
        // The command's main value: the panel's first number.
        let value = super::cursor_value::fields(ctx).into_iter().next();
        let table = super::valuefield::frame_table(ctx);
        let mut commit = None;
        let (mut ok, mut apply, mut next, mut cancel) = (false, false, false, false);
        let mut drag = egui::Vec2::ZERO;
        let mut dock = false;
        egui::Area::new(id)
            .order(egui::Order::Foreground)
            .current_pos(pos)
            .movable(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(2.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let grip = ui
                            .add(
                                egui::Label::new(egui::RichText::new("::").small().weak())
                                    .sense(egui::Sense::click_and_drag()),
                            )
                            .on_hover_cursor(egui::CursorIcon::Grab)
                            .on_hover_text(format!(
                                "{command}: drag the bar; double-click to put it back beside the last click"
                            ));
                        if grip.dragged() {
                            drag = grip.drag_delta();
                        }
                        dock = grip.double_clicked();
                        if let Some(f) = &value {
                            ui.label(egui::RichText::new(&f.label).small())
                                .on_hover_text(format!(
                                    "{}: the command's value (the panel's field)",
                                    f.label
                                ));
                            let spec = super::valuefield::FieldSpec {
                                id: f.id.with("mini_bar"),
                                value: f.value,
                                unit: f.unit,
                                name: f.name.as_deref(),
                                expr: f.expr.as_deref(),
                                table: &table,
                                quantity: f.quantity,
                            };
                            commit = super::valuefield::value_field(ui, &spec);
                        }
                        let b = |ui: &mut egui::Ui, icon, tip: &str, on: bool| {
                            ribbon::icon_button(ui, icon, "", ribbon::Size::Mini, on, false, false)
                                .on_hover_text(tip)
                                .on_disabled_hover_text(tip)
                                .clicked()
                        };
                        ok = b(ui, Icon::MenuOk, "OK (Ctrl+Enter)", ready);
                        if let Some(on) = apply_offer {
                            apply = b(
                                ui,
                                Icon::MenuApply,
                                "Apply: make it and keep the command open",
                                on,
                            );
                        }
                        if steps {
                            next = b(ui, Icon::StepNext, "Next: the next input of the command", self_next);
                        }
                        cancel = b(ui, Icon::MenuCancel, "Cancel (Esc)", true);
                    });
                });
            });
        if drag != egui::Vec2::ZERO {
            self.mini_bar.dragged = Some(pos + drag);
        }
        if dock {
            self.mini_bar.dragged = None;
        }
        if ok {
            self.inject_keys
                .push((egui::Key::Enter, egui::Modifiers::COMMAND));
        }
        if let (Some(f), Some(text)) = (&value, commit) {
            super::cursor_value::forward(ctx, f.id, text);
        }
        if apply {
            super::keys::request_apply(ctx);
        }
        if cancel {
            self.inject_keys
                .push((egui::Key::Escape, egui::Modifiers::NONE));
        }
        if next {
            self.step_next(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar sits beside the last click, inside the view, and at the bottom middle
    /// before any click.
    #[test]
    fn the_bar_stays_beside_the_click_inside_the_view() {
        let view = egui::Rect::from_min_max(egui::pos2(250.0, 110.0), egui::pos2(1100.0, 875.0));
        let size = egui::vec2(100.0, 30.0);
        assert_eq!(
            place(view, Some(egui::pos2(500.0, 400.0)), size),
            egui::pos2(524.0, 456.0)
        );
        // Near the right edge it moves in.
        let p = place(view, Some(egui::pos2(1090.0, 860.0)), size);
        assert!(p.x + size.x <= view.right() && p.y + size.y <= view.bottom());
        let p = place(view, None, size);
        assert_eq!(p.x, view.center().x - 50.0);
        assert!(p.y < view.bottom());
    }
}
