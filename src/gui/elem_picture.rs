//! The pictures of the generators other than Spur Gears (spec
//! 6.2-design-calculators §3.7, the generators' common rows): Bevel Gears (the
//! section through both axes), Worm Gear (seen along the gear's axis), Key
//! (the shaft's section and the key from above), Bearing (its section) and
//! Compression Spring (from the side), each drawn to scale from the panel's
//! values with the dimensions that define it; a click on a dimension opens
//! its value in place (`gear_picture::draw_dims`).

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

use super::gear_picture::{Dim, dim_line, draw_dims, finish, fmt, frame};
use super::part_planned::PartDialog;
use std::f64::consts::PI;

const HEIGHT: f32 = 230.0;

/// Blue for the first part, green for the second.
const COLS: [Color32; 2] = [
    Color32::from_rgb(90, 160, 255),
    Color32::from_rgb(100, 200, 120),
];

/// A map from model (x, y) to the picture: `lo`..`hi` fitted into `rect`
/// with `margin` pixels round it, y up.
struct Map {
    rect: Rect,
    s: f64,
    mid: (f64, f64),
}

impl Map {
    fn new(rect: Rect, lo: (f64, f64), hi: (f64, f64), margin: (f32, f32)) -> Map {
        let sx = (f64::from(rect.width()) - 2.0 * f64::from(margin.0)) / (hi.0 - lo.0).max(1e-9);
        let sy = (f64::from(rect.height()) - 2.0 * f64::from(margin.1)) / (hi.1 - lo.1).max(1e-9);
        Map {
            rect,
            s: sx.min(sy).max(1e-6),
            mid: ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0),
        }
    }

    fn at(&self, x: f64, y: f64) -> Pos2 {
        Pos2::new(
            self.rect.center().x + ((x - self.mid.0) * self.s) as f32,
            self.rect.center().y - ((y - self.mid.1) * self.s) as f32,
        )
    }

    fn len(&self, v: f64) -> f32 {
        (v * self.s) as f32
    }
}

/// An editable dimension of tab `tab`'s field `label`.
fn dim(tab: usize, label: &'static str, text: String, at: Pos2, unit: &'static str) -> Dim {
    Dim {
        tab,
        label,
        text,
        at,
        unit,
        editable: true,
        why: "",
    }
}

/// A value shown in the picture that follows from the others.
fn shown(text: String, at: Pos2, why: &'static str) -> Dim {
    Dim {
        tab: 0,
        label: "",
        text,
        at,
        unit: "",
        editable: false,
        why,
    }
}

/// Draws the picture of panel `d`'s generator (nothing for others).
pub(super) fn picture(d: &mut PartDialog, ui: &mut egui::Ui) {
    let drawn = if super::gear_more::is_bevel(d) {
        bevel(d, ui)
    } else if super::gear_more::is_worm(d) {
        worm(d, ui)
    } else if super::gear_key::is_key(d) {
        key(d, ui)
    } else if super::gear_key::is_bearing(d) {
        bearing(d, ui)
    } else if d.kind
        == super::part_planned::Planned::Asm(super::asm_planned::AsmPlanned::CompressionSpring)
    {
        spring(d, ui)
    } else {
        return;
    };
    if drawn {
        finish(d, ui);
    }
}

/// A picture whose values cannot be laid out: the reason in its frame.
fn cannot(ui: &mut egui::Ui, what: &str) -> bool {
    let (rect, painter) = frame(ui, HEIGHT);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        format!("{what}: see the Messages"),
        egui::FontId::proportional(13.0),
        super::theme::tokens().error,
    );
    false
}

fn closed(pts: &[Pos2], st: Stroke, painter: &egui::Painter) {
    let mut v = pts.to_vec();
    if let Some(&p) = pts.first() {
        v.push(p);
    }
    painter.add(egui::Shape::line(v, st));
}

/// Bevel Gears: the section through both axes — each gear's teeth zone
/// between its root and tip cones, from the back to the face width, the
/// pitch cones meeting at the apex.
fn bevel(d: &mut PartDialog, ui: &mut egui::Ui) -> bool {
    let p = super::gear_more::bevel_of(d);
    let Ok(g) = p.geometry() else {
        return cannot(ui, "The gears cannot be laid out");
    };
    let s = p.shaft_angle;
    let apex = (0.0, g.apex[0]);
    let a2 = (-s.sin(), s.cos());
    let o2 = (apex.0 - a2.0 * g.apex[1], apex.1 - a2.1 * g.apex[1]);
    let r2 = g.pitch[1] / 2.0;
    let rad2 = (a2.1, -a2.0); // gear 2's radial direction in the section, square to a2
    let (ha, hf) = (p.module, 1.25 * p.module);
    let k = (g.cone_distance - p.face) / g.cone_distance;
    // Each gear's two pitch points in the section and its axis point.
    let gears = [
        (
            (0.0, 0.0),
            [(g.pitch[0] / 2.0, 0.0), (-g.pitch[0] / 2.0, 0.0)],
        ),
        (
            o2,
            [
                (o2.0 + rad2.0 * r2, o2.1 + rad2.1 * r2),
                (o2.0 - rad2.0 * r2, o2.1 - rad2.1 * r2),
            ],
        ),
    ];
    type Zone = ([(f64, f64); 4], [(f64, f64); 6]);
    let zone = |o: (f64, f64), q: (f64, f64)| -> Zone {
        let e = {
            let v = (q.0 - apex.0, q.1 - apex.1);
            let n = (v.0 * v.0 + v.1 * v.1).sqrt();
            (v.0 / n, v.1 / n)
        };
        let mut nrm = (-e.1, e.0);
        // Outwards: away from the gear's own axis point.
        if nrm.0 * (q.0 - o.0) + nrm.1 * (q.1 - o.1) < 0.0 {
            nrm = (-nrm.0, -nrm.1);
        }
        let tip = (q.0 + nrm.0 * ha, q.1 + nrm.1 * ha);
        let root = (q.0 - nrm.0 * hf, q.1 - nrm.1 * hf);
        let front = |c: (f64, f64)| (apex.0 + k * (c.0 - apex.0), apex.1 + k * (c.1 - apex.1));
        // The body below the teeth, as the part is built: a circle
        // 0.25 m below the roots on the back cone, flat to the axis.
        let hc = hf + 0.25 * ha;
        let rc = (q.0 - nrm.0 * hc, q.1 - nrm.1 * hc);
        let u = {
            let v = (apex.0 - o.0, apex.1 - o.1);
            let n = (v.0 * v.0 + v.1 * v.1).sqrt();
            (v.0 / n, v.1 / n)
        };
        let on_axis = |c: (f64, f64)| {
            let t = (c.0 - o.0) * u.0 + (c.1 - o.1) * u.1;
            (o.0 + u.0 * t, o.1 + u.1 * t)
        };
        let body = [
            root,
            rc,
            on_axis(rc),
            on_axis(front(rc)),
            front(rc),
            front(root),
        ];
        ([tip, root, front(root), front(tip)], body)
    };
    let mut pts: Vec<(f64, f64)> = vec![apex];
    let zones: Vec<(usize, Zone)> = gears
        .iter()
        .enumerate()
        .flat_map(|(i, (o, qs))| qs.iter().map(move |q| (i, zone(*o, *q))))
        .collect();
    for (_, (z, b)) in &zones {
        pts.extend(z.iter().copied());
        pts.extend(b.iter().copied());
    }
    pts.push(o2);
    let lo = pts
        .iter()
        .fold((f64::MAX, f64::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
    let hi = pts
        .iter()
        .fold((f64::MIN, f64::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
    let (rect, painter) = frame(ui, HEIGHT);
    let m = Map::new(rect, lo, hi, (40.0, 30.0));
    let ink = ui.visuals().text_color();
    let thin = Stroke::new(1.0, ink.gamma_multiply(0.45));
    let axis = Stroke::new(0.8, ink.gamma_multiply(0.35));
    for (i, (z, b)) in &zones {
        let body: Vec<Pos2> = b.iter().map(|p| m.at(p.0, p.1)).collect();
        painter.add(egui::Shape::line(
            body,
            Stroke::new(1.0, COLS[*i].gamma_multiply(0.7)),
        ));
        let v: Vec<Pos2> = z.iter().map(|p| m.at(p.0, p.1)).collect();
        painter.add(egui::Shape::convex_polygon(
            v.clone(),
            COLS[*i].gamma_multiply(0.25),
            Stroke::NONE,
        ));
        closed(&v, Stroke::new(1.2, COLS[*i]), &painter);
    }
    for (o, qs) in &gears {
        for q in qs {
            painter.line_segment([m.at(apex.0, apex.1), m.at(q.0, q.1)], thin);
        }
        // The axis, from behind the back to the apex.
        let back = (2.0 * o.0 - apex.0, 2.0 * o.1 - apex.1);
        let from = (o.0 + (back.0 - o.0) * 0.15, o.1 + (back.1 - o.1) * 0.15);
        painter.line_segment([m.at(from.0, from.1), m.at(apex.0, apex.1)], axis);
    }
    painter.circle_filled(m.at(apex.0, apex.1), 2.5, ink);
    let top = rect.top() + 12.0;
    let left = rect.left() + 44.0;
    let mid1 = m.at(0.0, -hf * 1.6);
    let mid2 = m.at(o2.0, o2.1);
    let dims = vec![
        dim(
            0,
            "Module",
            format!("m = {}", fmt(p.module)),
            Pos2::new(left, top),
            " mm",
        ),
        dim(
            0,
            "Number of Teeth 1",
            format!("z1 = {}", p.teeth[0]),
            mid1,
            "",
        ),
        dim(
            0,
            "Number of Teeth 2",
            format!("z2 = {}", p.teeth[1]),
            mid2 + Vec2::new(16.0, 0.0),
            "",
        ),
        dim(
            0,
            "Shaft Angle",
            format!("Σ = {}°", fmt(s.to_degrees())),
            m.at(apex.0, apex.1) + Vec2::new(0.0, -14.0),
            "°",
        ),
        dim(
            0,
            "Facewidth",
            format!("b = {}", fmt(p.face)),
            {
                let z = &zones[0].1.0;
                let c = ((z[0].0 + z[3].0) / 2.0, (z[0].1 + z[3].1) / 2.0);
                m.at(c.0, c.1) + Vec2::new(26.0, 0.0)
            },
            " mm",
        ),
        shown(
            format!("R = {}", fmt(g.cone_distance)),
            Pos2::new(rect.right() - 60.0, top),
            "The cone distance follows from module, teeth and shaft angle",
        ),
        shown(
            format!("Ø{} / Ø{}", fmt(g.pitch[0]), fmt(g.pitch[1])),
            Pos2::new(rect.right() - 70.0, top + 18.0),
            "The pitch diameters follow from module and teeth",
        ),
    ];
    draw_dims(d, ui, &painter, dims);
    true
}

/// Worm Gear seen along the gear's axis: the worm's axial section (its
/// thread above and below the axis), the gear's teeth round it.
fn worm(d: &mut PartDialog, ui: &mut egui::Ui) -> bool {
    let p = super::gear_more::worm_of(d);
    let Ok(g) = p.geometry() else {
        return cannot(ui, "The worm drive cannot be laid out");
    };
    let (len, a) = (g.length, g.center_distance);
    let ra2 = g.tip[1] / 2.0;
    let zc = len / 2.0;
    // Picture x = along the worm, y = towards the gear (whose centre is at
    // (zc, a)); the gear drawn where it meets the worm.
    let lo = (-0.05 * len, -g.tip[0] / 2.0 - 2.0 * p.module);
    let hi = (len * 1.05, (a - 0.35 * ra2).max(g.tip[0] / 2.0));
    let lo = (lo.0.min(zc - ra2 * 0.6), lo.1);
    let hi = (hi.0.max(zc + ra2 * 0.6), hi.1);
    let (rect, painter) = frame(ui, HEIGHT);
    let m = Map::new(rect, lo, hi, (40.0, 30.0));
    let ink = ui.visuals().text_color();
    let thin = Stroke::new(1.0, ink.gamma_multiply(0.45));
    // The worm: its thread at θ = 0 (above) and θ = π (below).
    let steps = 400;
    let hand = if p.right_hand { 1.0 } else { -1.0 };
    let edge = |theta: f64, sign: f64| -> Vec<Pos2> {
        (0..=steps)
            .map(|i| {
                let z = len * f64::from(i) / f64::from(steps);
                let u = z - zc - hand * g.lead * theta / (2.0 * PI);
                let r = crate::design::worm::thread_radius(&p, &g, u);
                m.at(z, sign * r)
            })
            .collect()
    };
    let mut outline = edge(0.0, 1.0);
    let mut below = edge(PI, -1.0);
    below.reverse();
    outline.extend(below);
    closed(&outline, Stroke::new(1.2, COLS[0]), &painter);
    painter.line_segment(
        [m.at(lo.0, 0.0), m.at(hi.0, 0.0)],
        Stroke::new(0.8, ink.gamma_multiply(0.35)),
    );
    // The gear's teeth (a spur gear's outline of its teeth, seen along its
    // axis), clipped to the picture.
    let pair = crate::design::gear::GearPair {
        module: p.module,
        pressure_angle: p.pressure_angle,
        teeth: [p.teeth, p.teeth],
        ..crate::design::gear::GearPair::default()
    };
    if let Ok(gg) = pair.geometry()
        && let Ok((side, ..)) = crate::design::gear::tooth_side(&pair, &gg, 0, 16)
    {
        let z2 = p.teeth as usize;
        let c = (zc, a);
        let mut pts = Vec::new();
        // A space of the gear faces the worm's tooth at the middle.
        let turn = -PI / 2.0 + PI / z2 as f64;
        for t in 0..z2 {
            let ct = turn + 2.0 * PI * t as f64 / z2 as f64;
            for &(r, psi) in &side {
                pts.push(m.at(c.0 + r * (ct - psi).cos(), c.1 + r * (ct - psi).sin()));
            }
            for &(r, psi) in side.iter().rev() {
                pts.push(m.at(c.0 + r * (ct + psi).cos(), c.1 + r * (ct + psi).sin()));
            }
        }
        if let Some(&p0) = pts.first() {
            pts.push(p0);
        }
        painter.add(egui::Shape::line(pts, Stroke::new(1.2, COLS[1])));
        painter.circle_stroke(m.at(c.0, c.1), m.len(g.pitch[1] / 2.0), thin);
    }
    let top = rect.top() + 12.0;
    let left = rect.left() + 44.0;
    let below_y = m.at(0.0, -g.tip[0] / 2.0).y + 12.0;
    let (q0, q1) = (m.at(0.0, lo.1), m.at(len, lo.1));
    dim_line(
        &painter,
        q0 + Vec2::new(0.0, -4.0),
        q1 + Vec2::new(0.0, -4.0),
        ink,
    );
    let dims = vec![
        dim(
            0,
            "Module",
            format!("m = {}", fmt(p.module)),
            Pos2::new(left, top),
            " mm",
        ),
        dim(
            0,
            "Number of Starts",
            format!("z1 = {}", p.starts),
            Pos2::new(left, top + 18.0),
            "",
        ),
        dim(
            0,
            "Diameter Factor",
            format!("q = {}", fmt(p.diameter_factor)),
            Pos2::new(left, top + 36.0),
            "",
        ),
        dim(
            0,
            "Worm Length",
            format!("L = {}", fmt(len)),
            Pos2::new((q0.x + q1.x) / 2.0, below_y.min(q0.y - 14.0)),
            " mm",
        ),
        dim(
            0,
            "Number of Teeth 2",
            format!("z2 = {}", p.teeth),
            Pos2::new(rect.right() - 60.0, top + 18.0),
            "",
        ),
        dim(
            0,
            "Facewidth 2",
            format!("b2 = {}", fmt(p.face)),
            Pos2::new(rect.right() - 60.0, top + 36.0),
            " mm",
        ),
        shown(
            format!("a = {}", fmt(a)),
            Pos2::new(rect.right() - 60.0, top),
            "The centre distance follows from module, q and the gear's teeth",
        ),
    ];
    draw_dims(d, ui, &painter, dims);
    true
}

/// Key: the shaft's section with the key in its groove and the hub's
/// groove above, and the key seen from above beside it.
fn key(d: &mut PartDialog, ui: &mut egui::Ui) -> bool {
    let dia = d.num(1, "Shaft Diameter").unwrap_or(40.0);
    let len = d.num(1, "Key Length").unwrap_or(50.0);
    let Ok(k) = crate::design::key::size_for(dia) else {
        return cannot(ui, "No key fits this shaft");
    };
    let rounded = d.index(0, "Groove") != 1;
    let r = dia / 2.0;
    let hub = r * 1.6;
    // The section at x = 0, the key from above at x = hub + gap ...
    let gap = hub * 0.5;
    let x0 = hub + gap;
    let lo = (-hub, -hub);
    let hi = (x0 + len, hub);
    let (rect, painter) = frame(ui, HEIGHT);
    let m = Map::new(rect, lo, hi, (36.0, 30.0));
    let ink = ui.visuals().text_color();
    let thin = Stroke::new(1.0, ink.gamma_multiply(0.45));
    painter.circle_stroke(m.at(0.0, 0.0), m.len(hub), thin);
    painter.circle_stroke(m.at(0.0, 0.0), m.len(r), Stroke::new(1.2, COLS[0]));
    // The shaft's groove, the key in it, the hub's groove over it.
    let b2 = k.b / 2.0;
    let floor = r - k.t1;
    let groove: Vec<Pos2> = [(-b2, r), (-b2, floor), (b2, floor), (b2, r)]
        .iter()
        .map(|q| m.at(q.0, q.1))
        .collect();
    painter.add(egui::Shape::line(groove, Stroke::new(1.0, COLS[0])));
    let hub_top = r + k.t2;
    let hubg: Vec<Pos2> = [(-b2, r), (-b2, hub_top), (b2, hub_top), (b2, r)]
        .iter()
        .map(|q| m.at(q.0, q.1))
        .collect();
    painter.add(egui::Shape::line(hubg, thin));
    let key_rect = Rect::from_two_pos(m.at(-b2, floor), m.at(b2, floor + k.h));
    painter.rect_filled(key_rect, 0.0, COLS[1].gamma_multiply(0.5));
    painter.rect_stroke(
        key_rect,
        0.0,
        Stroke::new(1.2, COLS[1]),
        egui::StrokeKind::Middle,
    );
    // The key from above: its length along x, its width up.
    let kr = Rect::from_two_pos(m.at(x0, -b2), m.at(x0 + len, b2));
    let round = if rounded { m.len(b2) } else { 0.0 };
    painter.rect_filled(kr, round, COLS[1].gamma_multiply(0.5));
    painter.rect_stroke(
        kr,
        round,
        Stroke::new(1.2, COLS[1]),
        egui::StrokeKind::Middle,
    );
    let (q0, q1) = (m.at(x0, -b2 - r * 0.4), m.at(x0 + len, -b2 - r * 0.4));
    dim_line(&painter, q0, q1, ink);
    let dims = vec![
        dim(
            1,
            "Shaft Diameter",
            format!("Ø{}", fmt(dia)),
            m.at(0.0, -r * 0.45),
            " mm",
        ),
        shown(
            format!("{} × {}", fmt(k.b), fmt(k.h)),
            m.at(0.0, hub) + Vec2::new(0.0, -10.0),
            "The key's section b × h follows from the shaft's diameter (DIN 6885)",
        ),
        dim(
            1,
            "Key Length",
            format!("l = {}", fmt(len)),
            Pos2::new((q0.x + q1.x) / 2.0, q0.y + 12.0),
            " mm",
        ),
    ];
    draw_dims(d, ui, &painter, dims);
    true
}

/// Bearing: its section through the axis (rings and rolling elements above
/// and below the axis).
fn bearing(d: &mut PartDialog, ui: &mut egui::Ui) -> bool {
    let n = |l: &str, def: f64| d.num(0, l).unwrap_or(def);
    let (bore, od, w) = (
        n("Diameter", 20.0),
        n("Outside Diameter", 47.0),
        n("Width", 14.0),
    );
    if !(bore > 0.0 && od > bore && w > 0.0) {
        return cannot(ui, "The bearing's sizes do not fit");
    }
    let roller = d.index(1, "Bearing Type") == 1;
    let (ri, ro) = (bore / 2.0, od / 2.0);
    let pitch = (ri + ro) / 2.0;
    let e = ((ro - ri) * 0.32).min(w * 0.45);
    let lo = (-w * 1.2, -ro * 1.15);
    let hi = (w * 2.2, ro * 1.15);
    let (rect, painter) = frame(ui, HEIGHT);
    let m = Map::new(rect, lo, hi, (36.0, 26.0));
    let ink = ui.visuals().text_color();
    painter.line_segment(
        [m.at(lo.0, 0.0), m.at(hi.0, 0.0)],
        Stroke::new(0.8, ink.gamma_multiply(0.35)),
    );
    for sign in [1.0, -1.0] {
        let y = |v: f64| sign * v;
        let ring = |a: f64, b: f64| Rect::from_two_pos(m.at(0.0, y(a)), m.at(w, y(b)));
        for (a, b) in [(ri, pitch - e * 0.55), (pitch + e * 0.55, ro)] {
            let r = ring(a, b);
            painter.rect_filled(r, 1.0, COLS[0].gamma_multiply(0.3));
            painter.rect_stroke(r, 1.0, Stroke::new(1.2, COLS[0]), egui::StrokeKind::Middle);
        }
        let c = m.at(w / 2.0, y(pitch));
        if roller {
            let r = Rect::from_center_size(c, Vec2::new(m.len(e * 1.6), m.len(e * 1.8)));
            painter.rect_filled(r, 1.0, COLS[1].gamma_multiply(0.5));
            painter.rect_stroke(r, 1.0, Stroke::new(1.2, COLS[1]), egui::StrokeKind::Middle);
        } else {
            painter.circle_filled(c, m.len(e), COLS[1].gamma_multiply(0.5));
            painter.circle_stroke(c, m.len(e), Stroke::new(1.2, COLS[1]));
        }
    }
    let (q0, q1) = (m.at(0.0, -ro - 1.0), m.at(w, -ro - 1.0));
    dim_line(
        &painter,
        q0 + Vec2::new(0.0, 6.0),
        q1 + Vec2::new(0.0, 6.0),
        ink,
    );
    let x = m.at(w, 0.0).x + 14.0;
    let (b0, b1) = (
        Pos2::new(x, m.at(0.0, ri).y),
        Pos2::new(x, m.at(0.0, -ri).y),
    );
    dim_line(&painter, b0, b1, ink);
    let (o0, o1) = (
        Pos2::new(x + 40.0, m.at(0.0, ro).y),
        Pos2::new(x + 40.0, m.at(0.0, -ro).y),
    );
    dim_line(&painter, o0, o1, ink);
    let from = "From the bearing chosen in the list";
    let dims = vec![
        dim(
            0,
            "Diameter",
            format!("d = {}", fmt(bore)),
            Pos2::new(x + 2.0, m.at(0.0, 0.0).y - 10.0),
            " mm",
        ),
        shown(
            format!("D = {}", fmt(od)),
            Pos2::new(x + 44.0, m.at(0.0, 0.0).y + 10.0),
            from,
        ),
        shown(
            format!("B = {}", fmt(w)),
            Pos2::new((q0.x + q1.x) / 2.0, q0.y + 18.0),
            from,
        ),
    ];
    draw_dims(d, ui, &painter, dims);
    true
}

/// Compression Spring from the side: the wire's centre line as it winds
/// (its pitch, closed and ground ends as OK builds them), drawn as thick as
/// the wire.
fn spring(d: &mut PartDialog, ui: &mut egui::Ui) -> bool {
    let model = super::gear_key::spring_model_of(d);
    let Ok(pitch) = model.pitch() else {
        return cannot(ui, "The spring cannot be wound");
    };
    let rm = model.mean_diameter / 2.0;
    let od = model.mean_diameter + model.wire;
    let len = model.free_length;
    let lo = (-od * 0.9, -len * 0.06);
    let hi = (od * 1.3, len * 1.06);
    let (rect, painter) = frame(ui, HEIGHT);
    // The spring stands upright: picture x = across, y = along the axis.
    let m = Map::new(rect, lo, hi, (30.0, 22.0));
    let ink = ui.visuals().text_color();
    let turns = model.total_coils();
    let steps = (turns * 48.0).ceil().max(8.0) as usize;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = turns * std::f64::consts::TAU * i as f64 / steps as f64;
            let z = model
                .centre_z(t, pitch)
                .clamp(model.wire / 2.0, len - model.wire / 2.0);
            m.at(rm * t.cos(), z)
        })
        .collect();
    painter.add(egui::Shape::line(
        pts,
        Stroke::new(m.len(model.wire).max(1.0), COLS[0].gamma_multiply(0.8)),
    ));
    for z in [0.0, len] {
        painter.line_segment(
            [m.at(-od * 0.7, z), m.at(od * 0.7, z)],
            Stroke::new(0.8, ink.gamma_multiply(0.4)),
        );
    }
    let x = m.at(od * 0.75, 0.0).x;
    dim_line(
        &painter,
        Pos2::new(x, m.at(0.0, 0.0).y),
        Pos2::new(x, m.at(0.0, len).y),
        ink,
    );
    let (w0, w1) = (m.at(-od / 2.0, len * 1.03), m.at(od / 2.0, len * 1.03));
    dim_line(&painter, w0, w1, ink);
    let dims = vec![
        dim(
            0,
            "Free Length",
            format!("L0 = {}", fmt(len)),
            Pos2::new(x + 30.0, m.at(0.0, len / 2.0).y),
            " mm",
        ),
        dim(
            0,
            "Outer Diameter",
            format!("D = {}", fmt(od)),
            Pos2::new((w0.x + w1.x) / 2.0, w0.y - 10.0),
            " mm",
        ),
        dim(
            0,
            "Wire Diameter",
            format!("d = {}", fmt(model.wire)),
            Pos2::new(rect.left() + 40.0, rect.top() + 12.0),
            " mm",
        ),
        dim(
            0,
            "Active Coils",
            format!("n = {}", fmt(model.active)),
            Pos2::new(rect.left() + 40.0, rect.top() + 30.0),
            "",
        ),
    ];
    draw_dims(d, ui, &painter, dims);
    true
}
