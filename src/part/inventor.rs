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
//! The text's header also carries what STEP has no place for, as comments: each product's
//! properties (Part Number, Description, … and the user's own), its material, and each
//! occurrence's Grounded, Visible and Suppressed flags; [`apply`] puts them on the documents an
//! import made. Body and face colours are STEP's own styled items.
//!
//! What cannot be brought over (a face on a surface STEP cannot hold, a missing file) is a note: the text's header keeps the notes as comments, [`notes`] reads them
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

/// The comment that starts each property in the text's header:
/// `<product>\t<name>\t<kind>\t<value>` (kind `T` text, `N` number, `B` yes / no, `D` date).
const PROPERTY: &str = "/* Inventor property: ";
/// The comment that starts each occurrence in the text's header:
/// `<assembly>\t<component>\t<name>\t<grounded 0/1>\t<visible 0/1>\t<suppressed 0/1>`, in the
/// order of the assembly's components (texts made before the last field have five).
const OCCURRENCE: &str = "/* Inventor occurrence: ";
/// The comment that names a part the assembly's view hides inside one of its subassemblies:
/// `<assembly>\t<index>\t<index>...`, the occurrences' positions from the assembly down (as in
/// the [`OCCURRENCE`] lines of each level).
const HIDDEN_INSIDE: &str = "/* Inventor hidden inside: ";

/// A header comment's text: one line, no comment end.
#[cfg_attr(not(feature = "inventor"), allow(dead_code))]
fn escaped(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ").replace("*/", "* /")
}

/// The header lines of `text` that start with `prefix`, without it.
fn header_items<'a>(text: &'a str, prefix: &'a str) -> impl Iterator<Item = Vec<&'a str>> + 'a {
    let head = text.split("DATA;").next().unwrap_or("");
    head.lines().filter_map(move |l| {
        let rest = l.trim().strip_prefix(prefix)?;
        Some(rest.trim_end_matches("*/").trim_end().split('\t').collect())
    })
}

/// One property of a product, as the header gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    /// The product (the file's stem, as the text names it).
    pub product: String,
    /// Inventor's name of the property.
    pub name: String,
    /// Its value and type.
    pub value: crate::document::iprops::PropValue,
}

/// One occurrence's flags, as the header gives them.
#[derive(Clone, Debug, PartialEq)]
pub struct OccurrenceFlags {
    /// The assembly product holding it.
    pub assembly: String,
    /// The product it places.
    pub component: String,
    /// Its name in Inventor's browser.
    pub name: String,
    /// Grounded in Inventor.
    pub grounded: bool,
    /// Shown in Inventor's active view representation.
    pub visible: bool,
    /// Suppressed in Inventor (it comes in suppressed).
    pub suppressed: bool,
}

/// The properties a text made by [`step_text`] carries.
pub fn properties(text: &str) -> Vec<Property> {
    use crate::document::iprops::PropValue;
    header_items(text, PROPERTY)
        .filter_map(|f| {
            let [product, name, kind, value] = f[..] else {
                return None;
            };
            let value = match kind {
                "N" => PropValue::Number(value.parse().ok()?),
                "B" => PropValue::YesNo(value == "1"),
                "D" => PropValue::Date(value.to_owned()),
                _ => PropValue::Text(value.to_owned()),
            };
            Some(Property {
                product: product.to_owned(),
                name: name.to_owned(),
                value,
            })
        })
        .collect()
}

/// The paths the header hides inside subassemblies: (assembly product, positions from it down).
pub fn hidden_inside(text: &str) -> Vec<(String, Vec<usize>)> {
    header_items(text, HIDDEN_INSIDE)
        .filter_map(|f| {
            let (a, rest) = f.split_first()?;
            let path: Option<Vec<usize>> = rest.iter().map(|x| x.parse().ok()).collect();
            let path = path?;
            (path.len() >= 2).then(|| ((*a).to_owned(), path))
        })
        .collect()
}

/// The occurrence flags a text made by [`step_text`] carries.
pub fn occurrence_flags(text: &str) -> Vec<OccurrenceFlags> {
    header_items(text, OCCURRENCE)
        .filter_map(|f| {
            let (assembly, component, name, grounded, visible, suppressed) = match f[..] {
                [a, c, n, g, v] => (a, c, n, g, v, "0"),
                [a, c, n, g, v, s] => (a, c, n, g, v, s),
                _ => return None,
            };
            Some(OccurrenceFlags {
                assembly: assembly.to_owned(),
                component: component.to_owned(),
                name: name.to_owned(),
                grounded: grounded == "1",
                visible: visible == "1",
                suppressed: suppressed == "1",
            })
        })
        .collect()
}

/// The product the text stands for (its `FILE_NAME`).
pub fn top_product(text: &str) -> Option<String> {
    let at = text.find("FILE_NAME('")? + "FILE_NAME('".len();
    let rest = &text[at..];
    Some(rest[..rest.find("',")?].replace("''", "'"))
}

/// Inventor's property names that are standard properties here (by label, spec 0.6b).
fn standard_key(name: &str) -> Option<&'static str> {
    use crate::document::iprops::STANDARD;
    let label = match name {
        "Catalog Web Link" => "WEB Link",
        "User Status" => "Status",
        "Date Checked" => "Checked Date",
        "Engr Approved By" => "Eng. Approved By",
        "Engr Date Approved" => "Eng. Approved Date",
        "Mfg Date Approved" => "Mfg. Approved Date",
        "Mfg Approved By" => "Mfg. Approved By",
        "Creation Time" => "Creation Date",
        "Cost" => "Estimated Cost",
        other => other,
    };
    STANDARD
        .iter()
        .find(|(_, _, l)| l.eq_ignore_ascii_case(label))
        .map(|(k, _, _)| *k)
}

/// Sets `props` from `list`: Inventor's standard properties into the standard ones, the rest as
/// custom properties (a value already there is replaced). Returns how many were set.
pub fn set_properties<'a>(
    props: &mut crate::document::iprops::IProperties,
    list: impl IntoIterator<Item = &'a Property>,
) -> usize {
    use crate::document::iprops::{CustomProperty, PropValue};
    let mut n = 0;
    for p in list {
        match standard_key(&p.name) {
            Some(key) => {
                let text = match &p.value {
                    PropValue::Text(t) | PropValue::Date(t) => t.clone(),
                    PropValue::Number(v) => v.to_string(),
                    PropValue::YesNo(b) => if *b { "Yes" } else { "No" }.to_owned(),
                };
                props.standard.insert(key.to_owned(), text);
            }
            None => {
                props.custom.retain(|c| c.name != p.name);
                props.custom.push(CustomProperty {
                    name: p.name.clone(),
                    value: p.value.clone(),
                });
            }
        }
        n += 1;
    }
    n
}

/// Puts what the header of `text` carries beyond STEP on the documents an assembly import made
/// (`made`: each document with the product it came from, [`crate::assembly::import::AssemblyImport::documents`]):
/// the products' properties (a part's material too, [`apply_material`]), and each assembly's occurrences' Grounded, Visible and Suppressed
/// flags, matched in order with the components the file lists (all or none for one assembly).
pub fn apply(
    text: &str,
    project: &mut crate::document::Project,
    made: &[(crate::document::DocumentId, String)],
) {
    let props = properties(text);
    let flags = occurrence_flags(text);
    for (id, product) in made {
        let Some(doc) = project.document_mut(*id) else {
            continue;
        };
        set_properties(
            &mut doc.properties,
            props.iter().filter(|p| &p.product == product),
        );
        if let crate::document::DocumentData::Part(part) = &mut doc.data {
            apply_material(part, &doc.properties, crate::materials::with_user());
        }
        let crate::document::DocumentData::Assembly(a) = &mut doc.data else {
            continue;
        };
        let mine: Vec<&OccurrenceFlags> = flags.iter().filter(|f| &f.assembly == product).collect();
        let same = mine.len() == a.occurrences.len()
            && mine
                .iter()
                .zip(&a.occurrences)
                .all(|(f, o)| o.name.starts_with(f.component.as_str()));
        if !same {
            continue;
        }
        for (f, o) in mine.iter().zip(a.occurrences.iter_mut()) {
            o.grounded = f.grounded;
            o.visible = f.visible;
            o.suppressed = f.suppressed;
        }
    }
    // Parts hidden inside subassemblies: positions turned into the ids of each level.
    for (product, path) in hidden_inside(text) {
        let Some((top, _)) = made.iter().find(|(_, p)| *p == product) else {
            continue;
        };
        let assembly_of = |id| match project.document(id).map(|d| &d.data) {
            Some(crate::document::DocumentData::Assembly(a)) => Some(a),
            _ => None,
        };
        let Some(first) = assembly_of(*top).and_then(|a| a.occurrences.get(path[0])) else {
            continue;
        };
        let (holder, mut doc) = (first.id, first.component);
        let mut ids = Vec::new();
        for &k in &path[1..] {
            let Some(o) = assembly_of(doc.document).and_then(|a| a.occurrences.get(k)) else {
                ids.clear();
                break;
            };
            ids.push(o.id);
            doc = o.component;
        }
        if ids.is_empty() {
            continue;
        }
        if let Some(crate::document::DocumentData::Assembly(a)) =
            project.document_mut(*top).map(|d| &mut d.data)
            && let Some(o) = a.find_mut(holder)
            && !o.hidden_inside.contains(&ids)
        {
            o.hidden_inside.push(ids);
        }
    }
}

/// The part's material from its properties' `Material` (Inventor's material name), when the
/// material library `lib` has one of that name ([`crate::materials::Library::material_like`]).
/// Returns the library's name set.
pub fn apply_material(
    part: &mut crate::part::PartDocument,
    props: &crate::document::iprops::IProperties,
    lib: &crate::materials::Library,
) -> Option<String> {
    use crate::document::iprops::PropValue;
    let name = props
        .custom
        .iter()
        .find_map(|c| match (&c.name[..], &c.value) {
            ("Material", PropValue::Text(t)) => Some(t.clone()),
            _ => None,
        })?;
    let m = lib.material_like(&name)?.name.clone();
    part.set_material(Some(&m), lib).ok()?;
    Some(m)
}

/// The properties of the product `text` stands for, onto `props` (a part opened from an
/// Inventor file). Returns how many were set.
pub fn apply_top(text: &str, props: &mut crate::document::iprops::IProperties) -> usize {
    let Some(top) = top_product(text) else {
        return 0;
    };
    let all = properties(text);
    set_properties(props, all.iter().filter(|p| p.product == top))
}

/// Whether this build reads Inventor files.
pub const AVAILABLE: bool = cfg!(feature = "inventor");

/// Where an assembly's missing files are looked for after their stored path and the assembly's
/// folder: a design project and the folder its relative paths count from (spec 0.6a).
pub type Search<'a> = Option<(&'a crate::document::design_project::DesignProject, &'a Path)>;

/// The STEP text of an Inventor file `path` whose bytes are `bytes` (a part or an assembly; an
/// assembly's own files are read from disk: their stored path, next to the assembly, then the
/// folders of `search`).
pub fn step_text(path: &Path, bytes: &[u8], search: Search) -> Result<String, String> {
    #[cfg(feature = "inventor")]
    {
        let name = path.display().to_string();
        match crate::diagnostics::crash::guard(|| imp::file_text(path, bytes, search)) {
            Ok(r) => r,
            Err(_) => Err(format!("{name}: internal error in the Inventor reader")),
        }
    }
    #[cfg(not(feature = "inventor"))]
    {
        let _ = (bytes, search);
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

    use super::step_out::{self, Writer, real};
    use super::{HIDDEN_INSIDE, NOTE, OCCURRENCE, PROPERTY, escaped};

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

    /// An occurrence ready to write: name, product, placement, [grounded, shown, suppressed], key.
    type PlacedOcc = (String, Product, usize, [bool; 3], Option<u32>);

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
        /// Header lines beyond the notes (properties, occurrence flags).
        extra: Vec<String>,
        /// Each product's name by its definition.
        names: HashMap<usize, String>,
        /// Each assembly product's occurrences by definition: (key, position, the product placed).
        keys: HashMap<usize, Vec<(u32, usize, usize)>>,
        /// The design project a missing file is looked for in.
        search: Option<(crate::document::design_project::DesignProject, PathBuf)>,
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

    /// A product's name as the text's reader gives it back (what `quoted` keeps).
    fn plain(s: &str) -> String {
        quoted(s).replace("''", "'")
    }

    pub(super) fn file_text(
        path: &Path,
        bytes: &[u8],
        search: super::Search,
    ) -> Result<String, String> {
        let mut d = Doc::new();
        d.search = search.map(|(p, b)| (p.clone(), b.to_path_buf()));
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
                extra: Vec::new(),
                names: HashMap::new(),
                keys: HashMap::new(),
                search: None,
            }
        }

        fn finish(self, name: &str) -> String {
            let mut head = String::new();
            for n in &self.notes {
                let _ = writeln!(head, "{NOTE}{} */", n.replace("*/", "* /"));
            }
            for l in &self.extra {
                let _ = writeln!(head, "{l}");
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
            if let Ok(p) = &p {
                self.properties(p.pd, &f);
            }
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
            self.names.insert(pd, plain(name));
            Product { pd, sr, origin }
        }

        /// The header lines of the properties of the file `f`, read into product `pd`.
        fn properties(&mut self, pd: usize, f: &IptFile) {
            use mitcad_ipt::props::{Value, filetime_date};
            let Some(product) = self.names.get(&pd).cloned() else {
                return;
            };
            let mut line = |name: &str, v: &Value| {
                let (kind, value) = match v {
                    Value::Text(t) if !t.trim().is_empty() => ("T", t.trim().to_owned()),
                    Value::Int(i) => ("N", i.to_string()),
                    Value::Real(r) => ("N", r.to_string()),
                    Value::Bool(b) => ("B", if *b { "1" } else { "0" }.to_owned()),
                    // 1601-01-01 is Inventor's "no date".
                    Value::FileTime(t) if *t > 864_000_000_000 => match filetime_date(*t) {
                        Some(d) => ("D", d),
                        None => return,
                    },
                    _ => return,
                };
                self.extra.push(format!(
                    "{PROPERTY}{}\t{}\t{kind}\t{} */",
                    escaped(&product),
                    escaped(name),
                    escaped(&value)
                ));
            };
            for (fmtid, ids) in KNOWN_PROPERTIES {
                if let Some(set) = f.property_set(fmtid) {
                    for (id, name) in ids {
                        if let Some(v) = set.values.get(id) {
                            line(name, v);
                        }
                    }
                }
            }
            // The user's own: the names a set's dictionary gives (the set listing the others names
            // them by their format ids in braces, which are not properties).
            for set in f.properties.iter().flat_map(|(_, sets)| sets) {
                for (id, name) in &set.names {
                    let name = name.trim();
                    if *id >= 2
                        && *id != SET_NAME
                        && !name.is_empty()
                        && !name.starts_with('{')
                        && let Some(v) = set.values.get(id)
                    {
                        line(name, v);
                    }
                }
            }
        }

        fn part(&mut self, path: &Path, f: &IptFile) -> Result<Product, String> {
            let name = stem(path);
            let records = f
                .brep_records()
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let hidden: Vec<[[f64; 3]; 2]> = f.hidden_ranges().unwrap_or_default();
            let looks = Looks::read(f);
            let mut bodies: Vec<Body> = Vec::new();
            let mut colors: Vec<BodyLook> = Vec::new();
            for (i, r) in mitcad_ipt::read_bodies(&records).into_iter().enumerate() {
                let place = records.get(i).map(|r| r.place()).unwrap_or_default();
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
                            colors.push(looks.of(&format!("{place}/{}", b.record)));
                            bodies.push(b.body);
                        }
                    }
                    Err(e) => self.notes.push(format!("{name}: {e}")),
                }
            }
            Ok(self.bodies_product(&name, &bodies, &colors))
        }

        /// A part product holding `bodies`, each with its colours (`colors`, by index; missing =
        /// none).
        fn bodies_product(&mut self, name: &str, bodies: &[Body], colors: &[BodyLook]) -> Product {
            let mut solids = Vec::new();
            let mut surfaces = Vec::new();
            for (k, b) in bodies.iter().enumerate() {
                let label = format!("Solid{}", k + 1);
                let look = colors.get(k).cloned().unwrap_or_default();
                let items = step_out::body(&mut self.w, b, &label, &look.faces, &mut self.notes);
                if let Some(c) = look.color {
                    for &item in items.solids.iter().chain(&items.surfaces) {
                        self.w.styled(item, c);
                    }
                }
                let lost = look.own.saturating_sub(items.painted);
                if lost > 0 {
                    self.notes.push(format!(
                        "{name}: {lost} face(s) with an appearance of their own come in in the body's colour"
                    ));
                }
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
            let (hidden, inside) = hidden_keys(f);
            let suppressed = suppressed_keys(f, &a);
            // The components first (each file once), then this product's placements.
            let mut placed: Vec<PlacedOcc> = Vec::new();
            for o in &a.occurrences {
                let r = o.reference.and_then(|id| a.reference(id));
                let oname = o.name(r);
                // Without a key it has no placement either (older files).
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
                let search = self.search.as_ref().map(|(p, b)| (p, b.as_path()));
                let Some(file) = locate(&r.path, r.file_name(), dir, search) else {
                    let more = if search.is_some() {
                        " and in the design project's folders"
                    } else {
                        ""
                    };
                    self.notes.push(format!(
                        "{name}: {oname}: {} not found (looked at its stored path, next to the assembly{more}); left out",
                        r.file_name()
                    ));
                    continue;
                };
                let Some(child) = self.file(&file, None, depth + 1)? else {
                    continue;
                };
                let m = o.transform.unwrap_or(IDENTITY);
                let axis = self.placement(&name, &oname, &m);
                let shown = !o.hidden() && !o.key.is_some_and(|k| hidden.contains(&k));
                let off = o.key.is_some_and(|k| suppressed.contains(&k));
                placed.push((oname, child, axis, [o.grounded(), shown, off], o.key));
            }
            let origin = self.w.axis([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
            let axes: Vec<usize> = placed.iter().map(|p| p.2).collect();
            let me = self.product(&name, origin, &axes);
            let asm_name = plain(&name);
            let mine: Vec<(u32, usize, usize)> = placed
                .iter()
                .enumerate()
                .filter_map(|(k, p)| Some((p.4?, k, p.1.pd)))
                .collect();
            // A key path hidden from here: the positions of each level.
            for keys in &inside {
                let mut level = &mine;
                let mut at = Vec::new();
                for (i, k) in keys.iter().enumerate() {
                    let Some(&(_, pos, pd)) = level.iter().find(|x| x.0 == *k) else {
                        at.clear();
                        break;
                    };
                    at.push(pos.to_string());
                    if i + 1 < keys.len() {
                        match self.keys.get(&pd) {
                            Some(l) => level = l,
                            None => {
                                at.clear();
                                break;
                            }
                        }
                    }
                }
                if at.is_empty() {
                    self.notes.push(format!(
                        "{name}: a part hidden inside a subassembly was not found; shown"
                    ));
                    continue;
                }
                self.extra.push(format!(
                    "{HIDDEN_INSIDE}{}\t{} */",
                    escaped(&asm_name),
                    at.join("\t")
                ));
            }
            self.keys.insert(me.pd, mine);
            for (oname, child, axis, [grounded, visible, off], _) in placed {
                let component = self.names.get(&child.pd).cloned().unwrap_or_default();
                self.extra.push(format!(
                    "{OCCURRENCE}{}\t{}\t{}\t{}\t{}\t{} */",
                    escaped(&asm_name),
                    escaped(&component),
                    escaped(&oname),
                    u8::from(grounded),
                    u8::from(visible),
                    u8::from(off)
                ));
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

    /// Inventor's standard properties by property set and id (the sets' published ids; the
    /// names are Inventor's, mapped onto ours by `super::standard_key`).
    const KNOWN_PROPERTIES: [(&str, &[(u32, &str)]); 3] = [
        (
            INVENTOR_SUMMARY,
            &[
                (2, "Title"),
                (3, "Subject"),
                (4, "Author"),
                (5, "Keywords"),
                (6, "Comments"),
                (9, "Revision Number"),
            ],
        ),
        (
            INVENTOR_DOCUMENT_SUMMARY,
            &[(2, "Category"), (14, "Manager"), (15, "Company")],
        ),
        (
            mitcad_ipt::TRACKING_PROPERTIES,
            &[
                (4, "Creation Time"),
                (5, "Part Number"),
                (7, "Project"),
                (9, "Cost Center"),
                (10, "Checked By"),
                (11, "Date Checked"),
                (12, "Engr Approved By"),
                (13, "Engr Date Approved"),
                (17, "User Status"),
                (20, "Material"),
                (23, "Catalog Web Link"),
                (29, "Description"),
                (30, "Vendor"),
                (34, "Mfg Approved By"),
                (35, "Mfg Date Approved"),
                (41, "Designer"),
                (42, "Engineer"),
                (43, "Authority"),
                (55, "Stock Number"),
            ],
        ),
    ];

    /// Inventor's Summary Information and Document Summary Information as its files store them
    /// (format ids of its own, not the system's).
    const INVENTOR_SUMMARY: &str = "3d38de39-0588-4c14-bb37-18f4d5dd31c7";
    const INVENTOR_DOCUMENT_SUMMARY: &str = "8cf58000-da66-4ae6-8ff0-7b58406fb049";
    /// The name every set gives itself in its dictionary (not a property).
    const SET_NAME: u32 = 255;

    /// The design view segment of an assembly: its view representations.
    const VIEW_SEGMENT: &str = "DesignViewSegment";
    /// The record naming the active view representation.
    const VIEW_ACTIVE: [u8; 16] = mitcad_ipt::dc::type_id("eac28f32d144c53ef05abeb87d4aabca");
    /// A view representation (its name, then references to its overrides).
    const VIEW_REP: [u8; 16] = mitcad_ipt::dc::type_id("41a2c29dd211cc99a0002aa976d456c9");
    /// A view representation's hidden occurrence: a list of one entry whose last u32 is the
    /// occurrence's key.
    const VIEW_HIDDEN: [u8; 16] = mitcad_ipt::dc::type_id("2123c271d21187a9a0002ea976d456c9");

    /// The records `bytes` refers to (`0x8000_0000 | n` names record `n - 1`).
    fn refers(bytes: &[u8], len: usize) -> Vec<usize> {
        bytes
            .windows(4)
            .filter_map(|w| {
                let v = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
                let n = (v & 0x7fff_ffff) as usize;
                (v & 0x8000_0000 != 0 && (1..=len).contains(&n)).then(|| n - 1)
            })
            .collect()
    }

    /// The keys of the occurrences the assembly's active view representation hides (Inventor
    /// keeps visibility there, not in the occurrence's record). Nested paths (a list of more
    /// than one entry) are left out.
    fn hidden_keys(f: &IptFile) -> (std::collections::HashSet<u32>, Vec<Vec<u32>>) {
        let mut out = std::collections::HashSet::new();
        let mut inside = Vec::new();
        let Ok(Some(d)) = f.segment_records(VIEW_SEGMENT) else {
            return (out, inside);
        };
        let n = d.len();
        let reps: Vec<usize> = d.of_type(&VIEW_REP).collect();
        let active = d
            .of_type(&VIEW_ACTIVE)
            .flat_map(|i| refers(d.bytes(i), n))
            .find(|r| reps.contains(r))
            .or_else(|| (reps.len() == 1).then(|| reps[0]));
        let Some(view) = active else {
            return (out, inside);
        };
        let u32_at = |b: &[u8], at: usize| {
            b.get(at..at + 4)
                .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
        };
        for r in refers(d.bytes(view), n) {
            if d.type_of(r) != Some(&VIEW_HIDDEN) {
                continue;
            }
            let b = d.bytes(r);
            // Header (6 bytes), list marker, the path's length, two u32, the keys from the
            // assembly down (one: its own occurrence; more: a part inside a subassembly).
            if u32_at(b, 6) != Some(0x3000_0002) {
                continue;
            }
            let Some(len) = u32_at(b, 10).filter(|n| (1..=64).contains(n)) else {
                continue;
            };
            let path: Option<Vec<u32>> = (0..len as usize).map(|i| u32_at(b, 22 + 4 * i)).collect();
            match path {
                Some(p) if p.len() == 1 => {
                    out.insert(p[0]);
                }
                Some(p) => inside.push(p),
                None => {}
            }
        }
        (out, inside)
    }

    /// The keys of the occurrences the assembly suppresses: in the occurrence table of the
    /// `UFRxDoc` stream (file id, key, sequence, instance, then tagged properties) property 7 of
    /// the occurrence's entry is set.
    fn suppressed_keys(
        f: &IptFile,
        a: &mitcad_ipt::assembly::Assembly,
    ) -> std::collections::HashSet<u32> {
        let mut out = std::collections::HashSet::new();
        let Ok(data) = f
            .container
            .read_path(mitcad_ipt::assembly::REFERENCES_STREAM)
        else {
            return out;
        };
        let bound = 16 * a.occurrences.len() as u32 + 64;
        let u32_at = |at: usize| {
            data.get(at..at + 4)
                .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
        };
        // Each occurrence's entry: the last place its head stands (the file list before the
        // table can hold the same numbers).
        let mut heads: Vec<(usize, u32)> = Vec::new();
        for o in &a.occurrences {
            let (Some(key), Some(file), Some(inst)) = (o.key, o.reference, o.instance) else {
                continue;
            };
            let at = (0..data.len().saturating_sub(16)).rev().find(|&at| {
                u32_at(at) == Some(file)
                    && u32_at(at + 4) == Some(key)
                    && u32_at(at + 8).is_some_and(|s| (1..=bound).contains(&s))
                    && u32_at(at + 12) == Some(inst)
            });
            if let Some(at) = at {
                heads.push((at, key));
            }
        }
        heads.sort_unstable();
        const TAG: [u8; 7] = [1, 7, 1, 0, 0, 0, 7];
        for (k, &(at, key)) in heads.iter().enumerate() {
            let stop = heads.get(k + 1).map_or(data.len(), |h| h.0);
            let entry = &data[at + 16..stop.max(at + 16)];
            if let Some(i) = entry.windows(TAG.len()).position(|w| w == TAG)
                && entry.get(i + TAG.len()).is_some_and(|&v| v != 0)
            {
                out.insert(key);
            }
        }
        out
    }

    /// A body's appearance: its colour, and its faces of a colour of their own (a point inside
    /// each, mm in the part's coordinates, and the colour) with how many faces the file says.
    #[derive(Clone, Debug, Default)]
    struct BodyLook {
        color: Option<[f64; 3]>,
        faces: Vec<([f64; 3], [f64; 3])>,
        own: usize,
    }

    /// The appearances of a part's bodies, by body source.
    struct Looks {
        bodies: HashMap<String, BodyLook>,
    }

    impl Looks {
        fn read(f: &IptFile) -> Self {
            let mut bodies = HashMap::new();
            let Some(data) = mitcad_ipt::appearance::read(f) else {
                return Self { bodies };
            };
            let assets = data.assets.unwrap_or_default();
            // An appearance's colour by its display name and asset id.
            let color_of = |display: Option<&str>, asset: Option<&str>| {
                // Inventor's own default appearance is no colour of the body's.
                if display == Some("Default") {
                    return None;
                }
                let id = asset?;
                let def = assets.iter().find(|d| d.id.as_deref() == Some(id))?;
                asset_color(def.properties.as_ref()?)
            };
            for b in data.bodies.unwrap_or_default() {
                let Some(source) = b.source.clone() else {
                    continue;
                };
                let mut look = BodyLook {
                    color: b
                        .appearance
                        .as_ref()
                        .and_then(|a| color_of(a.display.as_deref(), a.asset.as_deref())),
                    ..BodyLook::default()
                };
                for f in b.faces.iter().flatten() {
                    look.own += f.faces.as_ref().map_or(1, Vec::len);
                    let color = f
                        .appearance
                        .as_ref()
                        .and_then(|a| color_of(a.display.as_deref(), a.asset.as_deref()))
                        .or_else(|| {
                            f.color
                                .map(|c| [c[0], c[1], c[2]].map(|v| v.clamp(0.0, 1.0)))
                        });
                    let Some(color) = color else { continue };
                    for fp in f.faces.iter().flatten() {
                        // The point inside the face, cm.
                        if let Some(p) = fp.point_on_face {
                            look.faces.push((p.map(|v| v * 10.0), color));
                        }
                    }
                }
                bodies.insert(source, look);
            }
            Self { bodies }
        }

        fn of(&self, source: &str) -> BodyLook {
            self.bodies.get(source).cloned().unwrap_or_default()
        }
    }

    /// An appearance asset's diffuse colour (RGB 0..1).
    fn asset_color(p: &std::collections::BTreeMap<String, serde_json::Value>) -> Option<[f64; 3]> {
        [
            "generic_diffuse",
            "surface_albedo",
            "opaque_albedo",
            "metal_f0",
            "layered_diffuse",
        ]
        .iter()
        .find_map(|k| {
            let a = p.get(*k)?.as_array()?;
            let c: Vec<f64> = a
                .iter()
                .take(3)
                .filter_map(serde_json::Value::as_f64)
                .collect();
            (c.len() == 3).then(|| [c[0], c[1], c[2]].map(|v| v.clamp(0.0, 1.0)))
        })
    }

    const IDENTITY: [[f64; 4]; 4] = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];

    /// A referenced file: its stored path, else a file of its name next to the assembly, else
    /// the first the design project's folders give (its workspace and libraries, by the stored
    /// path's folders below them and by name: `DesignProject::link_candidates`).
    pub(super) fn locate(
        stored: &str,
        file_name: &str,
        dir: &Path,
        search: Option<(&crate::document::design_project::DesignProject, &Path)>,
    ) -> Option<PathBuf> {
        let p = PathBuf::from(stored.replace('\\', std::path::MAIN_SEPARATOR_STR));
        if !stored.is_empty() && p.is_file() {
            return Some(p);
        }
        let near = dir.join(file_name);
        if near.is_file() {
            return Some(near);
        }
        let (project, base) = search?;
        let wanted = if stored.is_empty() {
            PathBuf::from(file_name)
        } else {
            p
        };
        project
            .link_candidates(base, &wanted)
            .into_iter()
            .find(|c| {
                c.file_name()
                    .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(file_name))
            })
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
        d.bodies_product(name, bodies, &[]);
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
    fn a_missing_file_is_found_in_the_design_projects_folders() {
        use crate::document::design_project::DesignProject;
        let root = std::env::temp_dir().join(format!("cc-inv-locate-{}", std::process::id()));
        let lib = root.join("lib").join("plates");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::create_dir_all(root.join("asm")).unwrap();
        std::fs::write(lib.join("plate.ipt"), b"x").unwrap();
        let stored = "Z:\\nowhere\\plate.ipt";
        let dir = root.join("asm");
        assert_eq!(super::imp::locate(stored, "plate.ipt", &dir, None), None);
        let project = DesignProject {
            workspace: "lib".into(),
            unique_names: true,
            ..DesignProject::new("Probe")
        };
        let found = super::imp::locate(stored, "plate.ipt", &dir, Some((&project, &root)));
        assert_eq!(found, Some(lib.join("plate.ipt")));
        // Next to the assembly wins over the project.
        std::fs::write(dir.join("plate.ipt"), b"y").unwrap();
        let near = super::imp::locate(stored, "plate.ipt", &dir, Some((&project, &root)));
        assert_eq!(near, Some(dir.join("plate.ipt")));
        let _ = std::fs::remove_dir_all(&root);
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
