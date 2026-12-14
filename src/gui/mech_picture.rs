//! The pictures of the mechanical calculators (spec
//! 6.2-mechanical-calculators): drawn from the panel's values, their sizes
//! clickable to type them in place (`cam_picture::dims_ui`). The chains draw
//! each member as an arrow along the stack and the closing dimension under
//! them.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

use super::calc_window::Calc;
use super::cam_picture::{Dim, Map, fmt};
use super::mech_calc::{brake_of, hub_of};
use super::part_planned::PartDialog;
use crate::design::brake::{BandScheme, Kind as BrakeKind};
use crate::design::clamp_hub::HubKind;

/// The colours of a picture.
#[derive(Clone, Copy)]
pub(super) struct Ink {
    pub line: Color32,
    pub faint: Color32,
    pub part: Color32,
    pub hot: Color32,
    pub load: Color32,
}

fn dim(label: &str, text: String, at: Pos2, unit: &'static str, value: f64) -> Dim {
    (label.to_owned(), text, at, unit, value)
}

/// A line from `from` to `to` with a head of fixed size at `to`
/// (`Painter::arrow` scales its head with the length).
fn arrow(p: &egui::Painter, from: Pos2, to: Pos2, c: Color32) {
    p.line_segment([from, to], Stroke::new(1.6, c));
    let len = (to - from).length();
    if len < 1e-3 {
        return;
    }
    let d = (to - from) / len * 8.0_f32.min(len * 0.5);
    let n = Vec2::new(-d.y, d.x) * 0.45;
    p.add(egui::Shape::convex_polygon(
        vec![to, to - d + n, to - d - n],
        c,
        Stroke::NONE,
    ));
}

fn double_arrow(p: &egui::Painter, a: Pos2, b: Pos2, st: Stroke) {
    p.line_segment([a, b], st);
    let d = (b - a).normalized() * 6.0;
    let n = Vec2::new(-d.y, d.x) * 0.5;
    for (tip, dir) in [(b, d), (a, -d)] {
        p.add(egui::Shape::convex_polygon(
            vec![tip, tip - dir + n, tip - dir - n],
            st.color,
            Stroke::NONE,
        ));
    }
}

type Drawn = Result<Vec<Dim>, String>;

/// Draws calculator `c`'s picture into `area`.
pub(super) fn draw(d: &PartDialog, c: Calc, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    match c {
        Calc::Tolerance | Calc::Stack => chain(d, c, p, area, ink),
        Calc::SplitHub | Calc::SlottedHub => hub(d, c, p, area, ink),
        Calc::Drum | Calc::Disc | Calc::ConeBrake | Calc::Band => brake(d, c, p, area, ink),
        Calc::BearingLife => bearing(d, p, area, ink),
        _ => Ok(Vec::new()),
    }
}

/// The members as arrows from a common start, row by row, and the closing
/// dimension (dashed) from the start to where the chain ends.
fn chain(d: &PartDialog, c: Calc, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    let members = d.chain.members()?;
    if members.is_empty() {
        let hint = if c == Calc::Stack {
            "Pick the faces of the stack in the view"
        } else {
            "Add Dimension adds the chain's first member"
        };
        p.text(
            area.center(),
            egui::Align2::CENTER_CENTER,
            super::i18n::tr(hint),
            egui::FontId::proportional(13.0),
            ink.faint,
        );
        return Ok(Vec::new());
    }
    let mut x = 0.0;
    let mut spans = Vec::new();
    for m in &members {
        let x1 = x + m.sense.sign() * m.nominal;
        spans.push((x, x1));
        x = x1;
    }
    let lo = spans.iter().map(|s| s.0.min(s.1)).fold(0.0, f64::min);
    let hi = spans.iter().map(|s| s.0.max(s.1)).fold(0.0, f64::max);
    // Along the stack to scale; one row per member and one for the closing
    // dimension across (the rows are not to scale).
    let inner = area.shrink2(Vec2::new(16.0, 10.0));
    let span = (hi - lo).max(1e-6);
    let sx = |v: f64| inner.left() + ((v - lo) / span) as f32 * inner.width();
    let rows = members.len() + 1;
    let pitch = (inner.height() / rows as f32).min(34.0);
    let top = inner.top() + (inner.height() - pitch * rows as f32) / 2.0;
    let sy = |i: usize| top + pitch * (i as f32 + 0.75);
    // Faces where the members meet.
    let mut faces: Vec<f64> = spans.iter().flat_map(|s| [s.0, s.1]).collect();
    faces.sort_by(f64::total_cmp);
    faces.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    for f in &faces {
        p.line_segment(
            [
                Pos2::new(sx(*f), top),
                Pos2::new(sx(*f), sy(rows - 1) + 4.0),
            ],
            Stroke::new(1.0, ink.faint),
        );
    }
    let font = egui::FontId::proportional(12.0);
    for (i, (s, mem)) in spans.iter().zip(&members).enumerate() {
        let y = sy(i);
        let col = if mem.sense.sign() > 0.0 {
            ink.load
        } else {
            ink.line
        };
        arrow(p, Pos2::new(sx(s.0), y), Pos2::new(sx(s.1), y), col);
        let sign = if mem.sense.sign() > 0.0 { "+" } else { "−" };
        p.text(
            Pos2::new((sx(s.0) + sx(s.1)) / 2.0, y - 3.0),
            egui::Align2::CENTER_BOTTOM,
            format!("{} ({sign}) {}", mem.name, fmt(mem.nominal)),
            font.clone(),
            ink.line,
        );
    }
    let y = sy(rows - 1);
    let (a, b) = (Pos2::new(sx(0.0), y), Pos2::new(sx(x), y));
    p.extend(egui::Shape::dashed_line(
        &[a, b],
        Stroke::new(1.6, ink.hot),
        6.0,
        4.0,
    ));
    for e in [a, b] {
        p.circle_filled(e, 2.5, ink.hot);
    }
    let label = if c == Calc::Stack { "Gap" } else { "Closing" };
    let text = format!("{} {}", super::i18n::tr(label), fmt(x));
    // Kept inside the picture when the closing dimension sits at one end.
    let at = Pos2::new(
        ((a.x + b.x) / 2.0).clamp(inner.left() + 40.0, inner.right() - 40.0),
        y - 3.0,
    );
    let design = c == Calc::Tolerance && d.index(0, "Type of Calculation") == 1;
    if design {
        // The required closing nominal is a row: typed in place.
        Ok(vec![dim("Closing Nominal", text, at, "mm", x)])
    } else {
        p.text(at, egui::Align2::CENTER_BOTTOM, text, font, ink.hot);
        Ok(Vec::new())
    }
}

/// The hub across its axis: shaft, hub, bolts (separated: two halves; slotted:
/// the slot and the bolt across it).
fn hub(d: &PartDialog, c: Calc, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    let h = hub_of(c, d);
    let (r, rh) = (h.d / 2.0, h.dh / 2.0);
    if !(r > 0.0 && rh > r) {
        return Err("the hub must be wider than the shaft".into());
    }
    let reach = if h.kind == HubKind::Slotted {
        (h.bolt_distance + 0.25 * rh).max(rh)
    } else {
        rh * 1.35
    };
    let m = Map::new(area, [-reach, -rh * 1.2], [reach, rh * 1.25], 26.0);
    let st = Stroke::new(1.2, ink.line);
    p.circle(m.to(0.0, 0.0), (rh * m.s) as f32, ink.part, st);
    p.circle(
        m.to(0.0, 0.0),
        (r * m.s) as f32,
        ink.faint.gamma_multiply(0.5),
        st,
    );
    let mut dims = vec![
        dim(
            "Shaft Diameter",
            format!("Ø{}", fmt(h.d)),
            m.to(0.0, 0.0),
            " mm",
            h.d,
        ),
        dim(
            "Hub Outer Diameter",
            format!("Ø{}", fmt(h.dh)),
            m.to(0.0, -rh) + Vec2::new(0.0, 12.0),
            " mm",
            h.dh,
        ),
    ];
    let bolt = Stroke::new(2.4, ink.load);
    match h.kind {
        HubKind::Separated => {
            p.line_segment(
                [m.to(-reach, 0.0), m.to(reach, 0.0)],
                Stroke::new(1.0, ink.faint),
            );
            for s in [-1.0, 1.0] {
                let x = s * (r + rh) / 2.0;
                p.line_segment([m.to(x, -rh * 0.9), m.to(x, rh * 0.9)], bolt);
            }
        }
        HubKind::Slotted => {
            let gap = (rh - r) * 0.08;
            let c0 = h.bolt_distance;
            p.line_segment([m.to(r, gap), m.to(reach, gap)], st);
            p.line_segment([m.to(r, -gap), m.to(reach, -gap)], st);
            p.line_segment([m.to(c0, -rh * 0.55), m.to(c0, rh * 0.55)], bolt);
            p.circle_filled(m.to(-rh, 0.0), 3.0, ink.hot);
            double_arrow(
                p,
                m.to(0.0, rh * 0.75),
                m.to(c0, rh * 0.75),
                Stroke::new(1.0, ink.line),
            );
            dims.push(dim(
                "Bolt Distance from Axis",
                format!("c = {}", fmt(c0)),
                m.to(c0 / 2.0, rh * 0.75) + Vec2::new(0.0, -10.0),
                " mm",
                c0,
            ));
        }
    }
    p.text(
        Pos2::new(area.left() + 4.0, area.top() + 4.0),
        egui::Align2::LEFT_TOP,
        format!("L = {} mm", fmt(h.length)),
        egui::FontId::proportional(12.0),
        ink.line,
    );
    Ok(dims)
}

fn brake(d: &PartDialog, c: Calc, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    let b = brake_of(c, d);
    let r = b.diameter / 2.0;
    if !(r.is_finite() && r > 0.0) {
        return Err("the diameter must be positive".into());
    }
    let st = Stroke::new(1.2, ink.line);
    let shoe = Stroke::new(4.0, ink.hot);
    let mut dims = Vec::new();
    let od = |at: Pos2| {
        dim(
            "Outside Diameter",
            format!("Ø{}", fmt(b.diameter)),
            at,
            " mm",
            b.diameter,
        )
    };
    match b.kind {
        BrakeKind::Drum => {
            let l = b.lever;
            let m = Map::new(area, [-r * 1.6, -r * 1.3], [r * 1.6, l.max(r) * 1.05], 22.0);
            p.circle(m.to(0.0, 0.0), (r * m.s) as f32, ink.part, st);
            p.circle_filled(m.to(0.0, 0.0), 2.5, ink.line);
            let half = (b.angle / 2.0).to_radians().min(1.4);
            for s in [-1.0f64, 1.0] {
                if s > 0.0 && !b.two_shoes {
                    continue;
                }
                let pts: Vec<Pos2> = (0..=12)
                    .map(|k| {
                        let a = std::f64::consts::PI * (if s < 0.0 { 1.0 } else { 0.0 }) - half
                            + 2.0 * half * k as f64 / 12.0;
                        m.to(r * 1.04 * a.cos(), r * 1.04 * a.sin())
                    })
                    .collect();
                p.add(egui::Shape::line(pts, shoe));
                // The lever: pivot below, force at the top.
                let x = s * r * 1.25;
                p.line_segment(
                    [m.to(x, -r * 1.1), m.to(x, l - r * 1.1)],
                    Stroke::new(2.0, ink.line),
                );
                p.circle_filled(m.to(x, -r * 1.1), 3.5, ink.line);
                arrow(
                    p,
                    m.to(x + s * r * 0.35, l - r * 1.1),
                    m.to(x, l - r * 1.1),
                    ink.load,
                );
            }
            dims.push(od(m.to(0.0, -r) + Vec2::new(0.0, -12.0)));
            dims.push(dim(
                "Lever Length",
                format!("L = {}", fmt(l)),
                m.to(-r * 1.25, (l - r * 1.1) / 2.0 - r * 0.55) + Vec2::new(-26.0, 0.0),
                " mm",
                l,
            ));
            dims.push(dim(
                "Shoe Arm",
                format!("b = {}", fmt(b.shoe_arm)),
                m.to(-r * 1.25, -r * 0.4) + Vec2::new(-26.0, 0.0),
                " mm",
                b.shoe_arm,
            ));
        }
        BrakeKind::Disc => {
            let m = Map::new(area, [-r * 1.15, -r * 1.15], [r * 1.15, r * 1.15], 20.0);
            p.circle(m.to(0.0, 0.0), (r * m.s) as f32, ink.part, st);
            p.circle(
                m.to(0.0, 0.0),
                (b.inside / 2.0 * m.s) as f32,
                Color32::TRANSPARENT,
                Stroke::new(1.0, ink.faint),
            );
            let half = (b.angle / 2.0).to_radians();
            let ri = (r - b.width).max(b.inside / 2.0);
            let ring = |rad: f64| -> Vec<Pos2> {
                (0..=12)
                    .map(|k| {
                        let a = std::f64::consts::FRAC_PI_2 - half + 2.0 * half * k as f64 / 12.0;
                        m.to(rad * a.cos(), rad * a.sin())
                    })
                    .collect()
            };
            let mut pad = ring(r * 0.98);
            pad.extend(ring(ri).into_iter().rev());
            p.add(egui::Shape::closed_line(pad, Stroke::new(2.0, ink.hot)));
            dims.push(od(m.to(0.0, -r) + Vec2::new(0.0, 12.0)));
            dims.push(dim(
                "Inside Diameter",
                format!("Ø{}", fmt(b.inside)),
                m.to(0.0, 0.0),
                " mm",
                b.inside,
            ));
            dims.push(dim(
                "Length by Angle",
                format!("{}°", fmt(b.angle)),
                m.to(0.0, r * 0.98) + Vec2::new(0.0, -12.0),
                "°",
                b.angle,
            ));
        }
        BrakeKind::Cone => {
            let a = b.cone_angle.to_radians();
            let w = b.width;
            let (r1, r0) = (r, r - w * a.sin());
            let len = w * a.cos();
            let m = Map::new(area, [-len * 1.6, -r * 1.15], [len * 1.8, r * 1.15], 22.0);
            for s in [-1.0, 1.0] {
                p.line_segment([m.to(0.0, s * r1), m.to(len, s * r0)], shoe);
                p.line_segment([m.to(-len * 0.4, s * r1), m.to(0.0, s * r1)], st);
            }
            p.line_segment(
                [m.to(-len * 1.5, 0.0), m.to(len * 1.7, 0.0)],
                Stroke::new(1.0, ink.faint),
            );
            arrow(
                p,
                m.to(len * 1.7, r * 0.2),
                m.to(len * 1.1, r * 0.2),
                ink.load,
            );
            dims.push(od(m.to(-len * 0.2, r1) + Vec2::new(0.0, -12.0)));
            dims.push(dim(
                "Width",
                format!("b = {}", fmt(w)),
                m.to(len / 2.0, -r0) + Vec2::new(0.0, 14.0),
                " mm",
                w,
            ));
            dims.push(dim(
                "Cone Half Angle",
                format!("α = {}°", fmt(b.cone_angle)),
                m.to(len, 0.0) + Vec2::new(10.0, -12.0),
                "°",
                b.cone_angle,
            ));
        }
        BrakeKind::Band => {
            let la = b.band_a;
            let m = Map::new(area, [-r * 1.3, -r * 1.7], [la.max(r) * 1.1, r * 1.3], 22.0);
            p.circle(m.to(0.0, 0.0), (r * m.s) as f32, ink.part, st);
            p.circle_filled(m.to(0.0, 0.0), 2.5, ink.line);
            // The lever runs along y = -1.5r from its pivot below the drum.
            let y = -r * 1.5;
            let pivot = 0.0;
            p.line_segment([m.to(-r * 0.2, y), m.to(la, y)], Stroke::new(2.5, ink.line));
            p.circle_filled(m.to(pivot, y), 4.0, ink.line);
            arrow(p, m.to(la, y + r * 0.5), m.to(la, y), ink.load);
            // The band: wrapped θ about the drum, both ends down to the lever.
            let theta = b.angle.to_radians();
            let start = -std::f64::consts::FRAC_PI_2 - (theta - std::f64::consts::PI) / 2.0;
            let pts: Vec<Pos2> = (0..=36)
                .map(|k| {
                    let t = start - theta * k as f64 / 36.0 + 2.0 * std::f64::consts::PI;
                    m.to(r * 1.03 * t.cos(), r * 1.03 * t.sin())
                })
                .collect();
            if let (Some(a), Some(z)) = (pts.first().copied(), pts.last().copied()) {
                p.add(egui::Shape::line(pts, shoe));
                let b1 = b.band_b1;
                let b2 = if matches!(b.scheme, BandScheme::Differential) {
                    -b.band_b2
                } else {
                    b.band_b2
                };
                p.line_segment([a, m.to(b1, y)], Stroke::new(2.0, ink.hot));
                let end = if matches!(b.scheme, BandScheme::Differential | BandScheme::Summing) {
                    m.to(b2, y)
                } else {
                    m.to(-r * 0.2, y)
                };
                p.line_segment([z, end], Stroke::new(2.0, ink.hot));
            }
            dims.push(od(m.to(0.0, r) + Vec2::new(0.0, -14.0)));
            dims.push(dim(
                "Lever Length a",
                format!("a = {}", fmt(la)),
                m.to(la / 2.0, y) + Vec2::new(0.0, 14.0),
                " mm",
                la,
            ));
            dims.push(dim(
                "Arm b1",
                format!("b1 = {}", fmt(b.band_b1)),
                m.to(b.band_b1 / 2.0, y) + Vec2::new(0.0, -14.0),
                " mm",
                b.band_b1,
            ));
            dims.push(dim(
                "Wrap Angle",
                format!("θ = {}°", fmt(b.angle)),
                m.to(0.0, 0.0) + Vec2::new(0.0, 14.0),
                "°",
                b.angle,
            ));
        }
    }
    Ok(dims)
}

/// A bearing's half section with its loads.
fn bearing(d: &PartDialog, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    let fr = d.num(0, "Radial Load (N)").unwrap_or(2000.0);
    let fa = d.num(0, "Axial Load (N)").unwrap_or(0.0);
    let m = Map::new(area, [-60.0, -40.0], [60.0, 50.0], 20.0);
    let st = Stroke::new(1.2, ink.line);
    for (y0, y1) in [(10.0, 18.0), (32.0, 40.0)] {
        p.rect_filled(
            Rect::from_two_pos(m.to(-14.0, y0), m.to(14.0, y1)),
            0.0,
            ink.part,
        );
        p.rect_stroke(
            Rect::from_two_pos(m.to(-14.0, y0), m.to(14.0, y1)),
            0.0,
            st,
            egui::StrokeKind::Middle,
        );
    }
    p.circle(
        m.to(0.0, 25.0),
        (7.0 * m.s) as f32,
        ink.hot.gamma_multiply(0.4),
        Stroke::new(1.5, ink.hot),
    );
    p.line_segment(
        [m.to(-58.0, 0.0), m.to(58.0, 0.0)],
        Stroke::new(1.0, ink.faint),
    );
    arrow(p, m.to(0.0, -30.0), m.to(0.0, -2.0), ink.load);
    if fa > 0.0 {
        arrow(p, m.to(-50.0, 4.0), m.to(-18.0, 4.0), ink.load);
    }
    Ok(vec![
        dim(
            "Radial Load (N)",
            format!("Fr = {} N", fmt(fr)),
            m.to(0.0, -30.0) + Vec2::new(0.0, 10.0),
            " N",
            fr,
        ),
        dim(
            "Axial Load (N)",
            format!("Fa = {} N", fmt(fa)),
            m.to(-40.0, 4.0) + Vec2::new(0.0, -12.0),
            " N",
            fa,
        ),
    ])
}
