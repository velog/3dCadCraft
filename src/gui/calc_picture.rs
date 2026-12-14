//! The calculators' pictures (spec 6.2-calculators): each joint drawn to
//! scale from the panel's values, its sizes clickable to type them in
//! place (the shared dimension boxes of the cam picture). Nothing is built
//! in the model.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};

use super::calc_window::{
    Calc, butt_of, cone_of, fillet_of, fit_codes, plug_of, press_of, screw_of, spot_of, which_of,
};
use super::cam_picture::{Dim, HEIGHT, Map, circle, dims_ui, error_text, fmt};
use super::part_planned::PartDialog;
use crate::design::weld::{ButtDesign, Lines, PlugDesign};

/// The colours of a picture.
#[derive(Clone, Copy)]
struct Ink {
    line: Color32,
    faint: Color32,
    part: Color32,
    weld: Color32,
    weld_fill: Color32,
    load: Color32,
}

fn rect(p: &egui::Painter, m: &Map, lo: [f64; 2], hi: [f64; 2], fill: Color32, st: Stroke) {
    let r = Rect::from_two_pos(m.to(lo[0], lo[1]), m.to(hi[0], hi[1]));
    p.rect_filled(r, 0.0, fill);
    p.rect_stroke(r, 0.0, st, egui::StrokeKind::Middle);
}

fn poly(p: &egui::Painter, m: &Map, pts: &[[f64; 2]], fill: Color32, st: Stroke) {
    let pts: Vec<Pos2> = pts.iter().map(|q| m.to(q[0], q[1])).collect();
    p.add(egui::Shape::convex_polygon(pts, fill, st));
}

fn arrow(p: &egui::Painter, from: Pos2, to: Pos2, c: Color32) {
    p.arrow(from, to - from, Stroke::new(1.6, c));
}

fn dim(label: &str, text: String, at: Pos2, unit: &'static str, value: f64) -> Dim {
    (label.to_owned(), text, at, unit, value)
}

/// Draws the picture of a calculator panel `d` (nothing for another command).
pub(super) fn picture(d: &mut PartDialog, ui: &mut egui::Ui) {
    let Some(c) = which_of(d) else {
        return;
    };
    let width = ui.available_width().max(260.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    let painter = ui.painter_at(r);
    painter.rect_filled(r, 4.0, ui.visuals().extreme_bg_color);
    let line = ui.visuals().text_color();
    let ink = Ink {
        line,
        faint: line.gamma_multiply(0.45),
        part: line.gamma_multiply(0.12),
        weld: Color32::from_rgb(230, 170, 60),
        weld_fill: Color32::from_rgba_unmultiplied(230, 170, 60, 110),
        load: super::theme::tokens().accent,
    };
    let area = r.shrink2(Vec2::new(10.0, 12.0));
    let drawn = match c {
        Calc::Butt => butt(d, &painter, area, ink),
        Calc::FilletPlane | Calc::FilletSpatial => fillet(d, c, &painter, area, ink),
        Calc::Plug => plug(d, &painter, area, ink),
        Calc::Spot => spot(d, &painter, area, ink),
        Calc::PressFit => press(d, &painter, area, ink),
        Calc::Cone => cone(d, &painter, area, ink),
        Calc::Screw => screw(d, &painter, area, ink),
        Calc::Fits => fits(d, &painter, area, ink),
        c => super::mech_picture::draw(
            d,
            c,
            &painter,
            area,
            super::mech_picture::Ink {
                line: ink.line,
                faint: ink.faint,
                part: ink.part,
                hot: ink.weld,
                load: ink.load,
            },
        ),
    };
    match drawn {
        Ok(dims) => dims_ui(d, ui, &painter, dims),
        Err(e) => {
            error_text(
                &painter,
                r,
                &format!("The joint cannot be drawn: {e}"),
                super::theme::tokens().error,
            );
            dims_ui(d, ui, &painter, Vec::new());
        }
    }
}

type Drawn = Result<Vec<Dim>, String>;

/// Plates from above (the weld square or oblique) or a tube's section.
fn butt(d: &PartDialog, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    let w = butt_of(d);
    w.validate()?;
    let st = Stroke::new(1.0, ink.faint);
    let wst = Stroke::new(1.5, ink.weld);
    let mut dims = Vec::new();
    if w.design == ButtDesign::Tube {
        let r = w.tube_d / 2.0;
        let m = Map::new(area, [-r, -r], [r, r], 30.0);
        p.circle(m.to(0.0, 0.0), (r * m.s) as f32, ink.weld_fill, wst);
        p.circle(
            m.to(0.0, 0.0),
            ((r - w.tube_t) * m.s) as f32,
            Color32::TRANSPARENT,
            wst,
        );
        p.circle_filled(m.to(0.0, 0.0), 2.0, ink.line);
        dims.push(dim(
            "Tube Diameter",
            format!("Ø{}", fmt(w.tube_d)),
            m.to(0.0, r) + Vec2::new(0.0, -12.0),
            " mm",
            w.tube_d,
        ));
        dims.push(dim(
            "Tube Wall",
            format!("t = {}", fmt(w.tube_t)),
            m.to(r - w.tube_t / 2.0, 0.0) + Vec2::new(34.0, 0.0),
            " mm",
            w.tube_t,
        ));
        return Ok(dims);
    }
    let b = w.width;
    let theta = if w.design == ButtDesign::Oblique {
        w.angle.to_radians()
    } else {
        std::f64::consts::FRAC_PI_2
    };
    // The plates along x, b wide in y; the weld through (0, 0) at θ to x.
    let run = b / theta.tan();
    let len = 1.2 * b + run.abs();
    let m = Map::new(
        area,
        [-len, -b / 2.0 - 0.15 * b],
        [len, b / 2.0 + 0.2 * b],
        26.0,
    );
    let (x0, x1) = (-run / 2.0, run / 2.0);
    poly(
        p,
        &m,
        &[
            [-len, -b / 2.0],
            [x0, -b / 2.0],
            [x1, b / 2.0],
            [-len, b / 2.0],
        ],
        ink.part,
        st,
    );
    poly(
        p,
        &m,
        &[
            [x0, -b / 2.0],
            [len, -b / 2.0],
            [len, b / 2.0],
            [x1, b / 2.0],
        ],
        ink.part,
        st,
    );
    p.line_segment(
        [m.to(x0, -b / 2.0), m.to(x1, b / 2.0)],
        Stroke::new(4.0, ink.weld),
    );
    // The force along the axis.
    if w.force.abs() > 0.0 {
        let s = w.force.signum() as f32;
        let a = m.to(len, 0.0);
        arrow(p, a, a + Vec2::new(s * 28.0, 0.0), ink.load);
        let a = m.to(-len, 0.0);
        arrow(p, a, a + Vec2::new(-s * 28.0, 0.0), ink.load);
    }
    let lx = m.to(-len, 0.0).x + 6.0;
    p.line_segment(
        [
            m.to(-len, -b / 2.0) + Vec2::new(14.0, 0.0),
            m.to(-len, b / 2.0) + Vec2::new(14.0, 0.0),
        ],
        Stroke::new(0.8, ink.faint),
    );
    dims.push(dim(
        "Plate Width",
        format!("b = {}", fmt(b)),
        Pos2::new(lx + 40.0, m.to(0.0, b / 4.0).y),
        " mm",
        b,
    ));
    dims.push(dim(
        "Weld Thickness",
        format!("s = {}", fmt(w.thickness)),
        m.to(0.0, -b / 2.0) + Vec2::new(0.0, 14.0),
        " mm",
        w.thickness,
    ));
    if w.design == ButtDesign::Oblique {
        dims.push(dim(
            "Weld Angle",
            format!("θ = {}°", fmt(w.angle)),
            m.to(x1, b / 2.0) + Vec2::new(26.0, -12.0),
            "°",
            w.angle,
        ));
    }
    Ok(dims)
}

/// The weld group seen square to the joint: its lines as thick strokes,
/// the centroid and the force at its arm.
fn fillet(d: &PartDialog, c: Calc, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    let w = fillet_of(d, c == Calc::FilletSpatial);
    w.validate()?;
    let props = w.properties();
    let cen = props.centroid;
    let lines = w.lines();
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    let mut grow = |x: f64, y: f64| {
        lo = [lo[0].min(x), lo[1].min(y)];
        hi = [hi[0].max(x), hi[1].max(y)];
    };
    match &lines {
        Lines::Segments(s) => {
            for q in s {
                grow(q[0], q[1]);
                grow(q[2], q[3]);
            }
        }
        Lines::Circle(r) => {
            grow(-r, -r);
            grow(*r, *r);
        }
    }
    let force_x = cen[0] + w.arm;
    if w.force != 0.0 {
        grow(force_x, cen[1]);
    }
    let pad = 0.15 * (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1.0);
    let m = Map::new(
        area,
        [lo[0] - pad, lo[1] - pad],
        [hi[0] + pad, hi[1] + pad],
        24.0,
    );
    let thick = ((w.throat * std::f64::consts::SQRT_2 * m.s) as f32).clamp(3.0, 14.0);
    let wst = Stroke::new(thick, ink.weld_fill);
    match &lines {
        Lines::Segments(s) => {
            for q in s {
                p.line_segment([m.to(q[0], q[1]), m.to(q[2], q[3])], wst);
                p.line_segment(
                    [m.to(q[0], q[1]), m.to(q[2], q[3])],
                    Stroke::new(1.2, ink.weld),
                );
            }
        }
        Lines::Circle(r) => {
            p.circle_stroke(m.to(0.0, 0.0), (r * m.s) as f32, wst);
            circle(p, &m, [0.0, 0.0], *r, Stroke::new(1.2, ink.weld));
        }
    }
    let cp = m.to(cen[0], cen[1]);
    p.circle_stroke(cp, 4.0, Stroke::new(1.0, ink.line));
    p.line_segment(
        [cp - Vec2::X * 6.0, cp + Vec2::X * 6.0],
        Stroke::new(1.0, ink.line),
    );
    p.line_segment(
        [cp - Vec2::Y * 6.0, cp + Vec2::Y * 6.0],
        Stroke::new(1.0, ink.line),
    );
    let mut dims = Vec::new();
    if w.force != 0.0 {
        let a = m.to(force_x, cen[1]);
        let s = if w.force > 0.0 { -1.0 } else { 1.0 };
        arrow(p, a + Vec2::new(0.0, s * 34.0), a, ink.load);
        p.line_segment([cp, a], Stroke::new(0.8, ink.faint));
        dims.push(dim(
            "Force Arm",
            format!("e = {}", fmt(w.arm)),
            // Under the force's point, clear of the welds between it and the centroid.
            Pos2::new(a.x, cp.y + 14.0),
            " mm",
            w.arm,
        ));
    }
    use crate::design::weld::Group;
    if w.group == Group::Circle {
        dims.push(dim(
            "Weld Diameter",
            format!("Ø{}", fmt(w.diameter)),
            m.to(0.0, w.diameter / 2.0) + Vec2::new(0.0, -14.0),
            " mm",
            w.diameter,
        ));
    } else {
        if !matches!(w.group, Group::Single) {
            dims.push(dim(
                "Weld Width",
                format!("b = {}", fmt(w.width)),
                Pos2::new(
                    m.to((lo[0] + hi[0]) / 2.0, 0.0).x,
                    m.to(0.0, lo[1]).y + 14.0,
                ),
                " mm",
                w.width,
            ));
        }
        if w.group != Group::Horizontal {
            dims.push(dim(
                "Weld Height",
                format!("h = {}", fmt(w.height)),
                Pos2::new(
                    m.to(lo[0], 0.0).x - 30.0,
                    m.to(0.0, (lo[1] + hi[1]) / 2.0).y,
                ),
                " mm",
                w.height,
            ));
        }
    }
    dims.push(dim(
        "Weld Throat",
        format!("a = {}", fmt(w.throat)),
        Pos2::new(area.right() - 40.0, area.top() + 10.0),
        " mm",
        w.throat,
    ));
    Ok(dims)
}

/// The upper plate from above with its plugs or slots in a row.
fn plug(d: &PartDialog, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    let w = plug_of(d);
    if !(w.count >= 1.0 && w.diameter > 0.0) {
        return Err("the count and the diameter must be positive".into());
    }
    let n = w.count.round().min(12.0) as usize;
    let dd = w.diameter;
    let l = if w.design == PlugDesign::Groove {
        w.length.max(dd)
    } else {
        dd
    };
    let gap = 1.5 * dd;
    let total = n as f64 * l + (n as f64 - 1.0) * gap;
    let h = 3.0 * dd;
    let m = Map::new(
        area,
        [-gap, -h / 2.0 - dd],
        [total + gap, h / 2.0 + dd],
        24.0,
    );
    rect(
        p,
        &m,
        [-gap, -h / 2.0],
        [total + gap, h / 2.0],
        ink.part,
        Stroke::new(1.0, ink.faint),
    );
    for k in 0..n {
        let x0 = k as f64 * (l + gap);
        let a = m.to(x0 + dd / 2.0, 0.0);
        let b = m.to(x0 + l - dd / 2.0, 0.0);
        let r = (dd / 2.0 * m.s) as f32;
        p.line_segment([a, b], Stroke::new(2.0 * r, ink.weld_fill));
        p.circle_filled(a, r, ink.weld_fill);
        p.circle_filled(b, r, ink.weld_fill);
        p.circle_stroke(a, r, Stroke::new(1.2, ink.weld));
        p.circle_stroke(b, r, Stroke::new(1.2, ink.weld));
    }
    let mut dims = vec![dim(
        "Weld Diameter",
        format!("d = {}", fmt(dd)),
        m.to(dd / 2.0, -h / 2.0) + Vec2::new(0.0, 14.0),
        " mm",
        dd,
    )];
    if w.design == PlugDesign::Groove {
        dims.push(dim(
            "Groove Length",
            format!("l = {}", fmt(w.length)),
            m.to(l / 2.0, h / 2.0) + Vec2::new(0.0, -14.0),
            " mm",
            w.length,
        ));
    }
    dims.push(dim(
        "Number of Welds",
        format!("n = {}", fmt(w.count)),
        m.to(total, h / 2.0) + Vec2::new(0.0, -14.0),
        "",
        w.count,
    ));
    Ok(dims)
}

/// The lap seen from above: two sheets overlapping by three spot
/// diameters, the spots in a row along the lap, three diameters apart (a
/// section through sheets a millimetre or two thick reads as a line).
fn spot(d: &PartDialog, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    let w = spot_of(d);
    if !(w.count >= 1.0 && w.diameter > 0.0 && w.thickness > 0.0) {
        return Err("the count, diameter and sheet thickness must be positive".into());
    }
    let n = w.count.round().min(12.0) as usize;
    let (dd, s) = (w.diameter, w.thickness);
    let pitch = 3.0 * dd;
    let width = n as f64 * pitch;
    let lap = 3.0 * dd;
    let m = Map::new(area, [-2.0 * lap, -dd], [3.0 * lap, width + dd], 28.0);
    let st = Stroke::new(1.0, ink.faint);
    rect(p, &m, [-2.0 * lap, 0.0], [lap, width], ink.part, st);
    let top = Rect::from_two_pos(m.to(0.0, 0.0), m.to(3.0 * lap, width));
    p.rect_filled(top, 0.0, ink.part.gamma_multiply(0.6));
    p.rect_stroke(
        top,
        0.0,
        Stroke::new(1.2, ink.line),
        egui::StrokeKind::Middle,
    );
    let r = (dd / 2.0 * m.s) as f32;
    for k in 0..n {
        let c = m.to(lap / 2.0, (k as f64 + 0.5) * pitch);
        p.circle_filled(c, r, ink.weld_fill);
        p.circle_stroke(c, r, Stroke::new(1.2, ink.weld));
    }
    if w.force.abs() > 0.0 {
        let a = m.to(3.0 * lap, width / 2.0);
        arrow(p, a, a + Vec2::new(26.0, 0.0), ink.load);
        let a = m.to(-2.0 * lap, width / 2.0);
        arrow(p, a, a + Vec2::new(-26.0, 0.0), ink.load);
    }
    Ok(vec![
        dim(
            "Spot Diameter",
            format!("d = {}", fmt(dd)),
            m.to(lap / 2.0, 0.0) + Vec2::new(0.0, 14.0),
            " mm",
            dd,
        ),
        dim(
            "Sheet Thickness",
            format!("s = {}", fmt(s)),
            m.to(-lap, width / 2.0),
            " mm",
            s,
        ),
        dim(
            "Number of Spots",
            format!("n = {}", fmt(w.count)),
            m.to(lap / 2.0, width) + Vec2::new(0.0, -14.0),
            "",
            w.count,
        ),
    ])
}

/// The joint's half section: the hub round the shaft (and its bore).
fn press(d: &PartDialog, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    let f = press_of(d);
    f.validate()?;
    let (r, rh, ri, l) = (f.d / 2.0, f.dh / 2.0, f.di / 2.0, f.length);
    let over = 0.6 * l;
    let m = Map::new(area, [-over, -rh], [l + over, rh], 26.0);
    let st = Stroke::new(1.0, ink.faint);
    for s in [1.0, -1.0] {
        rect(p, &m, [0.0, s * r], [l, s * rh], ink.part, st);
    }
    rect(
        p,
        &m,
        [-over, -r],
        [l + over, r],
        ink.part.gamma_multiply(1.7),
        st,
    );
    if ri > 0.0 {
        rect(
            p,
            &m,
            [-over, -ri],
            [l + over, ri],
            Color32::TRANSPARENT,
            st,
        );
    }
    // The interference: the contact lines in the weld colour.
    for s in [1.0, -1.0] {
        p.line_segment(
            [m.to(0.0, s * r), m.to(l, s * r)],
            Stroke::new(2.4, ink.weld),
        );
    }
    p.line_segment(
        [m.to(-over, 0.0), m.to(l + over, 0.0)],
        Stroke::new(0.6, ink.faint),
    );
    let mut dims = vec![
        dim(
            "Shaft Diameter",
            format!("Ø{}", fmt(f.d)),
            m.to(-over / 2.0, r / 2.0),
            " mm",
            f.d,
        ),
        dim(
            "Hub Outer Diameter",
            format!("Ø{}", fmt(f.dh)),
            m.to(l / 2.0, (r + rh) / 2.0),
            " mm",
            f.dh,
        ),
        dim(
            "Joint Length",
            format!("l = {}", fmt(l)),
            m.to(l / 2.0, -rh) + Vec2::new(0.0, 12.0),
            " mm",
            l,
        ),
    ];
    if ri > 0.0 || f.di == 0.0 {
        dims.push(dim(
            "Shaft Bore Diameter",
            if ri > 0.0 {
                format!("Ø{}", fmt(f.di))
            } else {
                "bore 0".into()
            },
            m.to(l + over / 2.0, -r / 2.0),
            " mm",
            f.di,
        ));
    }
    Ok(dims)
}

/// The cone in section with the hub on it.
fn cone(d: &PartDialog, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    let c = cone_of(d);
    let r = c.calculate()?;
    let (big, small, l, rh) = (c.d_large / 2.0, r.d_small / 2.0, c.length, c.dh / 2.0);
    let over = 0.5 * l;
    let m = Map::new(area, [-over, -rh], [l + over, rh], 26.0);
    let st = Stroke::new(1.0, ink.faint);
    for s in [1.0, -1.0] {
        poly(
            p,
            &m,
            &[[0.0, s * big], [l, s * small], [l, s * rh], [0.0, s * rh]],
            ink.part,
            st,
        );
    }
    poly(
        p,
        &m,
        &[
            [-over, -big],
            [0.0, -big],
            [l, -small],
            [l + over, -small],
            [l + over, small],
            [l, small],
            [0.0, big],
            [-over, big],
        ],
        Color32::TRANSPARENT,
        st,
    );
    for s in [1.0, -1.0] {
        p.line_segment(
            [m.to(0.0, s * big), m.to(l, s * small)],
            Stroke::new(2.4, ink.weld),
        );
    }
    if c.axial > 0.0 {
        let a = m.to(l + over, 0.0);
        arrow(p, a + Vec2::new(30.0, 0.0), a, ink.load);
    }
    let mut dims = vec![
        dim(
            "Major Diameter",
            format!("Ø{}", fmt(c.d_large)),
            m.to(-over / 2.0, big / 2.0),
            " mm",
            c.d_large,
        ),
        dim(
            "Joint Length",
            format!("l = {}", fmt(l)),
            m.to(l / 2.0, -rh) + Vec2::new(0.0, 12.0),
            " mm",
            l,
        ),
        dim(
            "Hub Outer Diameter",
            format!("Ø{}", fmt(c.dh)),
            m.to(l / 2.0, (big + rh) / 2.0),
            " mm",
            c.dh,
        ),
    ];
    if d.index(0, "Design") == 1 {
        dims.push(dim(
            "Half Angle",
            format!("α/2 = {}°", fmt(c.half_angle)),
            m.to(l / 2.0, 0.0),
            "°",
            c.half_angle,
        ));
    } else {
        dims.push(dim(
            "Taper Ratio 1 :",
            format!("1:{}", fmt(c.taper)),
            m.to(l / 2.0, 0.0),
            "",
            c.taper,
        ));
    }
    Ok(dims)
}

/// The screw from the side with its thread and the nut.
fn screw(d: &PartDialog, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    let s = screw_of(d);
    let r = s.calculate()?;
    let shown = if s.compression && s.length > 0.0 {
        s.length.min(12.0 * s.d).max(3.0 * s.nut)
    } else {
        3.0 * s.nut.max(s.d)
    };
    let (ro, ri) = (s.d / 2.0, r.d3 / 2.0);
    let m = Map::new(area, [0.0, -1.6 * s.d], [shown, 1.6 * s.d], 26.0);
    let st = Stroke::new(1.0, ink.faint);
    rect(
        p,
        &m,
        [0.0, -ri],
        [shown, ri],
        ink.part.gamma_multiply(1.7),
        st,
    );
    let mut pts = Vec::new();
    let mut x = 0.0;
    while x <= shown {
        pts.push(m.to(x, ro));
        pts.push(m.to((x + s.pitch / 2.0).min(shown), ri));
        x += s.pitch;
    }
    if pts.len() < 400 {
        p.add(egui::Shape::line(pts.clone(), Stroke::new(1.0, ink.line)));
        let mirrored: Vec<Pos2> = pts
            .iter()
            .map(|q| Pos2::new(q.x, 2.0 * m.to(0.0, 0.0).y - q.y))
            .collect();
        p.add(egui::Shape::line(mirrored, Stroke::new(1.0, ink.line)));
    }
    let nx = shown / 2.0 - s.nut / 2.0;
    rect(
        p,
        &m,
        [nx, ri],
        [nx + s.nut, 1.4 * s.d],
        ink.weld_fill,
        Stroke::new(1.2, ink.weld),
    );
    rect(
        p,
        &m,
        [nx, -1.4 * s.d],
        [nx + s.nut, -ri],
        ink.weld_fill,
        Stroke::new(1.2, ink.weld),
    );
    if s.force != 0.0 {
        let a = m.to(shown, 0.0);
        arrow(p, a + Vec2::new(28.0, 0.0), a, ink.load);
    }
    let mut dims = vec![
        dim(
            "Thread Diameter",
            format!("Ø{}", fmt(s.d)),
            m.to(shown * 0.15, ro) + Vec2::new(0.0, -14.0),
            " mm",
            s.d,
        ),
        dim(
            "Pitch",
            format!("P = {}", fmt(s.pitch)),
            m.to(shown * 0.15, -ro) + Vec2::new(0.0, 14.0),
            " mm",
            s.pitch,
        ),
        dim(
            "Nut Height",
            format!("H = {}", fmt(s.nut)),
            m.to(nx + s.nut / 2.0, 1.4 * s.d) + Vec2::new(0.0, -12.0),
            " mm",
            s.nut,
        ),
    ];
    if s.compression {
        dims.push(dim(
            "Maximum Length",
            format!("L = {}", fmt(s.length)),
            m.to(shown * 0.85, -1.4 * s.d),
            " mm",
            s.length,
        ));
    }
    Ok(dims)
}

/// The tolerance zones of hole and shaft about the zero line, in µm.
fn fits(d: &PartDialog, p: &egui::Painter, area: Rect, ink: Ink) -> Drawn {
    let size = d.num(0, "Basic Size").unwrap_or(50.0);
    let (h, s) = fit_codes(d);
    let f = crate::design::limits_fits::fit(size, h, s)?;
    let um = |v: f64| v * 1000.0;
    let lo = um(f.hole.1.min(f.shaft.1)).min(0.0);
    let hi = um(f.hole.0.max(f.shaft.0)).max(0.0);
    let span = (hi - lo).max(1.0);
    // Deviations are microns and the zones' widths mean nothing: the two
    // axes have scales of their own (x in tenths of the picture's width).
    let inner = area.shrink2(Vec2::new(24.0, 28.0));
    let (y0, y1) = (lo - 0.15 * span, hi + 0.15 * span);
    let to = |x: f64, y: f64| {
        Pos2::new(
            inner.left() + (x / 10.0) as f32 * inner.width(),
            inner.bottom() - ((y - y0) / (y1 - y0)) as f32 * inner.height(),
        )
    };
    let small = egui::FontId::proportional(11.0);
    let grey = ink.faint.gamma_multiply(2.0);
    // Zero line = the basic size.
    p.line_segment([to(0.0, 0.0), to(10.0, 0.0)], Stroke::new(1.2, ink.line));
    let zone = |x0: f64, x1: f64, (u, l): (f64, f64), fill: Color32, line: Color32, name: &str| {
        let r = Rect::from_two_pos(to(x0, um(u)), to(x1, um(l)));
        let r = if r.height() < 3.0 {
            r.expand2(Vec2::new(0.0, 1.5))
        } else {
            r
        };
        p.rect_filled(r, 0.0, fill);
        p.rect_stroke(r, 0.0, Stroke::new(1.2, line), egui::StrokeKind::Middle);
        // The class above or below its zone, away from the zero line.
        let above = (u + l) / 2.0 >= 0.0;
        let (at, align) = if above {
            (
                r.center_top() - Vec2::new(0.0, 4.0),
                egui::Align2::CENTER_BOTTOM,
            )
        } else {
            (
                r.center_bottom() + Vec2::new(0.0, 4.0),
                egui::Align2::CENTER_TOP,
            )
        };
        p.text(at, align, name, egui::FontId::proportional(13.0), ink.line);
        for (v, at) in [(u, r.right_top()), (l, r.right_bottom())] {
            p.text(
                at + Vec2::new(4.0, 0.0),
                egui::Align2::LEFT_CENTER,
                super::calc_window::signed_microns(v),
                small.clone(),
                grey,
            );
        }
    };
    zone(2.0, 4.0, f.hole, ink.weld_fill, ink.weld, h);
    zone(
        6.0,
        8.0,
        f.shaft,
        ink.load.gamma_multiply(0.35),
        ink.load,
        s,
    );
    p.text(
        to(0.0, 0.0) + Vec2::new(0.0, -3.0),
        egui::Align2::LEFT_BOTTOM,
        "0",
        small.clone(),
        grey,
    );
    p.text(
        Pos2::new(area.left() + 4.0, area.top() + 4.0),
        egui::Align2::LEFT_TOP,
        "µm",
        small,
        grey,
    );
    Ok(vec![dim(
        "Basic Size",
        format!("Ø{}", fmt(size)),
        to(10.0, 0.0) + Vec2::new(-22.0, 10.0),
        " mm",
        size,
    )])
}
