//! Command alias input next to the cursor (`docs/spec/0.15-context-menus-shortcuts.md`
//! §5.1, G6; Application Options → *Show command alias input dialog*): with
//! the option on, a letter typed over the view opens a small field 16 px
//! right of the cursor holding it; the list below it shows the matching
//! commands (`commands::search`: exact alias first, recent commands, then
//! prefixes and fuzzy), also those of other environments, greyed with the
//! reason. What the letters can only mean starts by itself: one command has
//! an alias starting with them (E, SMF, RCT); two letters or more that are a
//! whole alias with longer ones beside it (RC next to RCT) start after a short
//! wait, unless the user is choosing (arrows, or the mouse over the list). A
//! single letter with longer ones (R) only shows the list. Enter, Space or a
//! click on a row starts the highlighted command; ↑/↓/Tab move; Esc or a click
//! elsewhere closes it. With the option off the letters gather in the
//! status bar, as before.

use eframe::egui::{self, Color32, Key, RichText};

use super::CadCraftApp;
use super::commands::{self, Command};
use super::icons::{self, Palette};

/// Rows of the list at most.
const ROWS: usize = 40;

/// Height of the list before it scrolls (points).
const LIST_HEIGHT: f32 = 340.0;

/// State of the alias field.
#[derive(Default)]
pub(super) struct AliasInput {
    /// Open, at this screen point (the cursor when the first letter came).
    pub at: Option<egui::Pos2>,
    /// Text typed.
    pub text: String,
    /// Highlighted row.
    pub row: usize,
    /// The field still has to take the focus (once).
    pub focus: bool,
    /// When the text last changed (egui time, s).
    pub last: f64,
    /// The user is choosing a row with the arrows: nothing starts by itself.
    pub choosing: bool,
}

/// The typed alias without the field (spec 0.15, alias input rule 2),
/// shown in the status bar.
#[derive(Default)]
pub(super) struct AliasBuffer {
    /// Letters typed (upper case).
    pub text: String,
    /// When the last letter came (egui time, s).
    pub last: f64,
}

/// The rest of an alias whose command started before it was complete (a unique
/// prefix: `FE` of `FER`): the letters the user is still typing for it are
/// swallowed, so they do not open a new alias search (spec 0.15, alias input rule 3).
#[derive(Default)]
pub(super) struct AliasTail {
    /// Letters still expected (upper case), the next one first.
    pub rest: String,
    /// When the last letter of the alias came (egui time, s).
    pub last: f64,
    /// The command started by itself (the letters could only mean it): the
    /// Enter or Space the user types to confirm the alias is still to come
    /// and belongs to the alias, not to the panel that opened (it pressed the
    /// generator windows' OK with their default values).
    pub confirm: bool,
}

impl AliasTail {
    /// Expects `rest` after a start at time `now`.
    pub fn expect(rest: String, now: f64) -> Self {
        Self {
            rest,
            last: now,
            confirm: true,
        }
    }

    /// Whether an Enter / Space at `now` confirms the alias of a command that
    /// started by itself (then it is taken, once, within [`ALIAS_CLEAR`]).
    pub fn take_confirm(&mut self, now: f64) -> bool {
        let fits = self.confirm && now - self.last <= ALIAS_CLEAR;
        self.confirm = false;
        fits
    }

    /// Whether letter `t` typed at `now` is the alias's next letter (then it is
    /// taken). Any other letter, or a pause of [`ALIAS_CLEAR`], ends the tail.
    pub fn take(&mut self, t: &str, now: f64) -> bool {
        let next = self.rest.chars().next();
        let fits = now - self.last <= ALIAS_CLEAR
            && t.chars().count() == 1
            && next.is_some_and(|n| t.eq_ignore_ascii_case(&n.to_string()));
        if fits {
            self.rest.remove(0);
            self.last = now;
        } else {
            self.rest.clear();
        }
        fits
    }
}

/// Wait for a further letter when the buffer is an alias and longer ones
/// start with it (s).
const ALIAS_WAIT: f64 = 0.6;
/// The buffer is cleared after this long without a key (s).
const ALIAS_CLEAR: f64 = 2.0;

/// The letters a key typed for an alias this frame: the text of a letter
/// key, or — when its text is not Latin (a Bulgarian layout gives `ц` on the
/// C key) — the key's own Latin letter. Aliases are keys, as in Inventor,
/// whatever the keyboard layout: `ц` used to open the alias list on
/// "Physical Properties" (transliterated `ts`) instead of starting Circle.
/// Bulgarian names are found by the command search (Alt+S).
pub(super) fn alias_letters(events: &[egui::Event]) -> Option<String> {
    let text = events.iter().find_map(|e| match e {
        egui::Event::Text(t) if !t.is_empty() && t.chars().all(char::is_alphabetic) => {
            Some(t.clone())
        }
        _ => None,
    })?;
    if text.is_ascii() {
        return Some(text);
    }
    Some(key_letter(events).map_or(text, String::from))
}

/// The Latin letter of a letter key pressed this frame (egui names the key
/// by its place when the layout's character is no key of its own).
fn key_letter(events: &[egui::Event]) -> Option<char> {
    events.iter().find_map(|e| match e {
        egui::Event::Key {
            key, pressed: true, ..
        } => {
            let mut n = key.name().chars();
            match (n.next(), n.next()) {
                (Some(c), None) if c.is_ascii_alphabetic() => Some(c.to_ascii_lowercase()),
                _ => None,
            }
        }
        _ => None,
    })
}

/// Replaces a non-Latin letter typed by a letter key with the key's Latin
/// letter (the alias field while its text is Latin).
fn latin_text_events(events: &mut [egui::Event]) {
    let Some(k) = key_letter(events) else { return };
    for e in events.iter_mut() {
        if let egui::Event::Text(t) = e
            && !t.is_ascii()
            && t.chars().all(char::is_alphabetic)
        {
            *t = k.to_string();
        }
    }
}

impl CadCraftApp {
    /// The command environment for aliases.
    pub(super) fn alias_env(&self) -> commands::Env {
        if self.is_drawing() {
            commands::Env::Drawing
        } else if self.is_assembly() {
            commands::Env::Assembly
        } else if self.editing.is_some() {
            commands::Env::Sketch
        } else if self.sketch3d.is_some() {
            commands::Env::Sketch3d
        } else {
            commands::Env::Part
        }
    }

    /// Multi-letter aliases with the field off (rule 2): letters gather in a
    /// buffer shown in the status bar; a buffer that is an alias with no
    /// longer one starts at once, one with longer ones after a short wait
    /// (or Enter / Space). A single letter that no longer alias starts with
    /// is left to the single-letter shortcuts. Returns whether it took this
    /// frame's keys.
    pub(super) fn alias_buffer_keys(&mut self, ctx: &egui::Context) -> bool {
        if self.alias_input {
            return false;
        }
        let env = self.alias_env();
        let now = ctx.input(|i| i.time);
        if !self.alias_buf.text.is_empty() {
            let idle = now - self.alias_buf.last;
            let m = commands::alias_match_in(&self.alias_buf.text, env, &self.keymap);
            if idle > ALIAS_WAIT
                && let Some(c) = m.exact
            {
                self.alias_buf = AliasBuffer::default();
                self.alias_tail = AliasTail::expect(String::new(), now);
                self.start_command(c);
                return true;
            }
            if idle > ALIAS_CLEAR {
                self.alias_buf = AliasBuffer::default();
            }
        }
        let typed = super::keys::letter_alias(ctx.input(|i| i.modifiers))
            .then(|| ctx.input(|i| alias_letters(&i.events)))
            .flatten()
            .filter(|t| t.chars().all(|c| c.is_ascii_alphabetic()))
            .map(|t| t.to_ascii_uppercase());
        if let Some(t) = typed {
            let cand = format!("{}{t}", self.alias_buf.text);
            let m = commands::alias_match_in(&cand, env, &self.keymap);
            if self.alias_buf.text.is_empty() && m.longer == 0 {
                // A single letter the user gave a command (Customize) starts
                // it; one they took away from its default command does
                // nothing; the others are the built-in single-letter keys.
                // In a 3D sketch its own aliases are the single letters (L, B,
                // D, M…): the part's built-in letters do not apply there.
                let user = m.exact.filter(|c| {
                    self.keymap.aliases.contains_key(c.id) || env == commands::Env::Sketch3d
                });
                let removed = m.exact.is_none()
                    && commands::alias_match(&cand, env)
                        .exact
                        .is_some_and(|c| self.keymap.aliases.contains_key(c.id));
                if user.is_none() && !removed {
                    return false; // a single-letter shortcut, as before
                }
                ctx.input_mut(|i| {
                    i.events.retain(|e| {
                        !matches!(e, egui::Event::Text(_))
                            && !matches!(e, egui::Event::Key { key, pressed: true, .. }
                                if key.name().len() == 1 && key.name().chars().all(|c| c.is_ascii_alphabetic()))
                    })
                });
                if let Some(c) = user {
                    self.start_command(c);
                }
                return true;
            }
            // The letters belong to the buffer, not to the single-letter keys.
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(e, egui::Event::Text(_))
                        && !matches!(e, egui::Event::Key { key, pressed: true, .. }
                            if key.name().len() == 1 && key.name().chars().all(|c| c.is_ascii_alphabetic()))
                })
            });
            self.alias_buf.text = cand;
            self.alias_buf.last = now;
            if let Some(c) = m.exact
                && m.longer == 0
            {
                self.alias_buf = AliasBuffer::default();
                self.alias_tail = AliasTail::expect(String::new(), now);
                self.start_command(c);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(ALIAS_WAIT + 0.05));
            }
            return true;
        }
        if self.alias_buf.text.is_empty() {
            return false;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(0.2));
        let (enter, esc, back) = ctx.input_mut(|i| {
            let space = i.consume_key(egui::Modifiers::NONE, Key::Space);
            (
                i.consume_key(egui::Modifiers::NONE, Key::Enter) || space,
                i.consume_key(egui::Modifiers::NONE, Key::Escape),
                i.consume_key(egui::Modifiers::NONE, Key::Backspace),
            )
        });
        if esc {
            self.alias_buf = AliasBuffer::default();
            return true;
        }
        if back {
            self.alias_buf.text.pop();
            self.alias_buf.last = now;
            return true;
        }
        if enter {
            let m = commands::alias_match_in(&self.alias_buf.text, env, &self.keymap);
            self.alias_buf = AliasBuffer::default();
            if let Some(c) = m.exact.or(m.first_longer) {
                self.start_command(c);
            }
            return true;
        }
        false
    }

    /// The buffer in the status bar: `Command: SM_  (Flange)`.
    pub(super) fn alias_buffer_label(&self, ui: &mut egui::Ui) {
        if self.alias_buf.text.is_empty() {
            return;
        }
        let m = commands::alias_match_in(&self.alias_buf.text, self.alias_env(), &self.keymap);
        let bg = super::i18n::bulgarian();
        let name = |c: &Command| if bg { c.bg } else { c.name };
        match m.exact.or(m.first_longer) {
            Some(c) => ui.label(
                RichText::new(format!("Command: {}_  ({})", self.alias_buf.text, name(c))).strong(),
            ),
            None => ui.colored_label(
                Color32::from_rgb(220, 70, 60),
                format!("{} — no such command here", self.alias_buf.text),
            ),
        };
        ui.separator();
    }

    /// Opens the field when a letter is typed (the option on, no text field
    /// focused — `shortcuts` checks that before). Returns whether it took
    /// the key.
    pub(super) fn alias_start(&mut self, ctx: &egui::Context) -> bool {
        if !self.alias_input || self.alias.at.is_some() {
            return false;
        }
        let Some(t) = ctx.input(|i| alias_letters(&i.events)) else {
            return false;
        };
        // The rest of an alias whose command already started (FE of FER): swallowed.
        let now = ctx.input(|i| i.time);
        if !self.alias_tail.rest.is_empty() && self.alias_tail.take(&t, now) {
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(e, egui::Event::Text(_))
                        && !matches!(e, egui::Event::Key { key, pressed: true, .. }
                            if key.name().len() == 1 && key.name().chars().all(|c| c.is_ascii_alphabetic()))
                })
            });
            return true;
        }
        let env = self.alias_env();
        let only = commands::alias_candidates(&t, env, &self.keymap);
        // A letter nothing answers to is left to the built-in keys.
        if only.is_empty()
            && commands::search_in(&t, env, &self.recent_commands, &self.keymap).is_empty()
        {
            return false;
        }
        let at = ctx.input(|i| i.pointer.hover_pos()).unwrap_or_default();
        // The letter belongs to the field, not to the single-letter keys.
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                !matches!(e, egui::Event::Text(_))
                    && !matches!(e, egui::Event::Key { key, pressed: true, .. }
                        if key.name().len() == 1 && key.name().chars().all(|c| c.is_ascii_alphabetic()))
            })
        });
        // It can only mean one command (E, H, L): at once, no list.
        if let [c] = only.as_slice() {
            self.alias_tail = AliasTail::expect(commands::alias_rest(c, &t, &self.keymap), now);
            self.start_command(c);
            return true;
        }
        self.alias = AliasInput {
            at: Some(at),
            text: t,
            row: 0,
            focus: true,
            last: ctx.input(|i| i.time),
            choosing: false,
        };
        true
    }

    /// Takes this frame's Enter / Space when it confirms the alias of a command
    /// that started by itself; any other key or click ends the wait.
    pub(super) fn alias_confirm_keys(&mut self, ctx: &egui::Context) -> bool {
        if !self.alias_tail.confirm {
            return false;
        }
        let now = ctx.input(|i| i.time);
        let (enter, other) = ctx.input(|i| {
            let enter = i.modifiers.is_none()
                && (i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
            let other = i.pointer.any_pressed()
                || i.events.iter().any(|e| {
                    matches!(e, egui::Event::Key { key, pressed: true, .. }
                        if !matches!(key, Key::Enter | Key::Space)
                            && !(key.name().len() == 1 && key.name().chars().all(|c| c.is_ascii_alphabetic())))
                });
            (enter, other)
        });
        if other {
            self.alias_tail.confirm = false;
            return false;
        }
        if enter && self.alias_tail.take_confirm(now) {
            ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, Key::Enter);
                i.consume_key(egui::Modifiers::NONE, Key::Space);
                i.events
                    .retain(|e| !matches!(e, egui::Event::Text(t) if t == " "));
            });
            return true;
        }
        false
    }

    /// Starts command `c` like a click on its button (the ribbon tab of
    /// its first place comes forward).
    pub(super) fn start_command(&mut self, c: &'static Command) {
        if let Some(commands::Place::Ribbon(tab, _)) = c.places.first()
            && let Some(t) = super::ribbon::Tab::by_label(tab)
        {
            self.tab = t;
        }
        if let Some(a) = c.action {
            self.apply(a);
        }
    }

    /// Draws the open field and its list; handles its keys.
    pub(super) fn alias_window(&mut self, ctx: &egui::Context) {
        let Some(at) = self.alias.at else { return };
        let id = egui::Id::new("alias_field");
        // An alias goes on in the keys' Latin letters on a Cyrillic layout
        // (see `alias_letters`); a field begun in another script keeps it.
        if self.alias.text.is_ascii() {
            ctx.input_mut(|i| latin_text_events(&mut i.events));
        }
        let (up, down, enter, esc) = ctx.input_mut(|i| {
            let space = i.consume_key(egui::Modifiers::NONE, Key::Space);
            if space {
                i.events
                    .retain(|e| !matches!(e, egui::Event::Text(t) if t == " "));
            }
            (
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp)
                    || i.consume_key(egui::Modifiers::SHIFT, Key::Tab),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown)
                    || i.consume_key(egui::Modifiers::NONE, Key::Tab),
                i.consume_key(egui::Modifiers::NONE, Key::Enter) || space,
                i.consume_key(egui::Modifiers::NONE, Key::Escape),
            )
        });
        let env = self.alias_env();
        let hits: Vec<_> =
            commands::search_in(&self.alias.text, env, &self.recent_commands, &self.keymap)
                .into_iter()
                .take(ROWS)
                .collect();
        let n = hits.len().max(1);
        if down {
            self.alias.row = (self.alias.row + 1) % n;
        }
        if up {
            self.alias.row = (self.alias.row + n - 1) % n;
        }
        self.alias.choosing |= up || down;
        self.alias.row = self.alias.row.min(n - 1);
        let mut run: Option<&'static Command> = None;
        let mut close = esc;
        let mut edited = false;
        let bg = super::i18n::bulgarian();
        let current = self.alias.row;
        let area = egui::Area::new(egui::Id::new("alias_area"))
            .fixed_pos(at + egui::vec2(16.0, -26.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                // A label that can be selected would take a click meant for its row.
                ui.style_mut().interaction.selectable_labels = false;
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.alias.text)
                            .id(id)
                            .desired_width(150.0)
                            .hint_text("command"),
                    );
                    if std::mem::take(&mut self.alias.focus) {
                        r.request_focus();
                        if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), id) {
                            let end = egui::text::CCursor::new(self.alias.text.chars().count());
                            st.cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(end)));
                            st.store(ui.ctx(), id);
                        }
                    } else if r.lost_focus() && !enter {
                        // A click on a row takes the focus before it counts as a click: the
                        // field keeps the typing; a click outside closes it (below).
                        r.request_focus();
                    }
                    if r.changed() {
                        self.alias.row = 0;
                        self.alias.last = ui.input(|i| i.time);
                        self.alias.choosing = false;
                        edited = true;
                    }
                    if hits.is_empty() {
                        ui.colored_label(
                            Color32::from_rgb(220, 70, 60),
                            format!("{} — no such command here", self.alias.text),
                        );
                    }
                    egui::ScrollArea::vertical()
                        .max_height(LIST_HEIGHT)
                        .show(ui, |ui| {
                            for (k, h) in hits.iter().enumerate() {
                                let can = h.ready && h.valid;
                                let row = ui.horizontal(|ui| {
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(16.0, 16.0),
                                        egui::Sense::hover(),
                                    );
                                    let pal = if can {
                                        Palette::enabled()
                                    } else {
                                        Palette::disabled()
                                    };
                                    icons::paint(ui.painter(), rect, h.cmd.icon, &pal);
                                    let mut t =
                                        RichText::new(if bg { h.cmd.bg } else { h.cmd.name });
                                    if k == current {
                                        t = t.strong();
                                    }
                                    if !can {
                                        t = t.color(super::theme::tokens().text_weak);
                                    }
                                    let b = ui.add(egui::Button::new(t).frame(k == current));
                                    if let Some(key) = self.keymap.shown_key(h.cmd) {
                                        ui.label(RichText::new(key).monospace().weak());
                                    }
                                    // Why it cannot run here, else where it lives.
                                    let why = h.cmd.unavailable(env);
                                    ui.label(
                                        RichText::new(why.clone().unwrap_or_else(|| h.cmd.path()))
                                            .small()
                                            .weak(),
                                    );
                                    if k == current {
                                        b.scroll_to_me(None);
                                    }
                                    let tip = why.unwrap_or_else(|| h.cmd.tip.to_owned());
                                    if b.on_hover_text(tip).clicked() && can {
                                        run = Some(h.cmd);
                                    }
                                });
                                // The whole row is the target, not only the name.
                                if row.response.interact(egui::Sense::click()).clicked() && can {
                                    run = Some(h.cmd);
                                }
                            }
                        });
                });
            });
        // A click outside the field closes it.
        if ctx.input(|i| i.pointer.any_pressed())
            && let Some(p) = ctx.input(|i| i.pointer.interact_pos())
            && !area.response.rect.contains(p)
        {
            close = true;
        }
        if enter && run.is_none() {
            match hits.get(self.alias.row) {
                Some(h) if h.ready && h.valid => run = Some(h.cmd),
                Some(h) => {
                    self.file_status = Some(Err(format!(
                        "{}: {}",
                        h.cmd.name,
                        h.cmd.unavailable(env).unwrap_or_default()
                    )));
                }
                None => {}
            }
        }
        // What the letters can only mean starts by itself.
        let mut auto = false;
        if run.is_none() {
            let cands = commands::alias_candidates(&self.alias.text, env, &self.keymap);
            let m = commands::alias_match_in(&self.alias.text, env, &self.keymap);
            let idle = ctx.input(|i| i.time) - self.alias.last;
            if edited && let [c] = cands.as_slice() {
                run = Some(*c);
                auto = true;
            } else if self.alias.text.chars().count() >= 2
                && m.exact.is_some()
                // Choosing with the arrows or the mouse: the list waits.
                && !self.alias.choosing
                && !ctx.input(|i| {
                    i.pointer
                        .hover_pos()
                        .is_some_and(|p| area.response.rect.contains(p))
                })
            {
                if idle > ALIAS_WAIT {
                    run = m.exact;
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                        ALIAS_WAIT + 0.05,
                    ));
                }
            }
        }
        if let Some(c) = run {
            let now = ctx.input(|i| i.time);
            if auto {
                self.alias_tail =
                    AliasTail::expect(commands::alias_rest(c, &self.alias.text, &self.keymap), now);
            } else if !enter {
                // Started after the pause: the Enter still to come confirms it.
                self.alias_tail = AliasTail::expect(String::new(), now);
            }
            self.alias = AliasInput::default();
            self.start_command(c);
        } else if close || self.alias.text.is_empty() {
            self.alias = AliasInput::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `FER` typed in a part: `FE` is unique and starts Find Errors; the `R`
    /// that follows belongs to it and is swallowed, not a new search (Revolve).
    #[test]
    fn letters_after_a_unique_prefix_are_swallowed() {
        let km = super::super::keymap::Keymap::default();
        let env = commands::Env::Part;
        let fe = commands::alias_candidates("FE", env, &km);
        assert_eq!(fe.len(), 1, "FE should mean one command");
        assert_eq!(fe[0].id, "part.find_errors");
        let rest = commands::alias_rest(fe[0], "fe", &km);
        assert_eq!(rest, "R");
        let mut tail = AliasTail::expect(rest, 10.0);
        assert!(tail.take("r", 10.2));
        assert!(tail.rest.is_empty());
        // Nothing more is expected: the next letter is a new alias.
        assert!(!tail.take("r", 10.3));
    }

    /// `ESP` + Enter: the command started by itself at the last letter; the
    /// Enter confirms the alias once and never reaches the panel's OK, but a
    /// second Enter or one after a pause is the panel's again.
    #[test]
    fn enter_after_an_alias_confirms_it_once() {
        let mut tail = AliasTail::expect(String::new(), 5.0);
        assert!(tail.take_confirm(5.4));
        assert!(!tail.take_confirm(5.5));
        let mut tail = AliasTail::expect("R".into(), 5.0);
        assert!(!tail.take_confirm(5.0 + ALIAS_CLEAR + 0.1));
        assert!(!AliasTail::default().take_confirm(0.0));
    }

    #[test]
    fn another_letter_or_a_pause_ends_the_tail() {
        let mut tail = AliasTail::expect("MF".into(), 0.0);
        assert!(!tail.take("x", 0.1));
        assert!(tail.rest.is_empty());
        let mut tail = AliasTail::expect("R".into(), 0.0);
        assert!(!tail.take("r", ALIAS_CLEAR + 0.5));
        // A whole alias leaves nothing to swallow.
        let km = super::super::keymap::Keymap::default();
        let c = commands::by_id("part.find_errors").expect("registered");
        assert_eq!(commands::alias_rest(c, "FER", &km), "");
    }

    use eframe::egui::{Event, Key, Modifiers};

    fn key(k: Key) -> Event {
        Event::Key {
            key: k,
            physical_key: Some(k),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    /// The C key on a Bulgarian layout types `ц`: the alias is still C
    /// (Center Point Circle in a sketch), as on a Latin layout.
    #[test]
    fn a_cyrillic_layout_types_the_keys_latin_letter() {
        let bg = [key(Key::C), Event::Text("ц".into())];
        assert_eq!(alias_letters(&bg).as_deref(), Some("c"));
        let latin = [key(Key::C), Event::Text("c".into())];
        assert_eq!(alias_letters(&latin).as_deref(), Some("c"));
        // A letter without a key (an input method) keeps its text.
        assert_eq!(
            alias_letters(&[Event::Text("ц".into())]).as_deref(),
            Some("ц")
        );
        // No letter, no alias.
        assert_eq!(
            alias_letters(&[key(Key::Num5), Event::Text("5".into())]),
            None
        );
        let mut typed = vec![key(Key::R), Event::Text("р".into())];
        latin_text_events(&mut typed);
        assert!(matches!(&typed[1], Event::Text(t) if t == "r"));
    }
}
