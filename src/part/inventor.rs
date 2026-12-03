//! Inventor files (`.ipt` parts, `.iam` assemblies; `docs/spec/7.7a-import.md` §6a), read without
//! Inventor through MitCad's readers (`vendor/mitcad`, MIT) and restated as STEP AP214 text, which
//! an [`ImportOp`](super::import::ImportOp) embeds like any STEP file (as IGES is).
//!
//! A part gives the bodies its file stores (the result of its history; the history itself is not
//! read), the ones the part keeps hidden left out. An assembly gives the product tree: one product
//! per referenced file (each linked `.ipt` / `.iam` read from disk, found by its stored path or
//! next to the assembly), one occurrence per Inventor occurrence with its name and its stored —
//! solved — placement. Constraints and joints are not in the text: the occurrences come in where
//! Inventor's solver put them.
//!
//! What cannot be brought over (a face on a surface STEP cannot hold, a missing file, a suppressed
//! occurrence) is a note: the text's header keeps the notes as comments, [`notes`] reads them
//! back, and the import shows them with the reader's warnings. Nothing here may panic the program:
//! every read runs under [`crate::diagnostics::crash::guard`].

#[cfg(feature = "inventor")]
mod step_out;

use std::path::Path;

/// The comment that starts each note in the text's header.
const NOTE: &str = "/* Inventor import: ";

/// The notes a text made by [`step_text`] carries (empty for any other text).
pub fn notes(text: &str) -> Vec<String> {
    let head = text.split("DATA;").next().unwrap_or("");
    head.lines()
        .filter_map(|l| l.trim().strip_prefix(NOTE))
        .map(|l| l.trim_end_matches("*/").trim().to_owned())
        .collect()
}

/// Whether this build reads Inventor files.
pub const AVAILABLE: bool = cfg!(feature = "inventor");

/// The STEP text of an Inventor file `path` whose bytes are `bytes` (a part or an assembly; an
/// assembly's own files are read from disk next to it).
pub fn step_text(path: &Path, bytes: &[u8]) -> Result<String, String> {
    #[cfg(feature = "inventor")]
    {
        let name = path.display().to_string();
        match crate::diagnostics::crash::guard(|| imp::file_text(path, bytes)) {
            Ok(r) => r,
            Err(_) => Err(format!("{name}: internal error in the Inventor reader")),
        }
    }
    #[cfg(not(feature = "inventor"))]
    {
        let _ = bytes;
        Err(format!(
            "{}: this build reads no Inventor files (feature `inventor`)",
            path.display()
        ))
    }
}

#[cfg(feature = "inventor")]
mod imp {
    use std::collections::HashMap;
    use std::fmt::Write as _;
    use std::path::{Path, PathBuf};

    use mitcad_asm::brep::Body;
    use mitcad_ipt::IptFile;

    use super::NOTE;
    use super::step_out::{self, Writer, real};

    /// How deep subassemblies may nest (a file referring to itself stops long before).
    const MAX_DEPTH: usize = 32;

    /// One product of the text: its definition, its shape representation and the identity
    /// placement in it (the item an occurrence's transformation starts from).
    #[derive(Clone, Copy)]
    struct Product {
        pd: usize,
        sr: usize,
        origin: usize,
    }

    struct Doc {
        w: Writer,
        ctx: usize,
        pctx: usize,
        pdc: usize,
        /// Products by the file they come from (`None`: it could not be read).
        files: HashMap<String, Option<Product>>,
        /// Files being read (a reference cycle is refused).
        open: Vec<String>,
        notes: Vec<String>,
    }

    fn key(p: &Path) -> String {
        let s = p.to_string_lossy().replace('\\', "/");
        if cfg!(windows) { s.to_lowercase() } else { s }
    }

    fn stem(p: &Path) -> String {
        p.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Part".into())
    }

    /// A text for STEP's quoted strings (quotes doubled, non-ASCII as `?`: the reader keeps
    /// only ASCII names).
    fn quoted(s: &str) -> String {
        s.chars()
            .map(|c| match c {
                '\'' => "''".to_owned(),
                c if c.is_ascii() && !c.is_ascii_control() => c.to_string(),
                _ => "_".to_owned(),
            })
            .collect()
    }

    pub(super) fn file_text(path: &Path, bytes: &[u8]) -> Result<String, String> {
        let mut d = Doc::new();
        let top = d.file(path, Some(bytes), 0)?;
        if top.is_none() {
            return Err(d
                .notes
                .first()
                .cloned()
                .unwrap_or_else(|| "nothing could be read".into()));
        }
        Ok(d.finish(&stem(path)))
    }

    impl Doc {
        fn new() -> Self {
            let mut w = Writer::new();
            let lu = w.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
            let au = w.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
            let su = w.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
            let unc = w.add(format!(
                "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-06),#{lu},'distance_accuracy_value','')"
            ));
            let ctx = w.add(format!(
                "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{lu},#{au},#{su}))REPRESENTATION_CONTEXT('',''))"
            ));
            let app = w.add("APPLICATION_CONTEXT('automotive design')");
            w.add(format!(
                "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})"
            ));
            let pctx = w.add(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
            let pdc = w.add(format!(
                "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
            ));
            Self {
                w,
                ctx,
                pctx,
                pdc,
                files: HashMap::new(),
                open: Vec::new(),
                notes: Vec::new(),
            }
        }

        fn finish(self, name: &str) -> String {
            let mut head = String::new();
            for n in &self.notes {
                let _ = writeln!(head, "{NOTE}{} */", n.replace("*/", "* /"));
            }
            format!(
                "ISO-10303-21;\nHEADER;\n{head}FILE_DESCRIPTION(('Inventor file restated by 3DCadCraft'),'2;1');\nFILE_NAME('{}','',(''),(''),'3DCadCraft','3DCadCraft','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
                quoted(name),
                self.w.text
            )
        }

        /// The product of the file `path` (its bytes when known), read once.
        fn file(
            &mut self,
            path: &Path,
            bytes: Option<&[u8]>,
            depth: usize,
        ) -> Result<Option<Product>, String> {
            let k = key(path);
            if let Some(p) = self.files.get(&k) {
                return Ok(*p);
            }
            if self.open.contains(&k) || depth > MAX_DEPTH {
                self.notes.push(format!(
                    "{}: refers to itself through its subassemblies; left out",
                    path.display()
                ));
                return Ok(None);
            }
            let data = match bytes {
                Some(b) => b.to_vec(),
                None => match std::fs::read(path) {
                    Ok(b) => b,
                    Err(e) => {
                        self.notes
                            .push(format!("{}: {e}; left out", path.display()));
                        self.files.insert(k, None);
                        return Ok(None);
                    }
                },
            };
            let f = match IptFile::parse(data) {
                Ok(f) => f,
                Err(e) => {
                    let msg = format!("{}: not an Inventor file ({e})", path.display());
                    if depth == 0 {
                        return Err(msg);
                    }
                    self.notes.push(format!("{msg}; left out"));
                    self.files.insert(k, None);
                    return Ok(None);
                }
            };
            self.open.push(k.clone());
            let p = if f.is_assembly() {
                self.assembly(path, &f, depth)
            } else {
                self.part(path, &f)
            };
            self.open.pop();
            let p = match p {
                Ok(p) => Some(p),
                Err(e) if depth == 0 => return Err(e),
                Err(e) => {
                    self.notes.push(format!("{e}; left out"));
                    None
                }
            };
            self.files.insert(k, p);
            Ok(p)
        }

        /// A product's definition and its shape representation holding `items`.
        fn product(&mut self, name: &str, origin: usize, items: &[usize]) -> Product {
            let w = &mut self.w;
            let mut all = vec![origin];
            all.extend_from_slice(items);
            let n = quoted(name);
            let sr = w.add(format!(
                "SHAPE_REPRESENTATION('{n}',{},#{})",
                Writer::list(&all),
                self.ctx
            ));
            let prod = w.add(format!("PRODUCT('{n}','{n}','',(#{}))", self.pctx));
            let pdf = w.add(format!("PRODUCT_DEFINITION_FORMATION('','',#{prod})"));
            let pd = w.add(format!(
                "PRODUCT_DEFINITION('design','',#{pdf},#{})",
                self.pdc
            ));
            let pds = w.add(format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
            w.add(format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{sr})"));
            Product { pd, sr, origin }
        }

        fn part(&mut self, path: &Path, f: &IptFile) -> Result<Product, String> {
            let name = stem(path);
            let records = f
                .brep_records()
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let hidden: Vec<[[f64; 3]; 2]> = f.hidden_ranges().unwrap_or_default();
            let mut bodies: Vec<Body> = Vec::new();
            for r in mitcad_ipt::read_bodies(&records) {
                match r {
                    Ok(blob) => {
                        if let Some(t) = blob.truncated {
                            self.notes
                                .push(format!("{name}: a body record was read in part ({t})"));
                        }
                        for b in blob.bodies.into_iter().filter(|b| b.top_level) {
                            if b.body.faces.is_empty() {
                                continue;
                            }
                            if is_hidden(&b.body, &hidden) {
                                self.notes.push(format!(
                                    "{name}: a body the part keeps hidden is left out"
                                ));
                                continue;
                            }
                            if b.skipped_faces > 0 || b.unknown_edges > 0 {
                                self.notes.push(format!(
                                    "{name}: {} face(s) and {} edge(s) of a body could not be decoded",
                                    b.skipped_faces, b.unknown_edges
                                ));
                            }
                            bodies.push(b.body);
                        }
                    }
                    Err(e) => self.notes.push(format!("{name}: {e}")),
                }
            }
            Ok(self.bodies_product(&name, &bodies))
        }

        /// A part product holding `bodies`.
        fn bodies_product(&mut self, name: &str, bodies: &[Body]) -> Product {
            let mut solids = Vec::new();
            let mut surfaces = Vec::new();
            for (k, b) in bodies.iter().enumerate() {
                let label = format!("Solid{}", k + 1);
                let items = step_out::body(&mut self.w, b, &label, &mut self.notes);
                solids.extend(items.solids);
                surfaces.extend(items.surfaces);
            }
            if solids.is_empty() && surfaces.is_empty() {
                self.notes.push(format!("{name}: no body"));
            }
            let origin = self.w.axis([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
            let p = self.product(name, origin, &[]);
            if !solids.is_empty() {
                let r = self.w.add(format!(
                    "ADVANCED_BREP_SHAPE_REPRESENTATION('',{},#{})",
                    Writer::list(&solids),
                    self.ctx
                ));
                self.w.add(format!(
                    "SHAPE_REPRESENTATION_RELATIONSHIP('','',#{},#{r})",
                    p.sr
                ));
            }
            if !surfaces.is_empty() {
                let r = self.w.add(format!(
                    "MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',{},#{})",
                    Writer::list(&surfaces),
                    self.ctx
                ));
                self.w.add(format!(
                    "SHAPE_REPRESENTATION_RELATIONSHIP('','',#{},#{r})",
                    p.sr
                ));
            }
            p
        }

        fn assembly(&mut self, path: &Path, f: &IptFile, depth: usize) -> Result<Product, String> {
            let name = stem(path);
            let a =
                mitcad_ipt::assembly::read(f).map_err(|e| format!("{}: {e}", path.display()))?;
            for wn in a.warnings.iter().take(5) {
                self.notes.push(format!("{name}: {wn}"));
            }
            let dir = path.parent().unwrap_or(Path::new("."));
            // The components first (each file once), then this product's placements.
            let mut placed: Vec<(String, Product, usize)> = Vec::new();
            for o in &a.occurrences {
                let r = o.reference.and_then(|id| a.reference(id));
                let oname = o.name(r);
                if o.suppressed() {
                    self.notes.push(format!(
                        "{name}: {oname} is suppressed in the file; left out"
                    ));
                    continue;
                }
                let Some(r) = r else {
                    self.notes
                        .push(format!("{name}: {oname} names no file; left out"));
                    continue;
                };
                let Some(file) = locate(&r.path, r.file_name(), dir) else {
                    self.notes.push(format!(
                        "{name}: {oname}: {} not found (looked at its stored path and next to the assembly); left out",
                        r.file_name()
                    ));
                    continue;
                };
                let Some(child) = self.file(&file, None, depth + 1)? else {
                    continue;
                };
                if o.hidden() {
                    self.notes.push(format!(
                        "{name}: {oname} is hidden in the file; it comes in shown"
                    ));
                }
                let m = o.transform.unwrap_or(IDENTITY);
                let axis = self.placement(&name, &oname, &m);
                placed.push((oname, child, axis));
            }
            let origin = self.w.axis([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
            let axes: Vec<usize> = placed.iter().map(|p| p.2).collect();
            let me = self.product(&name, origin, &axes);
            for (oname, child, axis) in placed {
                let w = &mut self.w;
                let n = quoted(&oname);
                let idt = w.add(format!(
                    "ITEM_DEFINED_TRANSFORMATION('','',#{},#{axis})",
                    child.origin
                ));
                let rr = w.add(format!(
                    "(REPRESENTATION_RELATIONSHIP('','',#{},#{})REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{idt})SHAPE_REPRESENTATION_RELATIONSHIP())",
                    child.sr, me.sr
                ));
                let nauo = w.add(format!(
                    "NEXT_ASSEMBLY_USAGE_OCCURRENCE('{n}','{n}','',#{},#{},$)",
                    me.pd, child.pd
                ));
                let pds = w.add(format!("PRODUCT_DEFINITION_SHAPE('','',#{nauo})"));
                w.add(format!(
                    "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{rr},#{pds})"
                ));
            }
            Ok(me)
        }

        /// The placement of an occurrence in its assembly (`m`: rows, translation in cm) as an
        /// axis placement in mm. A mirroring or scaling placement keeps only its rigid part.
        fn placement(&mut self, asm: &str, occ: &str, m: &[[f64; 4]; 4]) -> usize {
            let col = |c: usize| [m[0][c], m[1][c], m[2][c]];
            let (x, y, z) = (col(0), col(1), col(2));
            let det = x[0] * (y[1] * z[2] - y[2] * z[1]) - x[1] * (y[0] * z[2] - y[2] * z[0])
                + x[2] * (y[0] * z[1] - y[1] * z[0]);
            if (det - 1.0).abs() > 1e-6 {
                self.notes.push(format!(
                    "{asm}: {occ} is placed with a mirror or a scale (determinant {}); only its rotation and move are kept",
                    real(det)
                ));
            }
            let t = [m[0][3] * 10.0, m[1][3] * 10.0, m[2][3] * 10.0];
            self.w.axis(t, z, x)
        }
    }

    const IDENTITY: [[f64; 4]; 4] = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];

    /// A referenced file: its stored path, else a file of its name next to the assembly.
    fn locate(stored: &str, file_name: &str, dir: &Path) -> Option<PathBuf> {
        let p = PathBuf::from(stored.replace('\\', std::path::MAIN_SEPARATOR_STR));
        if !stored.is_empty() && p.is_file() {
            return Some(p);
        }
        let near = dir.join(file_name);
        near.is_file().then_some(near)
    }

    /// Whether a body is one the part keeps hidden: its vertices lie in a hidden body's range
    /// box (cm) and fill most of it.
    fn is_hidden(b: &Body, hidden: &[[[f64; 3]; 2]]) -> bool {
        if hidden.is_empty() || b.vertices.is_empty() {
            return false;
        }
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for v in &b.vertices {
            for k in 0..3 {
                lo[k] = lo[k].min(v.point[k]);
                hi[k] = hi[k].max(v.point[k]);
            }
        }
        hidden.iter().any(|r| {
            let (rl, rh) = (r[0].map(|c| c * 10.0), r[1].map(|c| c * 10.0));
            let tol = 0.01;
            let inside = (0..3).all(|k| lo[k] >= rl[k] - tol && hi[k] <= rh[k] + tol);
            let span = |a: [f64; 3], b: [f64; 3]| {
                ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt()
            };
            inside && span(lo, hi) >= 0.5 * span(rl, rh)
        })
    }

    /// The STEP text of one part of `bodies` and its notes (the tests' way in).
    #[cfg(test)]
    pub(super) fn bodies_text(name: &str, bodies: &[Body]) -> (String, Vec<String>) {
        let mut d = Doc::new();
        d.bodies_product(name, bodies);
        let notes = d.notes.clone();
        (d.finish(name), notes)
    }
}

#[cfg(all(test, feature = "inventor"))]
mod tests {
    use mitcad_asm::brep::{BSplineCurve, Body, Curve, Surface};
    use mitcad_asm::{read_blob, testdata};

    use crate::kernel::exact::step_bodies;

    fn body_of(blob: &[u8]) -> Result<Body, String> {
        let b = read_blob("test", blob, &mitcad_asm::convert::Options::default())
            .map_err(|e| format!("{e:?}"))?;
        let b = b
            .bodies
            .into_iter()
            .find(|b| b.top_level)
            .ok_or("no body")?;
        Ok(b.body)
    }

    /// Volume and closedness of the bodies the text of `bodies` reads as.
    /// Each body's volume and closedness, and the notes.
    type Read = (Vec<(f64, bool)>, Vec<String>);

    fn read(bodies: &[Body]) -> Result<Read, String> {
        let (text, notes) = super::imp::bodies_text("T", bodies);
        assert_eq!(super::notes(&text), notes, "the header keeps the notes");
        let r = step_bodies(&text, "I")?;
        let v = r
            .bodies
            .iter()
            .map(|b| (b.solid.volume_at(1e-3).unwrap_or(f64::NAN), b.closed))
            .collect();
        Ok((v, notes))
    }

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(1.0)
    }

    #[test]
    fn analytic_bodies_keep_their_volume() {
        let cube = body_of(&testdata::cube_blob()).unwrap();
        let (v, notes) = read(std::slice::from_ref(&cube)).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(v.len(), 1);
        assert!(v[0].1, "closed");
        let (cyl, cone) = (
            body_of(&testdata::cylinder_blob()).unwrap(),
            body_of(&testdata::cone_blob()).unwrap(),
        );
        for b in [cyl, cone] {
            let (v, notes) = read(std::slice::from_ref(&b)).unwrap();
            assert!(notes.is_empty(), "{notes:?}");
            assert_eq!(v.len(), 1, "{v:?}");
            assert!(v[0].1 && v[0].0 > 0.0, "{v:?}");
        }
    }

    #[test]
    fn extrusion_revolution_and_ruled_surfaces_are_written() {
        let cube = body_of(&testdata::cube_blob()).unwrap();
        let (want, _) = read(std::slice::from_ref(&cube)).unwrap();
        let mut b = cube.clone();
        // Each plane restated: as the extrusion of a line, and as a ruled surface between two
        // straight B-splines; the solid stays the same.
        for (k, s) in b.surfaces.iter_mut().enumerate() {
            if let Surface::Plane {
                origin,
                normal,
                u_dir,
            } = *s
            {
                let v_dir = [
                    normal[1] * u_dir[2] - normal[2] * u_dir[1],
                    normal[2] * u_dir[0] - normal[0] * u_dir[2],
                    normal[0] * u_dir[1] - normal[1] * u_dir[0],
                ];
                let line = |o: [f64; 3]| {
                    Curve::BSpline(BSplineCurve {
                        degree: 1,
                        knots: vec![-1000.0, 1000.0],
                        mults: vec![2, 2],
                        poles: vec![
                            [
                                o[0] - 1000.0 * v_dir[0],
                                o[1] - 1000.0 * v_dir[1],
                                o[2] - 1000.0 * v_dir[2],
                            ],
                            [
                                o[0] + 1000.0 * v_dir[0],
                                o[1] + 1000.0 * v_dir[1],
                                o[2] + 1000.0 * v_dir[2],
                            ],
                        ],
                        weights: None,
                        periodic: false,
                    })
                };
                *s = if k % 2 == 0 {
                    // dcurve/du x dir = u_dir x (normal x u_dir) = normal.
                    Surface::Extrusion {
                        curve: Curve::Line { origin, dir: u_dir },
                        dir: v_dir,
                    }
                } else {
                    // S = (1 - u) from(v) + u to(v): du along u_dir, dv along v_dir, du x dv
                    // along the normal; wide enough to hold the face.
                    let at = |k: f64| {
                        [
                            origin[0] + k * u_dir[0],
                            origin[1] + k * u_dir[1],
                            origin[2] + k * u_dir[2],
                        ]
                    };
                    Surface::Ruled {
                        from: line(at(-1000.0)),
                        to: line(at(1000.0)),
                    }
                };
            }
        }
        let (got, notes) = read(std::slice::from_ref(&b)).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(got.len(), 1);
        assert!(got[0].1, "closed: {got:?}");
        assert!(close(got[0].0, want[0].0, 1e-6), "{got:?} vs {want:?}");
    }

    #[test]
    fn a_cylinder_as_a_revolved_line_keeps_its_volume() {
        let cyl = body_of(&testdata::cylinder_blob()).unwrap();
        let (want, _) = read(std::slice::from_ref(&cyl)).unwrap();
        let mut b = cyl.clone();
        for s in &mut b.surfaces {
            if let Surface::Cone {
                origin,
                axis,
                ref_dir,
                radius,
                half_angle,
            } = *s
                && half_angle == 0.0
            {
                let at = [
                    origin[0] + radius * ref_dir[0],
                    origin[1] + radius * ref_dir[1],
                    origin[2] + radius * ref_dir[2],
                ];
                *s = Surface::Revolution {
                    curve: Curve::Line {
                        origin: at,
                        dir: axis,
                    },
                    origin,
                    axis,
                };
            }
        }
        let (got, notes) = read(std::slice::from_ref(&b)).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(close(got[0].0, want[0].0, 1e-3), "{got:?} vs {want:?}");
    }

    #[test]
    fn a_face_that_cannot_be_written_is_a_note_and_a_surface_body() {
        let mut b = body_of(&testdata::cube_blob()).unwrap();
        b.surfaces[0] = Surface::Unknown("test".into());
        let (got, notes) = read(std::slice::from_ref(&b)).unwrap();
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("left out"), "{notes:?}");
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(!got[0].1, "a surface body: {got:?}");
        // Every face unwritable: no body, one note, no panic.
        let mut b = body_of(&testdata::cube_blob()).unwrap();
        for s in &mut b.surfaces {
            *s = Surface::Unknown("test".into());
        }
        let (text, notes) = super::imp::bodies_text("T", std::slice::from_ref(&b));
        assert!(text.starts_with("ISO-10303-21;"));
        assert_eq!(notes.len(), 2, "{notes:?}");
    }

    #[test]
    fn notes_are_read_back_from_the_header() {
        let text = "ISO-10303-21;\nHEADER;\n/* Inventor import: a: b */\nFILE_NAME('x');\nENDSEC;\nDATA;\n/* Inventor import: not this */\nENDSEC;";
        assert_eq!(super::notes(text), vec!["a: b".to_owned()]);
    }

    #[test]
    fn reals_are_step_reals() {
        use super::step_out::real;
        assert_eq!(real(1e-7), "1.E-7");
        assert_eq!(real(2.0), "2.0");
        assert_eq!(real(-3.0), "-3.0");
        assert_eq!(real(1.5e20), "1.5E20");
    }
}
