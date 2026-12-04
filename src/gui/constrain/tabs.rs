//! The Place Constraint dialog's Motion, Transitional and Constraint Set tabs (spec 3.1b
//! §3.4a, 3.0 §3.2a): the picks, Rotation / Rotation–Translation with Ratio or Distance and
//! Forward / Reverse, OK through `asm_try` as one Undo step (`assembly::motion_link` makes the
//! link and whatever relationship a turning side lacks).

use eframe::egui::{self, RichText};

use super::super::CadCraftApp;
use super::super::valuefield::ExprValue;
use super::{ConsTab, ConstrainDraft};
use crate::assembly::motion::LinkKind;
use crate::assembly::motion_link::{self, LinkSpec};
use crate::assembly::recognize;
use crate::assembly::relation::{Geom, GeomRef};
use crate::document::{AssemblyDocument, DocRef};
use crate::kernel::Real;

/// Within this many mm a face is on a turning side's axis (Motion's added Mate).
const AXIS_TOL: Real = 0.01;

/// The row of tabs on top of the dialog (only Assembly while a relationship is edited, only
/// the link's own tab while a link is edited).
pub(in crate::gui) fn cons_tabs(ui: &mut egui::Ui, d: &mut ConstrainDraft) {
    let locked = d.edit.is_some() || d.link_edit.is_some();
    ui.horizontal_wrapped(|ui| {
        for t in ConsTab::ALL {
            let on = d.tab == t;
            let r = ui.add_enabled(!locked || on, egui::Button::selectable(on, t.label()));
            if r.clicked() && !on {
                switch_tab(d, t);
            }
        }
    });
    ui.separator();
}

/// Another tab: the picks and values of the one before are dropped (they mean something else
/// there).
fn switch_tab(d: &mut ConstrainDraft, t: ConsTab) {
    *d = ConstrainDraft {
        tab: t,
        preview: d.preview,
        ..ConstrainDraft::new()
    };
}

/// What a Motion side's pick is: its axis, or why it does not fit.
fn motion_axis(g: &Result<Geom, String>) -> Option<motion_link::Axis> {
    g.as_ref().ok().and_then(motion_link::axis_of)
}

impl CadCraftApp {
    /// Selection rows of a link tab with their own labels.
    fn link_rows(&self, ui: &mut egui::Ui, d: &mut ConstrainDraft, labels: [(&str, &str); 2]) {
        ui.label("Selections");
        for (k, ((label, what), g)) in labels
            .into_iter()
            .zip([d.a.clone(), d.b.clone()])
            .enumerate()
        {
            let text = match &g {
                Some(g) => format!("{label}  {}", self.geom_label(g)),
                None => format!("{label}  (pick {what})"),
            };
            if ui
                .selectable_label(d.active == k, text)
                .on_hover_text("Click, then pick in the view")
                .clicked()
            {
                d.active = k;
            }
        }
    }

    /// The Motion tab: type, selections, Ratio / Distance, Forward / Reverse.
    pub(in crate::gui) fn motion_fields(&mut self, ui: &mut egui::Ui, d: &mut ConstrainDraft) {
        ui.label("Type");
        ui.horizontal_wrapped(|ui| {
            for (k, label, tip) in [
                (
                    LinkKind::Rotation,
                    "Rotation",
                    "The second selection turns with the first at the ratio (gears, pulleys)",
                ),
                (
                    LinkKind::RotationTranslation,
                    "Rotation–Translation",
                    "The second selection slides the distance per turn of the first (rack and pinion)",
                ),
            ] {
                let on = d.motion == k;
                if ui.selectable_label(on, label).on_hover_text(tip).clicked() && !on {
                    d.motion = k;
                    d.b = None;
                    d.ratio_typed = false;
                    d.active = usize::from(d.a.is_some());
                    self.motion_default_ratio(d);
                }
            }
        });
        ui.add_space(4.0);
        let second = if d.motion == LinkKind::Rotation {
            "a round face or axis"
        } else {
            "a straight edge along the slide"
        };
        self.link_rows(ui, d, [("1", "a round face or axis"), ("2", second)]);
        ui.add_space(4.0);
        let rt = d.motion == LinkKind::RotationTranslation;
        ui.horizontal(|ui| {
            ui.label(if rt { "Distance" } else { "Ratio" });
            let mut v = d.ratio;
            let r = ui.add(
                ExprValue::new(&mut v)
                    .suffix(if rt { " mm" } else { "" })
                    .cursor(if rt { "Distance" } else { "Ratio" }),
            );
            if v != d.ratio {
                d.ratio = v;
                d.ratio_typed = true;
            }
            r.on_hover_text(if rt {
                "How far the second selection slides per turn of the first (a round first pick: its circumference)"
            } else {
                "Turns of the second selection per turn of the first (two round picks: the first radius over the second)"
            });
        });
        ui.add_space(4.0);
        ui.label("Solution");
        ui.horizontal(|ui| {
            if ui
                .selectable_label(!d.reverse, "Forward")
                .on_hover_text("The same way round (or along the edge's direction)")
                .clicked()
            {
                d.reverse = false;
            }
            if ui
                .selectable_label(d.reverse, "Reverse")
                .on_hover_text("The other way round (gears that roll on each other)")
                .clicked()
            {
                d.reverse = true;
            }
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "A turning side that nothing holds about its axis gets a Mate of axes with the round face it turns in.",
            )
            .weak(),
        );
    }

    /// The Transitional tab: the follower's face, the first face of the cam's chain.
    pub(in crate::gui) fn transitional_fields(
        &mut self,
        ui: &mut egui::Ui,
        d: &mut ConstrainDraft,
    ) {
        self.link_rows(
            ui,
            d,
            [
                ("1", "the follower's face"),
                ("2", "the first face of the cam"),
            ],
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "The follower keeps touching the cam along the relationship it slides on (a Slider joint or a Mate).",
            )
            .weak(),
        );
    }

    /// The Constraint Set tab: two UCS.
    pub(in crate::gui) fn set_fields(&mut self, ui: &mut egui::Ui, d: &mut ConstrainDraft) {
        self.link_rows(
            ui,
            d,
            [
                ("UCS 1", "a component's UCS"),
                ("UCS 2", "another component's UCS"),
            ],
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Their XY, XZ and YZ planes become Flush: three relationships.").weak(),
        );
    }

    /// Motion's Ratio / Distance from the picks, unless typed.
    fn motion_default_ratio(&self, d: &mut ConstrainDraft) {
        if d.ratio_typed {
            return;
        }
        let axis = |g: &Option<GeomRef>| {
            g.as_ref()
                .and_then(|r| motion_axis(&self.asm_local_geom(r)))
        };
        let (a, b) = (axis(&d.a), axis(&d.b));
        d.ratio = motion_link::default_ratio(d.motion, a.as_ref(), b.as_ref());
    }

    /// A pick in a link tab fills the active selection when it fits.
    pub(in crate::gui) fn link_pick(&mut self, g: GeomRef, geom: Result<Geom, String>) {
        let Some(mut d) = self.cons.draft.clone() else {
            return;
        };
        let fits = match (d.tab, d.active) {
            (ConsTab::Motion, 0) => motion_axis(&geom).is_some(),
            (ConsTab::Motion, _) if d.motion == LinkKind::RotationTranslation => {
                matches!(geom, Ok(Geom::Axis { .. }))
            }
            (ConsTab::Motion, _) => motion_axis(&geom).is_some(),
            (ConsTab::Transitional, _) => matches!(g, GeomRef::Face { .. }),
            (ConsTab::Set, _) => motion_link::ucs_of(&g).is_some(),
            (ConsTab::Assembly, _) => true,
        };
        if !fits {
            let why = match (d.tab, d.active) {
                (ConsTab::Motion, 1) if d.motion == LinkKind::RotationTranslation => {
                    "pick a straight edge along the slide"
                }
                (ConsTab::Motion, _) => "pick a round face, a circular edge or an axis",
                (ConsTab::Transitional, _) => "pick a face",
                _ => "pick a UCS of a component (in the browser)",
            };
            self.file_status = Some(Err(format!("{}: {why}", d.command())));
            return;
        }
        let other = if d.active == 0 { &d.b } else { &d.a };
        if other
            .as_ref()
            .is_some_and(|o| o.occurrence() == g.occurrence())
        {
            self.file_status = Some(Err(format!(
                "{}: pick the second selection on another component",
                d.command()
            )));
            return;
        }
        if d.active == 0 {
            d.a = Some(g);
            d.active = 1;
        } else {
            d.b = Some(g);
        }
        if d.tab == ConsTab::Motion {
            self.motion_default_ratio(&mut d);
        }
        self.cons.draft = Some(d);
    }

    /// OK / Apply of a link tab: the link (and what it needs) as one Undo step.
    pub(in crate::gui) fn commit_link(&mut self, d: &ConstrainDraft, close: bool) {
        let (Some(a), Some(b)) = (d.a.clone(), d.b.clone()) else {
            self.file_status = Some(Err(format!("{}: pick both selections first", d.command())));
            return;
        };
        let Some(before) = self.assembly().cloned() else {
            return;
        };
        let spec = LinkSpec {
            a: a.clone(),
            b: b.clone(),
            ratio: d.ratio,
            reverse: d.reverse,
        };
        let mut work = before.clone();
        let made: Result<String, String> = {
            let local = |r: &GeomRef| self.asm_local_in(&before, r);
            match d.tab {
                ConsTab::Motion => {
                    let linked = self.linked();
                    let top = DocRef::local(self.part_id);
                    let partner = |x: &AssemblyDocument, occ: u32, ax: &motion_link::Axis| {
                        recognize::coaxial_faces(
                            &self.project,
                            &linked,
                            top,
                            x,
                            occ,
                            (ax.p, ax.d),
                            AXIS_TOL,
                        )
                    };
                    motion_link::make_motion(
                        &mut work,
                        &local,
                        &partner,
                        d.motion,
                        &spec,
                        d.link_edit,
                        AXIS_TOL,
                    )
                    .map(|m| {
                        let mut s = format!("Motion: link {} added", m.link);
                        for x in &m.added {
                            s.push_str("; ");
                            s.push_str(x);
                        }
                        s
                    })
                }
                ConsTab::Transitional => {
                    motion_link::make_transitional(&mut work, &local, &spec, d.link_edit)
                        .map(|m| format!("Transitional: link {} added", m.link))
                }
                ConsTab::Set => match (motion_link::ucs_of(&a), motion_link::ucs_of(&b)) {
                    (Some(x), Some(y)) => {
                        motion_link::constraint_set(&mut work, (x.0, &x.1, &x.2), (y.0, &y.1, &y.2))
                            .map(|ids| {
                                format!("Constraint Set: {} Flush relationships added", ids.len())
                            })
                    }
                    _ => Err("pick two UCS".into()),
                },
                ConsTab::Assembly => Err("not a link".into()),
            }
        };
        let label = d.command();
        let r = made.and_then(|msg| self.asm_try(label, |x| *x = work).map(|()| msg));
        match r {
            Ok(msg) => {
                log::info!("{msg}");
                self.file_status = Some(Ok(msg));
                self.cons.preview = None;
                if close || d.link_edit.is_some() {
                    self.cons.draft = None;
                } else if let Some(x) = self.cons.draft.as_mut() {
                    *x = ConstrainDraft {
                        tab: x.tab,
                        motion: x.motion,
                        ..ConstrainDraft::new()
                    };
                    self.history.break_coalescing();
                }
                self.scene_dirty = true;
            }
            Err(e) => self.file_status = Some(Err(format!("{label}: {e}"))),
        }
    }

    /// Edit of a motion link: its tab with its picks, or the Motion and Contact window for a
    /// link made there (it has no picks).
    pub(in crate::gui) fn edit_motion_link(&mut self, id: u32) {
        let Some(l) = self
            .assembly()
            .and_then(|a| a.motion.links.iter().find(|l| l.id == id))
            .cloned()
        else {
            return;
        };
        let Some(spec) = l.spec else {
            self.open_motion(super::super::motion::MotionTab::Links);
            return;
        };
        let mut d = ConstrainDraft::new();
        d.tab = if l.kind == LinkKind::Transitional {
            ConsTab::Transitional
        } else {
            ConsTab::Motion
        };
        if d.tab == ConsTab::Motion {
            d.motion = l.kind;
        }
        d.a = Some(spec.a);
        d.b = Some(spec.b);
        d.active = 1;
        d.ratio = spec.ratio;
        d.ratio_typed = true;
        d.reverse = spec.reverse;
        d.link_edit = Some(id);
        self.asm.tool = None;
        self.cons.draft = Some(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::relation::OriginItem;

    fn axis(occurrence: u32) -> GeomRef {
        GeomRef::Origin {
            occurrence,
            sub: Vec::new(),
            item: OriginItem::ZAxis,
        }
    }

    #[test]
    fn a_link_tab_makes_no_relationship_of_its_picks() {
        let mut d = ConstrainDraft::new();
        d.a = Some(axis(1));
        d.b = Some(axis(2));
        assert!(d.constraint().is_some(), "the Assembly tab's Mate");
        for (t, name) in [
            (ConsTab::Motion, "Motion"),
            (ConsTab::Transitional, "Transitional"),
            (ConsTab::Set, "Constraint Set"),
        ] {
            d.tab = t;
            assert!(d.constraint().is_none(), "{t:?}: no preview, no Mate");
            assert_eq!(d.command(), name);
        }
    }

    #[test]
    fn another_tab_starts_empty() {
        let mut d = ConstrainDraft::new();
        d.tab = ConsTab::Motion;
        d.a = Some(axis(1));
        d.b = Some(axis(2));
        d.active = 1;
        d.ratio = 3.0;
        d.ratio_typed = true;
        d.reverse = true;
        d.preview = false;
        switch_tab(&mut d, ConsTab::Transitional);
        assert_eq!(d.tab, ConsTab::Transitional);
        assert!(d.a.is_none() && d.b.is_none());
        assert_eq!(
            (d.active, d.ratio, d.ratio_typed, d.reverse),
            (0, 1.0, false, false)
        );
        assert!(!d.preview, "Show Preview stays the user's");
        assert_eq!(d.motion, LinkKind::Rotation);
    }
}
