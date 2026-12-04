//! The neutral B-rep of the Inventor reader (`mitcad_asm::brep`) as STEP AP214 entities.
//!
//! Lines, ellipses, B-splines, planes, cones / cylinders, spheres, tori and B-spline surfaces
//! map one to one; extrusion and revolution surfaces and offsets become their STEP surfaces;
//! helices and curves known by points become B-splines; ruled surfaces between two curves become
//! B-spline surfaces of degree 1 across. A face whose geometry cannot be written is left out,
//! and its body comes in as a surface body: every such case is a note, never an error.

use std::fmt::Write as _;

use mitcad_asm::brep::{self as nb, Body, Curve, Surface};

type P3 = [f64; 3];

/// A STEP real: always with a decimal point (`1.E-07`, never `1e-7`).
pub(super) fn real(x: f64) -> String {
    if !x.is_finite() {
        return "0.".into();
    }
    let s = format!("{x:?}");
    match s.split_once('e') {
        Some((m, e)) => {
            let m = if m.contains('.') {
                m.to_owned()
            } else {
                format!("{m}.")
            };
            format!("{m}E{e}")
        }
        None if s.contains('.') => s,
        None => format!("{s}."),
    }
}

fn reals(v: &[f64]) -> String {
    v.iter().map(|x| real(*x)).collect::<Vec<_>>().join(",")
}

fn ints(v: &[usize]) -> String {
    v.iter()
        .map(|x| x.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn norm(a: P3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn finite(p: P3) -> bool {
    p.iter().all(|c| c.is_finite())
}

/// The entity writer of one exchange structure: `#n=...;` lines.
pub(super) struct Writer {
    pub text: String,
    n: usize,
}

impl Writer {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            n: 0,
        }
    }

    /// Appends an entity; its id.
    pub fn add(&mut self, e: impl AsRef<str>) -> usize {
        self.n += 1;
        let _ = writeln!(self.text, "#{}={};", self.n, e.as_ref());
        self.n
    }

    pub fn point(&mut self, p: P3) -> usize {
        self.add(format!(
            "CARTESIAN_POINT('',({},{},{}))",
            real(p[0]),
            real(p[1]),
            real(p[2])
        ))
    }

    pub fn direction(&mut self, d: P3) -> usize {
        let l = norm(d);
        let d = if l > 0.0 { scale(d, 1.0 / l) } else { d };
        self.add(format!(
            "DIRECTION('',({},{},{}))",
            real(d[0]),
            real(d[1]),
            real(d[2])
        ))
    }

    pub fn axis(&mut self, o: P3, z: P3, x: P3) -> usize {
        let (a, b, c) = (self.point(o), self.direction(z), self.direction(x));
        self.add(format!("AXIS2_PLACEMENT_3D('',#{a},#{b},#{c})"))
    }

    /// A surface colour (RGB 0..1) on the representation item `item`.
    pub fn styled(&mut self, item: usize, c: [f64; 3]) {
        let rgb = self.add(format!(
            "COLOUR_RGB('',{},{},{})",
            real(c[0]),
            real(c[1]),
            real(c[2])
        ));
        let fasc = self.add(format!("FILL_AREA_STYLE_COLOUR('',#{rgb})"));
        let fas = self.add(format!("FILL_AREA_STYLE('',(#{fasc}))"));
        let ssfa = self.add(format!("SURFACE_STYLE_FILL_AREA(#{fas})"));
        let sss = self.add(format!("SURFACE_SIDE_STYLE('',(#{ssfa}))"));
        let ssu = self.add(format!("SURFACE_STYLE_USAGE(.BOTH.,#{sss})"));
        let psa = self.add(format!("PRESENTATION_STYLE_ASSIGNMENT((#{ssu}))"));
        self.add(format!("STYLED_ITEM('color',(#{psa}),#{item})"));
    }

    /// Entity list text `(#a,#b,...)`.
    pub fn list(ids: &[usize]) -> String {
        let v: Vec<String> = ids.iter().map(|i| format!("#{i}")).collect();
        format!("({})", v.join(","))
    }
}

/// A curve as B-spline data (degree, distinct knots, multiplicities, poles, weights).
struct Spline {
    degree: usize,
    knots: Vec<f64>,
    mults: Vec<usize>,
    poles: Vec<P3>,
    weights: Option<Vec<f64>>,
}

impl Spline {
    fn of(b: &nb::BSplineCurve) -> Self {
        Self {
            degree: b.degree,
            knots: b.knots.clone(),
            mults: b.mults.clone(),
            poles: b.poles.clone(),
            weights: b.weights.clone(),
        }
    }

    /// Cubic Bézier pieces of `f` over `params` (C1, tangents by central differences): for curves
    /// the file knows only by evaluation. `None` when `f` gives no finite point.
    fn sampled(params: &[f64], f: &dyn Fn(f64) -> P3) -> Option<Self> {
        if params.len() < 2 {
            return None;
        }
        let tangent = |t: f64, h: f64| {
            let (a, b) = (f(t - h), f(t + h));
            scale(sub(b, a), 0.5 / h)
        };
        let mut poles = Vec::with_capacity(3 * params.len());
        for w in params.windows(2) {
            let (a, b) = (w[0], w[1]);
            let h = b - a;
            if h <= 0.0 {
                return None;
            }
            let eps = h * 1e-4;
            let (pa, pb) = (f(a), f(b));
            let (ta, tb) = (tangent(a, eps), tangent(b, eps));
            if poles.is_empty() {
                poles.push(pa);
            }
            poles.push(add(pa, scale(ta, h / 3.0)));
            poles.push(sub(pb, scale(tb, h / 3.0)));
            poles.push(pb);
        }
        if !poles.iter().all(|p| finite(*p)) {
            return None;
        }
        let n = params.len();
        let mut mults = vec![3; n];
        mults[0] = 4;
        mults[n - 1] = 4;
        Some(Self {
            degree: 3,
            knots: params.to_vec(),
            mults,
            poles,
            weights: None,
        })
    }

    fn write(&self, w: &mut Writer) -> usize {
        let pts: Vec<usize> = self.poles.iter().map(|p| w.point(*p)).collect();
        let (km, kv) = (ints(&self.mults), reals(&self.knots));
        let pts = Writer::list(&pts);
        match &self.weights {
            None => w.add(format!(
                "B_SPLINE_CURVE_WITH_KNOTS('',{},{pts},.UNSPECIFIED.,.F.,.F.,({km}),({kv}),.UNSPECIFIED.)",
                self.degree
            )),
            Some(ws) => w.add(format!(
                "(BOUNDED_CURVE()B_SPLINE_CURVE({},{pts},.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS(({km}),({kv}),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE(({}))REPRESENTATION_ITEM(''))",
                self.degree,
                reals(ws)
            )),
        }
    }
}

/// `pieces` (1..=256) even steps over `[a, b]`, both ends included.
fn even(a: f64, b: f64, pieces: usize) -> Vec<f64> {
    let n = pieces.clamp(1, 256);
    (0..=n).map(|k| a + (b - a) * k as f64 / n as f64).collect()
}

/// A curve as a [`Spline`], when it is not one of STEP's own curves.
fn spline_of(c: &Curve) -> Option<Spline> {
    match c {
        Curve::BSpline(b) => Some(Spline::of(b)),
        Curve::Helix(h) => {
            let spans = nb::helix_spans(h.turns(), 4096)?;
            Some(Spline::of(&h.bspline(spans)))
        }
        Curve::Interpolated { params, .. } => {
            let (a, b) = c.range()?;
            let n = params.len().saturating_sub(1).max(8);
            Spline::sampled(&even(a, b, n), &|t| c.eval(t))
        }
        _ => None,
    }
}

/// Writes a curve; `None` with why when STEP cannot take it.
fn curve(w: &mut Writer, c: &Curve) -> Result<usize, String> {
    Ok(match c {
        Curve::Line { origin, dir } => {
            let p = w.point(*origin);
            let d = w.direction(*dir);
            let v = w.add(format!("VECTOR('',#{d},{})", real(norm(*dir))));
            w.add(format!("LINE('',#{p},#{v})"))
        }
        Curve::Ellipse {
            center,
            normal,
            major_dir,
            major,
            minor,
        } => {
            let a = w.axis(*center, *normal, *major_dir);
            if (major - minor).abs() <= 1e-12 * major.abs().max(1.0) {
                w.add(format!("CIRCLE('',#{a},{})", real(*major)))
            } else {
                w.add(format!(
                    "ELLIPSE('',#{a},{},{})",
                    real(*major),
                    real(*minor)
                ))
            }
        }
        other => match spline_of(other) {
            Some(s) => s.write(w),
            None => return Err(format!("{} curve", other.kind())),
        },
    })
}

/// Writes a surface; `Err` with why when STEP cannot take it.
fn surface(w: &mut Writer, s: &Surface) -> Result<usize, String> {
    Ok(match s {
        Surface::Plane {
            origin,
            normal,
            u_dir,
        } => {
            let a = w.axis(*origin, *normal, *u_dir);
            w.add(format!("PLANE('',#{a})"))
        }
        Surface::Cone {
            origin,
            axis,
            ref_dir,
            radius,
            half_angle,
        } => {
            if *half_angle == 0.0 {
                let a = w.axis(*origin, *axis, *ref_dir);
                w.add(format!("CYLINDRICAL_SURFACE('',#{a},{})", real(*radius)))
            } else if *half_angle > 0.0 {
                let a = w.axis(*origin, *axis, *ref_dir);
                w.add(format!(
                    "CONICAL_SURFACE('',#{a},{},{})",
                    real(*radius),
                    real(*half_angle)
                ))
            } else {
                // STEP's semi-angle is positive: the same cone about the reversed axis (its
                // outward normal stays outward).
                let a = w.axis(*origin, scale(*axis, -1.0), *ref_dir);
                w.add(format!(
                    "CONICAL_SURFACE('',#{a},{},{})",
                    real(*radius),
                    real(-half_angle)
                ))
            }
        }
        Surface::Sphere {
            center,
            axis,
            ref_dir,
            radius,
        } => {
            let a = w.axis(*center, *axis, *ref_dir);
            w.add(format!("SPHERICAL_SURFACE('',#{a},{})", real(*radius)))
        }
        Surface::Torus {
            center,
            axis,
            ref_dir,
            major,
            minor,
        } => {
            let a = w.axis(*center, *axis, *ref_dir);
            w.add(format!(
                "TOROIDAL_SURFACE('',#{a},{},{})",
                real(*major),
                real(*minor)
            ))
        }
        Surface::BSpline(b) => bspline_surface(
            w,
            (b.u_degree, b.v_degree),
            (&b.u_knots, &b.u_mults),
            (&b.v_knots, &b.v_mults),
            b.nv,
            &b.poles,
            b.weights.as_deref(),
        ),
        Surface::Extrusion { curve: c, dir } => {
            let c = curve(w, c)?;
            let d = w.direction(*dir);
            let v = w.add(format!("VECTOR('',#{d},{})", real(norm(*dir))));
            w.add(format!("SURFACE_OF_LINEAR_EXTRUSION('',#{c},#{v})"))
        }
        Surface::Revolution {
            curve: c,
            origin,
            axis,
        } => {
            let c = curve(w, c)?;
            let (p, d) = (w.point(*origin), w.direction(*axis));
            let a = w.add(format!("AXIS1_PLACEMENT('',#{p},#{d})"));
            w.add(format!("SURFACE_OF_REVOLUTION('',#{c},#{a})"))
        }
        Surface::Offset { basis, distance } => {
            let b = surface(w, basis)?;
            w.add(format!("OFFSET_SURFACE('',#{b},{},.F.)", real(*distance)))
        }
        Surface::Ruled { from, to } => ruled(w, from, to)?,
        Surface::RollingBall {
            stored: Some(s), ..
        } => surface(w, s)?,
        other => return Err(format!("{} surface", other.kind())),
    })
}

/// `S(u, v) = (1 - u) from(v) + u to(v)` as a B-spline surface: degree 1 in u, the curves'
/// common B-spline form in v.
fn ruled(w: &mut Writer, from: &Curve, to: &Curve) -> Result<usize, String> {
    let why = || "ruled surface (curves of different forms)".to_owned();
    let (a, b) = match (from, to) {
        (Curve::BSpline(x), Curve::BSpline(y))
            if x.degree == y.degree
                && x.knots == y.knots
                && x.mults == y.mults
                && x.weights.is_none()
                && y.weights.is_none() =>
        {
            (Spline::of(x), Spline::of(y))
        }
        _ => {
            let (t0, t1) = from.range().or_else(|| to.range()).ok_or_else(why)?;
            let ps = even(t0, t1, 48);
            let a = Spline::sampled(&ps, &|t| from.eval(t)).ok_or_else(why)?;
            let b = Spline::sampled(&ps, &|t| to.eval(t)).ok_or_else(why)?;
            (a, b)
        }
    };
    let nv = a.poles.len();
    let mut poles = a.poles.clone();
    poles.extend_from_slice(&b.poles);
    Ok(bspline_surface(
        w,
        (1, a.degree),
        (&[0.0, 1.0], &[2, 2]),
        (&a.knots, &a.mults),
        nv,
        &poles,
        None,
    ))
}

/// A B-spline surface with `poles[iu * nv + iv]`.
fn bspline_surface(
    w: &mut Writer,
    degrees: (usize, usize),
    u: (&[f64], &[usize]),
    v: (&[f64], &[usize]),
    nv: usize,
    poles: &[P3],
    weights: Option<&[f64]>,
) -> usize {
    let nv = nv.max(1);
    let rows: Vec<String> = poles
        .chunks(nv)
        .map(|row| {
            let ids: Vec<usize> = row.iter().map(|p| w.point(*p)).collect();
            Writer::list(&ids)
        })
        .collect();
    let rows = rows.join(",");
    let (um, vm, uk, vk) = (ints(u.1), ints(v.1), reals(u.0), reals(v.0));
    let (du, dv) = degrees;
    match weights {
        None => w.add(format!(
            "B_SPLINE_SURFACE_WITH_KNOTS('',{du},{dv},({rows}),.UNSPECIFIED.,.F.,.F.,.F.,({um}),({vm}),({uk}),({vk}),.UNSPECIFIED.)"
        )),
        Some(ws) => {
            let wr: Vec<String> = ws.chunks(nv).map(|r| format!("({})", reals(r))).collect();
            w.add(format!(
                "(BOUNDED_SURFACE()B_SPLINE_SURFACE({du},{dv},({rows}),.UNSPECIFIED.,.F.,.F.,.F.)B_SPLINE_SURFACE_WITH_KNOTS(({um}),({vm}),({uk}),({vk}),.UNSPECIFIED.)GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(({}))REPRESENTATION_ITEM('')SURFACE())",
                wr.join(",")
            ))
        }
    }
}

/// Applies a body's own placement (`p' = m p + t`) to every point and direction it holds.
pub(super) fn placed(body: &Body) -> Body {
    let Some(tr) = body.transform else {
        return body.clone();
    };
    let mp = |p: P3| -> P3 {
        let m = &tr.m;
        [
            m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + tr.t[0],
            m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + tr.t[1],
            m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + tr.t[2],
        ]
    };
    let md = |d: P3| -> P3 { sub(mp(d), mp([0.0; 3])) };
    let mut b = body.clone();
    b.transform = None;
    for v in &mut b.vertices {
        v.point = mp(v.point);
    }
    for c in &mut b.curves {
        move_curve(c, &mp, &md);
    }
    for s in &mut b.surfaces {
        move_surface(s, &mp, &md);
    }
    b
}

fn move_curve(c: &mut Curve, mp: &dyn Fn(P3) -> P3, md: &dyn Fn(P3) -> P3) {
    match c {
        Curve::Line { origin, dir } => {
            *origin = mp(*origin);
            *dir = md(*dir);
        }
        Curve::Ellipse {
            center,
            normal,
            major_dir,
            ..
        } => {
            *center = mp(*center);
            *normal = md(*normal);
            *major_dir = md(*major_dir);
        }
        Curve::BSpline(b) => b.poles.iter_mut().for_each(|p| *p = mp(*p)),
        Curve::Interpolated { points, .. } => points.iter_mut().for_each(|p| *p = mp(*p)),
        Curve::Helix(h) => {
            h.center = mp(h.center);
            h.major = md(h.major);
            h.minor = md(h.minor);
            h.pitch = md(h.pitch);
        }
        // Not written anyway.
        Curve::OnSurface { .. } | Curve::Unknown(_) => {}
    }
}

fn move_surface(s: &mut Surface, mp: &dyn Fn(P3) -> P3, md: &dyn Fn(P3) -> P3) {
    match s {
        Surface::Plane {
            origin,
            normal,
            u_dir,
        } => {
            *origin = mp(*origin);
            *normal = md(*normal);
            *u_dir = md(*u_dir);
        }
        Surface::Cone {
            origin,
            axis,
            ref_dir,
            ..
        }
        | Surface::Sphere {
            center: origin,
            axis,
            ref_dir,
            ..
        }
        | Surface::Torus {
            center: origin,
            axis,
            ref_dir,
            ..
        } => {
            *origin = mp(*origin);
            *axis = md(*axis);
            *ref_dir = md(*ref_dir);
        }
        Surface::BSpline(b) => b.poles.iter_mut().for_each(|p| *p = mp(*p)),
        Surface::Extrusion { curve, dir } => {
            move_curve(curve, mp, md);
            *dir = md(*dir);
        }
        Surface::Revolution {
            curve,
            origin,
            axis,
        } => {
            move_curve(curve, mp, md);
            *origin = mp(*origin);
            *axis = md(*axis);
        }
        Surface::Offset { basis, .. } => move_surface(basis, mp, md),
        Surface::Ruled { from, to } => {
            move_curve(from, mp, md);
            move_curve(to, mp, md);
        }
        Surface::RollingBall {
            stored: Some(st), ..
        } => move_surface(st, mp, md),
        _ => {}
    }
}

/// What [`body`] wrote.
pub(super) struct Items {
    /// Solids (`MANIFOLD_SOLID_BREP`, `BREP_WITH_VOIDS`): one per lump.
    pub solids: Vec<usize>,
    /// Surface models (`SHELL_BASED_SURFACE_MODEL`).
    pub surfaces: Vec<usize>,
    /// How many of the faces of a colour of their own were written with it.
    pub painted: usize,
}

/// The face of `body` (placed, mm) a point inside it, `p`, lies on: of the faces whose edges'
/// box holds `p` (and whose plane passes through it, for a planar face), the one with the
/// smallest box.
fn face_at(body: &Body, p: P3) -> Option<usize> {
    let size = body
        .vertices
        .iter()
        .map(|v| norm(v.point))
        .fold(1.0, f64::max);
    let tol = 1e-6 * size + 1e-4;
    let mut best: Option<(f64, usize)> = None;
    for (k, f) in body.faces.iter().enumerate() {
        if let Some(Surface::Plane { origin, normal, .. }) = body.surfaces.get(f.surface) {
            let n = norm(*normal);
            let d = sub(p, *origin);
            if n > 0.0 && ((d[0] * normal[0] + d[1] * normal[1] + d[2] * normal[2]) / n).abs() > tol
            {
                continue;
            }
        }
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut grow = |q: P3| {
            if finite(q) {
                for i in 0..3 {
                    lo[i] = lo[i].min(q[i]);
                    hi[i] = hi[i].max(q[i]);
                }
            }
        };
        for ce in f.loops.iter().flatten() {
            let Some(e) = body.edges.get(ce.edge) else {
                continue;
            };
            for &v in &e.vertices {
                if let Some(v) = body.vertices.get(v) {
                    grow(v.point);
                }
            }
            if let Some(c) = body.curves.get(e.curve) {
                for i in 0..=16 {
                    let t = e.t[0] + (e.t[1] - e.t[0]) * i as f64 / 16.0;
                    grow(c.eval(t));
                }
            }
        }
        if !(0..3).all(|i| p[i] >= lo[i] - tol && p[i] <= hi[i] + tol) {
            continue;
        }
        let diag = norm(sub(hi, lo));
        if best.is_none_or(|b| diag < b.0) {
            best = Some((diag, k));
        }
    }
    best.map(|b| b.1)
}

/// Writes one body: its shape items (solids, or a surface model) and the notes on what was left
/// out.
/// `face_colors`: points inside faces of a colour of their own (mm) with the colour; each face
/// found is written with its own styled item.
pub(super) fn body(
    w: &mut Writer,
    body: &Body,
    name: &str,
    face_colors: &[(P3, P3)],
    notes: &mut Vec<String>,
) -> Items {
    let body = placed(body);
    let mut curves: Vec<Option<usize>> = Vec::with_capacity(body.curves.len());
    let mut missing: std::collections::BTreeMap<String, usize> = Default::default();
    for c in &body.curves {
        match curve(w, c) {
            Ok(id) => curves.push(Some(id)),
            Err(_) => curves.push(None),
        }
    }
    let verts: Vec<usize> = body
        .vertices
        .iter()
        .map(|v| {
            let p = w.point(v.point);
            w.add(format!("VERTEX_POINT('',#{p})"))
        })
        .collect();
    let mut edges: Vec<Option<usize>> = Vec::with_capacity(body.edges.len());
    for e in &body.edges {
        let c = curves.get(e.curve).copied().flatten();
        let (a, b) = (verts.get(e.vertices[0]), verts.get(e.vertices[1]));
        edges.push(match (c, a, b) {
            (Some(c), Some(a), Some(b)) => {
                Some(w.add(format!("EDGE_CURVE('',#{a},#{b},#{c},.T.)")))
            }
            _ => None,
        });
    }
    let mut faces: Vec<Option<usize>> = vec![None; body.faces.len()];
    for (k, f) in body.faces.iter().enumerate() {
        let s = match body.surfaces.get(f.surface).map(|s| (s, surface(w, s))) {
            Some((_, Ok(id))) => id,
            Some((_, Err(why))) => {
                *missing.entry(why).or_default() += 1;
                continue;
            }
            None => continue,
        };
        let mut bounds = Vec::new();
        let mut whole = true;
        for lp in &f.loops {
            let mut oes = Vec::with_capacity(lp.len());
            for ce in lp {
                let Some(e) = edges.get(ce.edge).copied().flatten() else {
                    whole = false;
                    break;
                };
                let s = if ce.forward { ".T." } else { ".F." };
                oes.push(w.add(format!("ORIENTED_EDGE('',*,*,#{e},{s})")));
            }
            if !whole {
                break;
            }
            let l = w.add(format!("EDGE_LOOP('',{})", Writer::list(&oes)));
            bounds.push(w.add(format!("FACE_BOUND('',#{l},.T.)")));
        }
        for &v in &f.point_loops {
            if let Some(&v) = verts.get(v) {
                let l = w.add(format!("VERTEX_LOOP('',#{v})"));
                bounds.push(w.add(format!("FACE_BOUND('',#{l},.T.)")));
            }
        }
        if !whole {
            let why = body
                .curves
                .iter()
                .find_map(|c| curve(&mut Writer::new(), c).err())
                .unwrap_or_else(|| "edge".into());
            *missing.entry(format!("its {why}")).or_default() += 1;
            continue;
        }
        let sense = if f.reversed { ".F." } else { ".T." };
        faces[k] = Some(w.add(format!(
            "ADVANCED_FACE('',{},#{s},{sense})",
            Writer::list(&bounds)
        )));
    }
    let written = faces.iter().filter(|f| f.is_some()).count();
    if written == 0 {
        notes.push(format!(
            "{name}: no face could be written ({}); left out",
            describe(&missing)
        ));
        return Items {
            solids: Vec::new(),
            surfaces: Vec::new(),
            painted: 0,
        };
    }
    // Faces of a colour of their own, each once.
    let mut painted = std::collections::BTreeMap::new();
    for &(p, c) in face_colors {
        if let Some(k) = face_at(&body, p)
            && let Some(id) = faces.get(k).copied().flatten()
        {
            painted.entry(id).or_insert(c);
        }
    }
    for (&id, &c) in &painted {
        w.styled(id, c);
    }
    let painted = painted.len();
    let solid = missing.is_empty() && body.is_solid();
    if !missing.is_empty() {
        notes.push(format!(
            "{name}: {} of {} faces left out ({}); it comes in as a surface body",
            body.faces.len() - written,
            body.faces.len(),
            describe(&missing)
        ));
    }
    let shells: Vec<Vec<usize>> = body
        .lumps
        .iter()
        .flat_map(|l| l.shells.iter())
        .map(|s| {
            s.faces
                .iter()
                .filter_map(|&f| faces.get(f).copied().flatten())
                .collect()
        })
        .filter(|v: &Vec<usize>| !v.is_empty())
        .collect();
    let shells = if shells.is_empty() {
        vec![faces.iter().filter_map(|f| *f).collect()]
    } else {
        shells
    };
    if solid {
        let mut ids = Vec::new();
        for l in &body.lumps {
            let ls: Vec<usize> = l
                .shells
                .iter()
                .map(|s| {
                    let f: Vec<usize> = s
                        .faces
                        .iter()
                        .filter_map(|&f| faces.get(f).copied().flatten())
                        .collect();
                    w.add(format!("CLOSED_SHELL('',{})", Writer::list(&f)))
                })
                .collect();
            match ls.as_slice() {
                [] => {}
                [one] => ids.push(w.add(format!("MANIFOLD_SOLID_BREP('{name}',#{one})"))),
                [outer, voids @ ..] => {
                    let vs: Vec<usize> = voids
                        .iter()
                        .map(|v| w.add(format!("ORIENTED_CLOSED_SHELL('',*,#{v},.T.)")))
                        .collect();
                    ids.push(w.add(format!(
                        "BREP_WITH_VOIDS('{name}',#{outer},{})",
                        Writer::list(&vs)
                    )));
                }
            }
        }
        // One solid item per lump.
        if ids.len() > 1 {
            notes.push(format!("{name}: {} separate solids", ids.len()));
        }
        Items {
            solids: ids,
            surfaces: Vec::new(),
            painted,
        }
    } else {
        let ss: Vec<usize> = shells
            .iter()
            .map(|f| w.add(format!("OPEN_SHELL('',{})", Writer::list(f))))
            .collect();
        Items {
            solids: Vec::new(),
            painted,
            surfaces: vec![w.add(format!(
                "SHELL_BASED_SURFACE_MODEL('{name}',{})",
                Writer::list(&ss)
            ))],
        }
    }
}

fn describe(m: &std::collections::BTreeMap<String, usize>) -> String {
    m.iter()
        .map(|(k, n)| format!("{n} × {k}"))
        .collect::<Vec<_>>()
        .join(", ")
}
