//! The Spur Gears generator's window (spec 6.2-design-calculators §3.4, §3.7;
//! Inventor's Spur Gears Component Generator): the Design tab laid out as
//! Inventor's — the Common values, then Gear 1 and Gear 2 side by side —, the
//! Design Guide's computed values written into their fields as the inputs
//! change, the centre distance proposed by two picked axes, a live preview of
//! both gears (or the pinion and its rack) where OK puts them, built on a
//! worker thread.

use std::sync::{Arc, Mutex};

use eframe::egui;

use super::CadCraftApp;
use super::command_ui::RowEvents;
use super::gear_key::{is_spur, pair_of};
use super::part_planned::{PartDialog, Row};
use crate::command::flow::Flow;
use crate::design::gear::{GearPair, Geometry};
use crate::design::gear_model as gear_parts;
use crate::design::rack::{self, RackShape};
use crate::kernel::{Point3, Transform3, Vector3};
use crate::part::PartDocument;

/// What the preview built: the parts by gear index (1 = gear 2 or the rack).
pub(super) type Built = Result<Vec<(usize, Arc<PartDocument>)>, String>;

/// The preview job's state, shared with its worker thread.
#[derive(Debug, Default)]
pub struct PreviewSlot {
    pub(super) running: Option<String>,
    pub(super) done: Option<(String, Built)>,
    pub(super) rev: u64,
}

/// The window's own state (`PartDialog::gear`).
#[derive(Clone, Debug, Default)]
pub struct GearPanel {
    /// The preview's parts.
    pub preview: Arc<Mutex<PreviewSlot>>,
    /// The picks the centre distance was last proposed from.
    pub(super) picks: String,
    /// What the scene shows (parts and places): a change rebuilds it.
    pub(super) scene: String,
    /// A note for the messages strip (the proposed centre distance).
    pub note: Option<String>,
    /// The picture's dimension being edited in place.
    pub dim: Option<super::gear_picture::DimBox>,
}

/// Whether gear 2 is a rack.
pub(super) fn is_rack(d: &PartDialog) -> bool {
    is_spur(d) && d.index(0, "Gear 2 Type") == 1
}

/// The rack of panel `d` (Gear 2 Type Rack).
pub(super) fn rack_shape(d: &PartDialog, pair: &GearPair) -> RackShape {
    let n = |l: &str, def: f64| d.num(0, l).unwrap_or(def);
    RackShape::of(
        pair,
        n("Rack Length", 200.0),
        n("Rack Height", 20.0),
        n("Facewidth 2", 20.0),
    )
}

/// Rows the chosen gear type has no use for (a rack has no teeth count,
/// unit correction or flip of its own; a gear no rack length and height).
pub(super) fn row_hidden(d: &PartDialog, ti: usize, label: &str) -> bool {
    if !is_spur(d) || ti != 0 {
        return false;
    }
    let rack = is_rack(d);
    match label {
        "Rack Length" | "Rack Height" => !rack,
        "Number of Teeth 2" | "Unit Correction 2" | "Flip 2" => rack,
        _ => false,
    }
}

/// Selectors the chosen gear type has no use for: a rack is placed by its
/// pinion.
pub(super) fn sel_hidden(d: &PartDialog, key: &str) -> bool {
    is_rack(d) && matches!(key, "cyl2" | "start2")
}

/// Why a row is off for a rack: the pinion decides.
pub(super) fn rack_off(d: &PartDialog, label: &str) -> Option<&'static str> {
    (is_rack(d)
        && matches!(
            label,
            "Design Guide" | "Desired Gear Ratio" | "Center Distance"
        ))
    .then_some(
        "Rack and pinion: the pinion's module, teeth and unit correction decide; the rack \
             stands at r1 + x1·m from the pinion's axis (see the Results)",
    )
}

/// Writes the Design Guide's computed values into their (greyed) fields, so
/// the panel shows what OK builds: the module (Module), the teeth and unit
/// corrections (Number of Teeth), the centre distance (Center Distance), the
/// unit corrections (Total Unit Correction). A rack: the distance from the
/// pinion's axis to its reference line.
pub(super) fn sync_guide(d: &mut PartDialog) {
    if !is_spur(d) {
        return;
    }
    let p = pair_of(d);
    let set = |d: &mut PartDialog, label: &str, v: f64| {
        if v.is_finite() && d.num(0, label).is_none_or(|x| (x - v).abs() > 1e-9) {
            d.set_num(0, label, v);
        }
    };
    if is_rack(d) {
        if let Ok(g) = rack::rack_geometry(&p) {
            set(d, "Center Distance", g.axis_to_reference);
        }
        return;
    }
    match d.index(0, "Design Guide") {
        0 => set(d, "Module", p.module),
        1 => {
            set(d, "Number of Teeth 1", f64::from(p.teeth[0]));
            set(d, "Number of Teeth 2", f64::from(p.teeth[1]));
            set(d, "Unit Correction 1", p.shift[0]);
            set(d, "Unit Correction 2", p.shift[1]);
        }
        2 => {
            if let Ok(g) = p.geometry() {
                set(d, "Center Distance", g.center_distance);
            }
        }
        _ => {
            set(d, "Unit Correction 1", p.shift[0]);
            set(d, "Unit Correction 2", p.shift[1]);
        }
    }
}

/// The options of Inventor's ">> More" (shown, off: rule 15).
const MORE: &[&str] = &[
    "Internal",
    "Size Type",
    "Helix Angle Flip",
    "Unit Correction Distribution",
    "Input Type",
];

impl PartDialog {
    /// The Design tab of Spur Gears as Inventor lays it out: Common on top,
    /// Gear 1 and Gear 2 side by side (stacked in a narrow window), the More options folded.
    pub(super) fn spur_design_page(
        &mut self,
        ui: &mut egui::Ui,
        ti: usize,
        rows: &'static [Row],
        flow: &Flow,
        ev: &mut RowEvents,
    ) {
        let label = |r: &Row| match *r {
            Row::Head(t) => Some(t),
            _ => None,
        };
        let g1 = rows
            .iter()
            .position(|r| label(r) == Some("Gear 1"))
            .unwrap_or(rows.len());
        let g2 = rows
            .iter()
            .position(|r| label(r) == Some("Gear 2"))
            .unwrap_or(rows.len());
        let is_more = |r: &Row| match *r {
            Row::Check(l, _) | Row::Combo(l, ..) => MORE.contains(&l),
            _ => false,
        };
        let lw = super::panels::label_width(ui.ctx()).min(130.0);
        let grid = |id: &str| {
            egui::Grid::new(("spur_gears", id))
                .num_columns(2)
                .min_col_width(lw)
                .spacing([8.0, 6.0])
        };
        grid("common").show(ui, |ui| {
            for (ri, r) in rows.iter().enumerate().take(g1) {
                if !is_more(r) {
                    self.row(ui, (ti, ri), r, flow, ev);
                }
            }
        });
        egui::CollapsingHeader::new(">> More")
            .id_salt("spur_gears_more")
            .default_open(false)
            .show(ui, |ui| {
                grid("more").show(ui, |ui| {
                    for (ri, r) in rows.iter().enumerate().take(g1) {
                        if is_more(r) {
                            self.row(ui, (ti, ri), r, flow, ev);
                        }
                    }
                });
            });
        ui.separator();
        // Side by side where both fit, else one under the other (a narrow
        // window cut the labels short).
        let side = ui.available_width() >= 2.0 * (lw + 230.0);
        let mut gear = |ui: &mut egui::Ui, id: &str, from: usize, to: usize| {
            grid(id).show(ui, |ui| {
                for (ri, r) in rows.iter().enumerate().take(to).skip(from) {
                    self.row(ui, (ti, ri), r, flow, ev);
                }
            });
        };
        if side {
            ui.columns(2, |c| {
                gear(&mut c[0], "gear1", g1, g2);
                gear(&mut c[1], "gear2", g2, rows.len());
            });
        } else {
            // Narrower: one table, a row per property and a column per gear
            // (the stacked sections made the first page taller than a
            // 1400 × 900 screen).
            self.spur_gear_table(ui, ti, rows, (g1, g2), flow, ev);
        }
    }

    /// Gear 1 and Gear 2 as one table: the property's name, then each
    /// gear's value; a row only one gear has (Gear 2 Type, the rack's
    /// sizes) leaves the other cell empty.
    fn spur_gear_table(
        &mut self,
        ui: &mut egui::Ui,
        ti: usize,
        rows: &'static [Row],
        (g1, g2): (usize, usize),
        flow: &Flow,
        ev: &mut RowEvents,
    ) {
        let pairs = gear_pairs(rows, g1, g2);
        let shown = |d: &PartDialog, r: Option<(usize, &Row)>| {
            r.is_some_and(|(_, r)| match *r {
                Row::Sel(key, ..) => !d.sel_hidden(key),
                Row::Check(l, _) | Row::Num(l, ..) | Row::Combo(l, ..) => !row_hidden(d, ti, l),
                _ => true,
            })
        };
        let g = super::explain::generator_of(self);
        let lw = super::panels::label_width(ui.ctx()).min(120.0);
        let col = ((ui.available_width() - lw - 24.0) / 2.0).max(110.0);
        let ctx = ui.ctx().clone();
        egui::Grid::new(("spur_gears", "pairs"))
            .num_columns(3)
            .min_col_width(lw.min(col))
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                ui.label("");
                ui.label(egui::RichText::new(super::i18n::tr("Gear 1")).strong());
                ui.label(egui::RichText::new(super::i18n::tr("Gear 2")).strong());
                ui.end_row();
                for (name, a, b) in pairs {
                    let (sa, sb) = (shown(self, a), shown(self, b));
                    if !sa && !sb {
                        continue;
                    }
                    // The name, with the help of the first gear's field.
                    let full = a.or(b).map_or("", |(_, r)| row_label(r));
                    let help = g.and_then(|g| Some((g, crate::design::explain::input(g, full)?)));
                    ui.horizontal(|ui| {
                        ui.set_max_width(lw);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(super::i18n::tr(name))
                                    .color(ui.visuals().weak_text_color()),
                            )
                            .wrap(),
                        );
                        if let Some((g, e)) = help {
                            super::explain::help_button(ui, g, e);
                        }
                    });
                    for (on, r) in [(sa, a), (sb, b)] {
                        // A column, so a plane selector's XY / XZ / YZ go
                        // under its Select (side by side they ran out of the
                        // window).
                        ui.vertical(|ui| {
                            ui.set_max_width(col);
                            if let (true, Some((ri, r))) = (on, r) {
                                super::panels::set_labels_off(&ctx, true);
                                self.row(ui, (ti, ri), r, flow, ev);
                                super::panels::set_labels_off(&ctx, false);
                            }
                        });
                    }
                    ui.end_row();
                }
            });
    }
}

/// The label a row is stored by (its field's name).
fn row_label(r: &Row) -> &'static str {
    match *r {
        Row::Sel(_, l, ..)
        | Row::Check(l, _)
        | Row::Num(l, ..)
        | Row::Combo(l, ..)
        | Row::Head(l) => l,
        _ => "",
    }
}

/// A row of the Gear 1 / Gear 2 table: its name, gear 1's row, gear 2's.
type GearPairRow = (
    &'static str,
    Option<(usize, &'static Row)>,
    Option<(usize, &'static Row)>,
);

/// The rows of Gear 1 (`g1..g2`) and Gear 2 (`g2..`) paired by property:
/// "Number of Teeth 1" with "Number of Teeth 2", the model choices
/// ("Gear 1" / "Gear 2") as Model; a row of one gear alone stands by itself.
fn gear_pairs(rows: &'static [Row], g1: usize, g2: usize) -> Vec<GearPairRow> {
    let key = |l: &'static str| -> &'static str {
        match l {
            "Gear 1" | "Gear 2" => "Model",
            "Gear 2 Type" => "Gear Type",
            _ => l
                .strip_suffix(" 1")
                .or_else(|| l.strip_suffix(" 2"))
                .unwrap_or(l),
        }
    };
    let take = |from: usize, to: usize| {
        rows.iter()
            .enumerate()
            .take(to)
            .skip(from)
            .filter(|(_, r)| !matches!(r, Row::Head(_)))
            .collect::<Vec<_>>()
    };
    let (one, two) = (take(g1, g2), take(g2, rows.len()));
    let mut out: Vec<GearPairRow> = Vec::new();
    for (i, r) in &two {
        let k = key(row_label(r));
        let a = one.iter().find(|(_, x)| key(row_label(x)) == k).copied();
        out.push((k, a, Some((*i, *r))));
    }
    // Rows of gear 1 alone, before the first pair.
    for (i, r) in one.iter().rev() {
        let k = key(row_label(r));
        if !out.iter().any(|(x, ..)| *x == k) {
            out.insert(0, (k, Some((*i, *r)), None));
        }
    }
    out
}

/// Where OK puts the gears: each modelled gear's place, its bore, the rack's
/// shape; gear 2 turned to mesh with gear 1.
#[derive(Clone, Debug)]
pub(super) struct GearLayout {
    /// The pair as calculated (a rack: gear 2 stands in for it).
    pub pair: GearPair,
    /// Its geometry.
    pub geometry: Geometry,
    /// (gear index, place, bore diameter, the rack when gear 2 is one).
    pub items: Vec<(usize, Transform3, f64, Option<RackShape>)>,
    /// The gears cut as features into existing parts (Gear k = Feature).
    pub features: Vec<FeatureTarget>,
    /// The existing parts standing as gears (Gear k = Existing).
    pub existing: Vec<FeatureTarget>,
    /// The picked axes do not stand at the centre distance.
    pub warning: Option<String>,
}

/// The start of the panel's note while the layout cannot be made.
const NO_PREVIEW: &str = "Spur Gears, no preview: ";

/// Gear `k`'s bore from its picked cylinder of radius `r`: none when the
/// cylinder is wider than the gear can take (a rim of two modules under the
/// root circle) — a plate's hole the gear only stands over — with a warning
/// instead of a refused OK (generator rules).
fn bore_for(
    g: &Geometry,
    pair: &GearPair,
    k: usize,
    r: Option<f64>,
    warning: &mut Option<String>,
) -> f64 {
    let Some(d) = r.map(|r| 2.0 * r) else {
        return 0.0;
    };
    let most = g.root[k] - 4.0 * pair.module;
    if d <= most {
        return d;
    }
    let w = format!(
        "gear {}'s picked cylinder (Ø{d:.2}) is wider than its bore can be (Ø{most:.2} under the \
         root circle Ø{:.2}): built without a bore",
        k + 1,
        g.root[k]
    );
    *warning = Some(match warning.take() {
        Some(o) => format!("{o}; {w}"),
        None => w,
    });
    0.0
}

/// A gear cut as a feature (Gear k = Feature) or standing as an existing
/// part (Gear k = Existing): the part the picked cylinder lies on (a part of
/// this file, inside a subassembly or in a linked file).
#[derive(Clone, Debug)]
pub(super) struct FeatureTarget {
    /// The gear (0, 1).
    pub k: usize,
    /// The pick (the cylinder the gear stands on).
    pub pick: crate::assembly::GeomRef,
    /// The part, in the top file's terms.
    pub component: crate::document::DocRef,
    /// The part as it stands (the teeth are cut into a copy).
    pub part: Box<PartDocument>,
    /// The gear's frame in the assembly.
    pub place: Transform3,
    /// The gear's frame in the part's coordinates.
    pub local: Transform3,
    /// The cylinder's radius.
    pub radius: f64,
}

/// The occurrences standing as existing gears (Gear k = Existing).
pub(super) fn existing_occurrences(d: &PartDialog) -> Vec<u32> {
    if !is_spur(d) {
        return Vec::new();
    }
    (0..2)
        .filter(|&k| d.index(0, if k == 0 { "Gear 1" } else { "Gear 2" }) == EXISTING)
        .filter_map(|k| d.ref_of(GEAR_KEYS[k].0).map(|r| r.occurrence()))
        .collect()
}

/// The model choice Existing of a spur gear (`asm_planned::SPUR_MODEL`).
pub(super) const EXISTING: usize = 3;

impl GearLayout {
    /// What the parts are built from (not where they stand).
    fn key(&self) -> String {
        let parts: Vec<String> = self
            .items
            .iter()
            .map(|(k, _, b, r)| format!("{k}:{b:.6}:{r:?}"))
            .collect();
        format!("{:?}|{}", self.pair, parts.join(";"))
    }
}

/// The gear selectors of each gear: axis, start plane.
pub(super) const GEAR_KEYS: [(&str, &str); 2] = [("cyl1", "start1"), ("cyl2", "start2")];

/// What the gears' proposals follow: their picks (a change proposes again).
fn picks_key(d: &PartDialog) -> String {
    format!(
        "{:?}{:?}{:?}{:?}",
        d.refs.get("cyl1"),
        d.refs.get("cyl2"),
        d.refs.get("start1"),
        d.check(0, "Flip 1")
    )
}

/// Edit: the picks read back from the gears' relationships count as seen, so
/// they propose nothing over the stored values.
pub(super) fn picks_seen(d: &mut PartDialog) {
    d.gear.picks = picks_key(d);
}

/// Builds the parts of `l` (the worker of the preview and of OK).
pub(super) fn build_part(
    l: &GearLayout,
    k: usize,
    bore: f64,
    rack: Option<&RackShape>,
) -> Result<PartDocument, String> {
    match rack {
        Some(s) => gear_parts::rack_part(s),
        None => gear_parts::gear_part(&l.pair, &l.geometry, k, bore),
    }
}

impl CadCraftApp {
    /// The gears' places from the panel and its picks: a gear on its picked
    /// axis and start plane, else gear 1 at the origin (or its start plane)
    /// and gear 2 beside it at the centre distance; gear 2 turned to mesh. A
    /// rack below its pinion, its teeth facing it.
    pub(super) fn gear_layout(&self, d: &PartDialog) -> Result<GearLayout, String> {
        let typed = pair_of(d);
        let rack_mode = super::gear_window::is_rack(d);
        let pair = if rack_mode {
            rack::rack_geometry(&typed)?;
            rack::equivalent(&typed)
        } else {
            typed
        };
        let g = pair.geometry()?;
        let flip = |k: usize| d.check(0, if k == 0 { "Flip 1" } else { "Flip 2" });
        let (base, r1) = self.axis_placement(d, GEAR_KEYS[0].0, GEAR_KEYS[0].1, flip(0))?;
        let mut items = Vec::new();
        let mut features = Vec::new();
        let mut warning = None;
        let model = |k: usize| d.index(0, if k == 0 { "Gear 1" } else { "Gear 2" });
        let mut existing = Vec::new();
        match model(0) {
            0 => items.push((0, base, bore_for(&g, &pair, 0, r1, &mut warning), None)),
            1 => features.push(self.gear_feature_target(d, 0, base, r1)?),
            EXISTING => existing.push(self.gear_feature_target(d, 0, base, r1)?),
            _ => {}
        }
        if model(1) != 2 {
            if rack_mode {
                if model(1) != 0 {
                    return Err(
                        "a rack is made as a Component only: set Gear 2 to Component".into(),
                    );
                }
                let s = rack_shape(d, &typed);
                s.check()?;
                let at = base * gear_parts::rack_in_pinion(&pair, &s, 0.0);
                items.push((1, at, 0.0, Some(s)));
            } else {
                let picked = d.refs.get(GEAR_KEYS[1].0).is_some_and(|v| !v.is_empty());
                let (mut place, r2) =
                    self.axis_placement(d, GEAR_KEYS[1].0, GEAR_KEYS[1].1, flip(1))?;
                if !picked {
                    place = base
                        * Transform3::new(
                            Vector3::new(g.center_distance, 0.0, 0.0),
                            Vector3::zeros(),
                        );
                }
                // Turned so a space faces gear 1's tooth (gear 1 where it
                // stands even when it is not modelled).
                place = crate::assembly::elements::mesh_turn(&base, &place, pair.teeth);
                let (c1, c2) = (base * Point3::origin(), place * Point3::origin());
                let n = base * Vector3::z();
                let v = c2 - c1;
                let apart = (v - n * n.dot(&v)).norm();
                if (apart - g.center_distance).abs() > 1e-3 {
                    let w = format!(
                        "the axes stand {apart:.3} mm apart, the gears need {:.3} mm",
                        g.center_distance
                    );
                    warning = Some(match warning.take() {
                        Some(o) => format!("{o}; {w}"),
                        None => w,
                    });
                }
                match model(1) {
                    0 => {
                        let bore = bore_for(&g, &pair, 1, r2, &mut warning);
                        items.push((1, place, bore, None));
                    }
                    1 => features.push(self.gear_feature_target(d, 1, place, r2)?),
                    _ => existing.push(self.gear_feature_target(d, 1, place, r2)?),
                }
            }
        }
        Ok(GearLayout {
            pair,
            geometry: g,
            items,
            features,
            existing,
            warning,
        })
    }

    /// Gear `k` = Feature or Existing: the part of its picked cylinder (a
    /// part of this file, one inside a subassembly — the pick's path — or a
    /// part of a linked file) and the gear's frame in it.
    fn gear_feature_target(
        &self,
        d: &PartDialog,
        k: usize,
        place: Transform3,
        radius: Option<f64>,
    ) -> Result<FeatureTarget, String> {
        let n = k + 1;
        let kind = if d.index(0, if k == 0 { "Gear 1" } else { "Gear 2" }) == EXISTING {
            "Existing"
        } else {
            "Feature"
        };
        let r = d.ref_of(GEAR_KEYS[k].0).ok_or(format!(
            "Gear {n} = {kind}: pick the gear's cylindrical face"
        ))?;
        let radius = radius.ok_or(format!(
            "Gear {n} = {kind}: the pick must be a cylindrical face"
        ))?;
        let a = self.assembly().ok_or("no assembly")?;
        let linked = self.linked();
        let t = crate::assembly::generated::cut_target(&self.project, &linked, a, r)
            .map_err(|e| format!("Gear {n} = {kind}: {e}"))?;
        Ok(FeatureTarget {
            k,
            pick: r.clone(),
            component: t.component,
            part: Box::new(t.part),
            place,
            local: t.world.inverse() * place,
            radius,
        })
    }

    /// Once a frame in an assembly while Spur Gears is open: the centre
    /// distance proposed by two newly picked axes, the Design Guide's values
    /// in their fields, the preview built on a worker and shown where OK
    /// puts it. The preview goes when the panel closes.
    pub(super) fn gear_follow(&mut self, ctx: &egui::Context) {
        let shown_key = egui::Id::new("gear_preview_shown");
        let Some(d) = self.part_planned.as_ref().filter(|d| is_spur(d)) else {
            if ctx.data(|m| m.get_temp(shown_key)).unwrap_or(false) {
                ctx.data_mut(|m| m.insert_temp(shown_key, false));
                self.scene_dirty = true;
            }
            return;
        };
        ctx.data_mut(|m| m.insert_temp(shown_key, true));
        // Two axes picked: their distance is the centre distance.
        let picks = picks_key(d);
        let mut proposal = None;
        if picks != d.gear.picks {
            let both = ["cyl1", "cyl2"]
                .iter()
                .all(|k| d.refs.get(*k).is_some_and(|v| !v.is_empty()));
            if both && !is_rack(d) {
                proposal = Some(self.picked_distance(d));
            }
        }
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        d.gear.picks = picks;
        match proposal {
            Some(Ok(a)) => {
                d.set_num(0, "Center Distance", a);
                // The distance is now an input: Center Distance would
                // overwrite it from module and teeth.
                if d.index(0, "Design Guide") == 2 {
                    d.set_index(0, "Design Guide", 0);
                }
                d.gear.note = Some(format!(
                    "Center distance {a:.3} mm taken from the picked axes; the Design Guide ({}) \
                     follows from it",
                    [
                        "Module",
                        "Number of Teeth",
                        "Center Distance",
                        "Total Unit Correction"
                    ][d.index(0, "Design Guide").min(3)]
                ));
            }
            Some(Err(e)) => d.gear.note = Some(format!("Spur Gears: {e}")),
            None => {}
        }
        sync_guide(d);
        // The preview.
        let d = d.clone();
        let layout = match self.gear_layout(&d) {
            Ok(l) => l,
            Err(e) => {
                // Why there is no preview (a planar face picked as the axis…).
                if let Some(p) = self.part_planned.as_mut() {
                    p.gear.note = Some(format!("{NO_PREVIEW}{e}"));
                }
                self.gear_scene_follow(ctx, &d, String::new());
                return;
            }
        };
        if let Some(p) = self.part_planned.as_mut()
            && p.gear
                .note
                .as_ref()
                .is_some_and(|n| n.starts_with(NO_PREVIEW))
        {
            p.gear.note = None;
        }
        let key = layout.key();
        if let Ok(mut slot) = d.gear.preview.lock() {
            let current = slot.done.as_ref().is_some_and(|(k, _)| *k == key);
            if !current && slot.running.is_none() {
                slot.running = Some(key.clone());
                let shared = d.gear.preview.clone();
                let l = layout.clone();
                std::thread::spawn(move || {
                    let built: Built = l
                        .items
                        .iter()
                        .map(|(k, _, bore, r)| {
                            let mut p = build_part(&l, *k, *bore, r.as_ref())?;
                            p.regenerate().map_err(|e| e.to_string())?;
                            Ok((*k, Arc::new(p)))
                        })
                        .collect();
                    if let Ok(mut slot) = shared.lock() {
                        slot.running = None;
                        slot.done = Some((key, built));
                        slot.rev += 1;
                    }
                });
            }
        }
        let rev = d.gear.preview.lock().map_or(0, |s| s.rev);
        let places: Vec<String> = layout
            .items
            .iter()
            .map(|(k, t, ..)| format!("{k}{:?}", t.to_homogeneous()))
            .collect();
        self.gear_scene_follow(ctx, &d, format!("{rev}|{}", places.join(";")));
    }

    /// Rebuilds the scene when what the preview shows changed.
    pub(super) fn gear_scene_follow(&mut self, ctx: &egui::Context, d: &PartDialog, scene: String) {
        if d.gear.scene != scene {
            if let Some(p) = self.part_planned.as_mut() {
                p.gear.scene = scene;
            }
            self.scene_dirty = true;
        }
        // The worker's result arrives without an event.
        if d.gear.preview.lock().is_ok_and(|s| s.running.is_some()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
    }

    /// The distance between the two picked axes (they must be parallel).
    fn picked_distance(&self, d: &PartDialog) -> Result<f64, String> {
        let (t1, _) = self.axis_placement(d, "cyl1", "", false)?;
        let (t2, _) = self.axis_placement(d, "cyl2", "", false)?;
        let (n1, n2) = (t1 * Vector3::z(), t2 * Vector3::z());
        if n1.cross(&n2).norm() > 1e-4 {
            return Err("the picked axes are not parallel (spur gears need parallel axes)".into());
        }
        let v = t2 * Point3::origin() - t1 * Point3::origin();
        let a = (v - n1 * n1.dot(&v)).norm();
        if a < 1e-6 {
            return Err("the picked axes are the same line".into());
        }
        Ok(a)
    }

    /// The preview in the scene: the built gears, see-through, where OK puts
    /// them (blue gear 1, green gear 2 or the rack).
    pub(super) fn gear_preview_scene(&self, g: &mut super::renderer::SceneGeometry) {
        let Some(d) = self.part_planned.as_ref().filter(|d| is_spur(d)) else {
            return;
        };
        let Ok(layout) = self.gear_layout(d) else {
            return;
        };
        let parts: Vec<(usize, Arc<PartDocument>)> = d
            .gear
            .preview
            .lock()
            .ok()
            .and_then(|s| s.done.as_ref().and_then(|(_, r)| r.as_ref().ok().cloned()))
            .unwrap_or_default();
        for (k, place, ..) in &layout.items {
            let Some((_, part)) = parts.iter().find(|(i, _)| i == k) else {
                continue;
            };
            let tint = if *k == 0 {
                [0.35, 0.65, 1.0]
            } else {
                [0.4, 0.85, 0.45]
            };
            super::material::add_part_meshes_seen(g, part, Some(place), Some(tint), Some(0.55));
        }
    }

    /// The preview's state for the messages strip.
    pub(super) fn gear_preview_state(d: &PartDialog) -> Option<String> {
        let s = d.gear.preview.lock().ok()?;
        if s.running.is_some() {
            return Some("Preview: building...".into());
        }
        match &s.done {
            Some((_, Err(e))) => Some(format!("Preview: {e}")),
            _ => None,
        }
    }
}

/// The pair the panel calculates and builds: a rack's pinion with its
/// stand-in gear 2 (`rack::equivalent`), else the pair of the Design Guide.
pub(super) fn calc_pair(d: &PartDialog) -> Result<(GearPair, Geometry), String> {
    let typed = pair_of(d);
    let pair = if is_rack(d) {
        rack::rack_geometry(&typed)?;
        rack::equivalent(&typed)
    } else {
        typed
    };
    let g = pair.geometry()?;
    Ok((pair, g))
}

impl CadCraftApp {
    /// The rest of Edit Spur Gears' OK for a rack and pinion: the parts
    /// replaced, the rack moved to its pinion's new distance (its direction
    /// and slide kept, a space facing the pinion's tooth) and its motion link
    /// made again for the new pitch diameter. One Undo step.
    pub(super) fn rack_replace(
        &mut self,
        d: &PartDialog,
        parts: Vec<PartDocument>,
        pair: &GearPair,
    ) -> Result<String, String> {
        use crate::assembly::elements;
        use crate::document::DocumentData;
        let asm_id = self.part_id;
        let mut trial = self.project.clone();
        let mut by_index: [Option<u32>; 2] = [None, None];
        for (&(occ, doc), part) in d.element_edit.iter().zip(parts) {
            let k = part.element.as_ref().map_or(0, |e| e.index.min(1));
            if let Some(x) = trial.document_mut(doc) {
                x.data = DocumentData::Part(part);
            }
            by_index[k] = Some(occ);
        }
        let shape = rack_shape(d, &pair_of(d));
        if let [Some(o1), Some(o2)] = by_index {
            let asm = |p: &crate::document::Project| match p.document(asm_id).map(|x| &x.data) {
                Some(DocumentData::Assembly(a)) => Ok(a.clone()),
                _ => Err("no assembly is open".to_owned()),
            };
            let a = asm(&trial)?;
            let t1 = a.find(o1).ok_or("the pinion is gone")?.transform;
            let t2 = a.find(o2).ok_or("the rack is gone")?.transform;
            // The pinion's frame turned so its X runs along the rack.
            let v = t1.inverse() * (t2 * Vector3::x());
            let theta = v.y.atan2(v.x);
            let f = t1 * Transform3::new(Vector3::zeros(), Vector3::z() * theta);
            let at = f * gear_parts::rack_in_pinion(pair, &shape, -theta);
            if let Some(ucs) = elements::rack_ucs(&a, o2) {
                elements::move_ucs(&mut trial, asm_id, &ucs, &at)?;
            }
            let mut a = asm(&trial)?;
            if let Some(o) = a.find_mut(o2) {
                o.transform = at;
            }
            let (m1, slide) = (elements::axis_mate(&a, o1), elements::rack_slide(&a, o2));
            if let (Some(m1), Some(slide)) = (m1, slide) {
                a.motion
                    .links
                    .retain(|l| !(l.driver == m1 && l.driven == slide));
                for c in [m1, slide] {
                    if let Some(c) = a.constraint_mut(c) {
                        c.locked = false;
                    }
                }
                let q = trial.clone();
                elements::rack_link(
                    &q,
                    &mut a,
                    m1,
                    slide,
                    f64::from(pair.teeth[0]) * pair.module / 2.0,
                )?;
            }
            if let Some(x) = trial.document_mut(asm_id) {
                x.data = DocumentData::Assembly(a);
            }
        }
        self.history.break_coalescing();
        self.checkpoint("Edit Spur Gears");
        self.project = trial;
        self.history.break_coalescing();
        self.asm_solve(None);
        self.asm.sel = d.element_edit.iter().map(|e| e.0).collect();
        self.asm.sub.clear();
        self.scene_dirty = true;
        Ok(format!(
            "Spur Gears: rack and pinion rebuilt, {:.3} mm of rack per turn",
            std::f64::consts::PI * f64::from(pair.teeth[0]) * pair.module
        ))
    }
}

/// Spur Gears' results for a rack and pinion: the pinion's and the rack's
/// geometry (RP-1152 eq. 1–12 with the rack's teeth taken to infinity), the
/// rack's travel and speed, the bending of both (eq. 53, J laid out from the
/// generated teeth) and the pinion's surface life (eq. 65–70), the rack stood
/// in for by `rack::equivalent`. Failing checks are shown, never refused: OK
/// still builds.
pub(super) fn rack_lines(d: &PartDialog) -> super::gear_key::Lines {
    use crate::design::gear::{self, BendingFactors, GEAR_WEIBULL};
    use crate::design::record::Status;
    let mut l = super::gear_key::Lines {
        note: "Rack and pinion: RP-1152 eq. 1–12 with the rack as a gear of infinitely many teeth; \
               J from the generated teeth (Lewis parabola, Dolan and Broghamer), Kv of Fig. 25",
        ..Default::default()
    };
    let typed = pair_of(d);
    let rg = match rack::rack_geometry(&typed) {
        Ok(g) => g,
        Err(e) => {
            l.error = Some(format!("Spur Gears: {e}"));
            return l;
        }
    };
    let pair = rack::equivalent(&typed);
    let g = match pair.geometry() {
        Ok(g) => g,
        Err(e) => {
            l.error = Some(format!("Spur Gears: {e}"));
            return l;
        }
    };
    let n = |lb: &str, def: f64| d.num(1, lb).unwrap_or(def);
    let m = typed.module;
    l.row(
        "Module",
        format!("{m:.4} mm, pinion {} teeth", typed.teeth[0]),
    );
    l.row(
        "Pitch Diameter",
        format!("{:.3} mm (pinion)", rg.pitch_diameter),
    )
    .formula = format!(
        "d1 = m·z1 = {m}·{} = {:.3} mm",
        typed.teeth[0], rg.pitch_diameter
    );
    l.row("Outside Diameter", format!("{:.3} mm", rg.tip_diameter));
    l.row("Root Diameter", format!("{:.3} mm", rg.root_diameter));
    l.row(
        "Base Circle Diameter",
        format!("{:.3} mm", rg.base_diameter),
    );
    l.row(
        "Axis to Rack Reference Line",
        format!("{:.3} mm", rg.axis_to_reference),
    )
    .formula = format!(
        "a = d1 / 2 + x1·m = {:.3} + {:.4}·{m} = {:.3} mm",
        rg.pitch_diameter / 2.0,
        typed.shift[0],
        rg.axis_to_reference
    );
    l.row("Rack Pitch", format!("{:.4} mm", rg.pitch)).formula =
        format!("p = π·m = π·{m} = {:.4} mm", rg.pitch);
    l.row(
        "Rack Travel per Turn",
        format!("{:.3} mm", rg.travel_per_turn),
    )
    .formula = format!(
        "s = π·d1 = π·{:.3} = {:.3} mm",
        rg.pitch_diameter, rg.travel_per_turn
    );
    let shape = rack_shape(d, &typed);
    l.row(
        "Rack Length",
        format!(
            "{:.3} mm ({} teeth, whole pitches), height {:.3} mm",
            shape.length(),
            shape.teeth,
            shape.height
        ),
    );
    if let Err(e) = shape.check() {
        l.row("Rack", e).status = Status::Fail;
    }
    l.row("Contact Ratio", format!("{:.3}", rg.contact_ratio))
        .formula = format!(
        "ε = (√(ra² − rb²) − r·sin φ + (ha − x1)·m / sin φ) / (π·m·cos φ) = {:.3} / {:.3} = {:.3}",
        rg.contact_length, rg.base_pitch, rg.contact_ratio
    );
    l.row(
        "Smallest Unit Correction (no undercut)",
        format!("{:.4}", rg.min_shift.max(0.0)),
    )
    .formula = format!("x_min = ha − z1·sin² φ / 2 = {:.4}", rg.min_shift);
    let power = n("Power (kW)", 10.0) * 1000.0;
    let rpm = n("Speed (rpm)", 1500.0);
    if power > 0.0 && rpm > 0.0 {
        let t = gear::torque_from_power(power, rpm);
        let (wt, wn) = gear::tooth_loads(&g, t);
        l.row("Torque (gear 1)", format!("{:.2} N·m", t / 1000.0))
            .formula = format!(
            "T = 9549·P / n = 9549·{:.3} / {rpm:.0} = {:.2} N·m",
            power / 1000.0,
            t / 1000.0
        );
        l.row("Tangential Force", format!("{wt:.1} N (the rack's thrust)"))
            .formula = format!("Wt = 2·T / d1 = 2·{t:.0} / {:.3} = {wt:.1} N", g.pitch[0]);
        let v = gear::pitch_line_velocity(g.pitch[0], rpm);
        l.row("Rack Speed", format!("{v:.3} m/s")).formula = format!(
            "v = π·d1·n / 60000 = π·{:.3}·{rpm:.0} / 60000 = {v:.3} m/s",
            g.pitch[0]
        );
        let level = n("Accuracy Level (AGMA)", 8.0).round().clamp(3.0, 11.0) as u32;
        let kv = gear::dynamic_factor(level, v);
        let tip = d.check(1, "Load at the Tip");
        let allowed = n("Allowable Bending Stress (MPa)", 250.0);
        let need = n("Minimal Safety Factor (bending)", 1.5);
        for k in 0..2 {
            let who = if k == 0 { "Gear 1" } else { "Rack" };
            let j = match gear::geometry_factor(&pair, &g, k, tip) {
                Ok(f) => f.j,
                Err(e) => {
                    l.row(format!("{who} Bending Stress (eq. 53)"), e).status = Status::Warning;
                    continue;
                }
            };
            let f = BendingFactors {
                j,
                ka: n("Application Factor Ka", 1.0),
                km: n("Load Distribution Factor Km", 1.3),
                kv,
            };
            let sb = gear::bending_stress(wt, pair.face[k], m, &f);
            let fs = allowed / sb;
            let r = l.row(
                format!("{who} Bending Stress (eq. 53)"),
                format!(
                    "J {j:.3}, {sb:.1} MPa, safety {fs:.2} {} {need:.2}",
                    if fs >= need { "≥" } else { "< (too weak)" }
                ),
            );
            r.status = if fs >= need { Status::Ok } else { Status::Fail };
            r.formula = format!(
                "σb = Wt·Ka·Ks·Km / (Kv·b·m·J) = {wt:.1}·{}·{:.3}·{} / ({kv:.3}·{}·{m}·{j:.3}) = {sb:.1} MPa",
                f.ka,
                gear::size_factor(m),
                f.km,
                pair.face[k],
            );
        }
        let face = pair.face[0].min(pair.face[1]);
        match gear::tooth_life(&g, &pair, wn, face, false) {
            Ok(life) => {
                let t10 = life.t10 * n("Life Factor (material)", 1.0);
                let rel = (n("Reliability (%)", 90.0) / 100.0).clamp(0.01, 0.99999);
                let g10 = gear::gear_life(t10, pair.teeth[0]);
                let hours = gear::life_at(g10, rel, GEAR_WEIBULL) * 1e6 / rpm / 60.0;
                let need_h = n("Required Life (h)", 10000.0);
                let ok = hours >= need_h;
                l.row(
                    "Gear 1 Life (eq. 67, 70)",
                    format!(
                        "{hours:.0} h at {:.2} % {} {need_h:.0} h required",
                        rel * 100.0,
                        if ok { "≥" } else { "< (too short)" }
                    ),
                )
                .status = if ok { Status::Ok } else { Status::Fail };
            }
            Err(e) => {
                l.row("Surface Life", e).status = Status::Warning;
            }
        }
    }
    l.warnings = rg
        .warnings
        .iter()
        .map(|w| format!("Warning: {w}"))
        .collect();
    l
}
