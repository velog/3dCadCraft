# CLAUDE.md — working on 3DCadCraft

Guide for Claude (and humans) developing this repository. **Keep it current:** when
you add a module, change a rule, hit a non-obvious pitfall or finish a roadmap step,
update this file in the same change. Short and true beats long and stale.

## Project in one paragraph

3DCadCraft is an open-source parametric 3D CAD system in pure Rust (alternative to
Autodesk Inventor). Clean-room B-Rep kernel, 2D constraint solver, single-file
projects (`.3dcadcraft`), egui + wgpu desktop UI that mirrors Inventor's layout for
easy migration, and (planned) a JSON-RPC/MCP API so AI agents can drive it headless.
Inventor 2027 is the **functional** reference; never copy Autodesk text, code, icons
or file formats.

## Communication

- The project owner writes in **Bulgarian** — answer the owner in Bulgarian.
- Everything in the repository is **English**: code, identifiers, comments, rustdoc, commit
  messages and every file in `docs/` (the project is public; contributors are not expected to
  read Bulgarian). Bulgarian appears only in the app's UI translation (`gui/i18n.rs`, `bg`
  names in `gui/commands.rs`) and in the Bulgarian section of the README.
- The owner validates work **visually in the running app**, not only by tests: every
  user-facing feature must be reachable in the GUI and checked there (see
  [Visual testing](#visual-testing)).
- **UI/UX review**: `.claude/skills/cad-ux-review` (Inventor persona, `0-ui.md`, screenshots) on top of the copied
  `nielsen-heuristics-audit` and `cognitive-walkthrough` skills (MIT, ATTRIBUTION.md). Run it after rule 15's interface
  and before reporting UI work done (rule 16). Copied skills are never edited; our changes go into `cad-ux-review`.

## Commands

```bash
cargo build                                   # GUI binary target/debug/3dcadcraft
cargo test --no-default-features              # all tests, no graphics stack (fast)
cargo test                                    # same + GUI-module tests
cargo clippy --all-targets                    # must be warning-free
cargo fmt                                     # rustfmt defaults (run before finishing)
cargo doc --no-default-features               # must be warning-free
cargo xtask quick                             # before a commit: fmt, clippy, all but the heavy tests (~40 s–3 min)
cargo xtask heavy                             # heavy unit tests, medium and timed integration tests (idle machine)
cargo xtask ci                                # every check once (quick + heavy + docs): before a push; docs/TESTING.md
cargo xtask oracle                            # reference cases table (tests/oracle/)
git tag v0.1.0 && git push origin v0.1.0     # release: .github/workflows/release.yml builds Windows + Linux, publishes a pre-release
cargo run -- path/to/project.3dcadcraft       # open a project
CADCRAFT3D_DEMO=slot cargo run                # start with a demo sketch (rectangle|slot|tangents|lines|revolve)
cargo run --example make_project -- /tmp/b.3dcadcraft   # build a project via the API
cargo run --example replay -- session-…-journal.jsonl   # replay a user's action journal
```

Names: product **3DCadCraft**, binary `3dcadcraft`, Rust package/lib **`cadcraft3d`**
(Cargo forbids a leading digit), project files `*.3dcadcraft`.

## Architecture (src/)

Two packages over one `src/` folder: `cadcraft3d-core` (`crates/core/Cargo.toml`, root `src/core_lib.rs`) is everything below the GUI; the root package `cadcraft3d` (`src/lib.rs`) re-exports its modules and adds `gui` and the binary, so `crate::part::…` and `cadcraft3d::part::…` work everywhere. An edit in `src/gui` recompiles only the root package. What the GUI calls in the core must be `pub`, not `pub(crate)`. Unit tests of the core run from `crates/core` (a relative path or `CARGO_MANIFEST_DIR` in them starts there).

| Module | Responsibility | Key types |
|---|---|---|
| `kernel` | B-Rep geometry + topology, validation, tessellation (`mesh.rs`), queries & persistent names (`query.rs`), extrude, revolve (`revolve.rs`), BSP CSG on tagged polygons (`csg.rs`), polygons ↔ B-Rep and Booleans (`facet.rs`), exact kernel boundary (`exact.rs`: SolidCraft/truck → our B-Rep; guided lofts — rails, centre line, Area Loft, conditions, map points, Closed Loop — as stations in `exact/loft.rs`; surface bodies and Split by a surface in `exact/sheet.rs`) | `BRep`, `Curve`, `Surface`, `Plane`, `Face`, `Tolerance`, `BoolOp` |
| `sketch` | 2D sketch on a plane (dimension names/equations/tolerances in `dimparam.rs`): points, lines, circles, arcs, CV splines, styles (construction/centerline), ~20 constraint/dimension kinds, driven dims, Levenberg solver with DOF/redundancy analysis; composite shapes (`shapes.rs`), Modify ops (`modify.rs`: trim/extend/split/offset/move/copy/rotate/mirror/scale/stretch), 2D fillet/chamfer (`corner.rs`), associative rectangular/circular patterns (`pattern.rs`), profiles/regions (`profile.rs`: `Sketch::regions`), per-geometry DOF analysis (`dof_analysis`); Sketch Doctor (`doctor.rs`, spec 1.9a: `diagnose` → `Problem`s with `Treatment`s, `treat` checked like a constraint commit (rule 5), `fix_all_safe`, `open_ends`; GUI `gui/sketch_doctor.rs`: panel, highlight, open-end markers, the no-profile note) | `Sketch`, `Constraint`, `Shape`, `SolveReport`, `DofAnalysis`, `Problem` |
| `part` | part environment (primitives Box/Cylinder/Sphere/Torus as sketch + Extrude/Revolve in `primitive.rs`; Project Geometry of other sketches' points/curves and model vertices / edges / faces in `link.rs` (`GeometryLink`, `PartSketch::links`), Project Cut Edges / Project Flat Pattern in `cut_edges.rs`; work planes/axes/points/UCS in `work.rs`, curved-face geometry in `work/surf.rs`; history editing in `history.rs`: End of Part, `insert_feature`, reorder with dependency checks, Suppress, Delete options, Rename): features → body (Box, Extrude `extrude.rs`, Revolve `revolve.rs`, Sweep `sweep.rs` and Loft `loft.rs` (paths `PathRef`), Coil `coil.rs`, Rib / Web `rib.rs`, Shell `shell.rs`, Face Draft `draft.rs`, Rectangular/Circular Pattern and Mirror of features or solids `pattern.rs`, Hole and Thread `hole.rs` (standards tables `standards.rs`, `data/standards/*.csv`), Combine `combine.rs`, Split `split.rs`; `boolean.rs`: Operation/Output applied at regeneration), sketches with placement (plane + coordinate system), projections, associativity, Redefine, Edit Coordinate System; parameters (`expr.rs` unit-aware expressions, `params.rs` model/user parameter table) | `PartDocument`, `PartSketch`, `ExtrudeFeature`, `RevolveFeature`, `PatternFeature`, `Operation`, `UserParam` |
| `sheet_rules` | sheet metal rules as a spreadsheet table (spec 5.6 §3.1a): built-in `data/sheet_metal/rules.csv` + the user's `sheet_metal/rules.csv` next to the material library (same name replaces); columns by header, `,` / `;` / tab with a decimal comma, quoted cells, BOM, sizes as expressions of `T`; `ensure_user_file` writes the built-in table in the system's list separator (Windows `sList`), `open_in_default_app`; a part keeps the values + `SheetMetalDefaults::rule`; GUI in `sm_defaults_window` | `RuleLibrary`, `SheetRule` |
| `materials` | material/appearance libraries: built-in CSV (`data/materials/materials.csv`, `data/appearances/appearances.csv`, `include_str!`) + user CSVs in `user_dir()` (`%APPDATA%\3dcadcraft\materials`), same name overrides | `Material`, `Appearance`, `Library` |
| `part::appearance`, `part::physical` | part material/appearance, overrides by persistent name (`Looks`: bodies, features, faces + hint), document copies, precedence Face > Feature > Body > Part > Material (`Resolver`), Clear/Purge/Update; Physical Properties from the display triangles (mass, COG, inertia) | `Looks`, `LookTarget`, `Resolver`, `physical_properties` |
| `part::hole`, `part::standards` | Hole and Thread (`Feature::Hole` / `Feature::Thread`): `HoleSpec` (type, seat, termination, drill point, thread, fastener), notes for drawings (`note()`), `HoleInstance` + `group_holes` (`PartDocument::holes`, `hole_groups`); Slot = a Hole whose `HoleSpec::slot` is set (`SlotSpec`, revision 73, id `Slot<N>`, `convert_to_slot`): the hole's tool profiles carried round an oblong / rectangle by `kernel::exact::slot_tool` (prisms + tapered prisms glued), sharp corners take no seat / angled end mill (`HoleSpec::effective`); cosmetic-thread display mesh `ThreadBands` (texture sleeves); standards tables `data/standards/*.csv` (built in, user override folder) | `HoleFeature`, `HoleSpec`, `ThreadSpec`, `ThreadFeature`, `ThreadBands`, `Standards` |
| `part::measure` | Measure (GUI-free): one item → length / radius / area / volume / position, two → minimum distance (closest pair with box pruning, adapted from SolidCraft `measure_sel.rs`), centre distance, angle; exact for lines, circles (pieces of one circle measured whole), planes, cylinders; window in `gui/measure.rs` | `Target`, `Item`, `Measurement` |
| `part::thumbnail` | preview picture saved with a project: software renderer of the display triangles + edges (iso or the camera's direction, fitted, 256² RGBA, 2× supersampled), PNG encode/decode; written by `CadCraftApp::thumbnail_png` on save, shown in the Open dialog's preview pane | `Scene`, `render`, `png` |
| `part::export` | File → Export: binary STL, STEP (from `PartDocument::exact_bodies` via `kernel::exact::step_text`), GLB, IGES (`kernel::exact::iges_text`); `examples/export.rs` CLI. Import reads IGES through `part::import::source_text` (`SourceKind`: the kernel restates IGES as STEP, which is embedded) | `ExportFormat`, `ExportMesh`, `SourceKind` |
| `sketch::dxf`, `gui::insert_dxf` | Insert AutoCAD File (spec 1.11a): DXF reader (layers, `$INSUNITS`, blocks with arrays / nesting / layer 0, bulges, ellipses in conjugate form, splines with knots / weights, TEXT / MTEXT, DWG named), `Sketch::insert_dxf` (ends joined, own-kind splines exact, others through points); drawing DXF export `drawing::dxf_out::sheet` (R12, a layer per `Prim::Pen` layer), PAT hatch patterns `drawing::pat` (families copied into `HatchStyle::families`); 3MF read / write `part::threemf` | `DxfDrawing`, `InsertOptions`, `HatchFamily`, `Object3mf` |
| `kernel::exact::distance` | mesh distances and two-mesh comparison through SolidCraft geom's `mesh_distance` / `compare` (BVH, exact triangle–triangle): Measure's minimum distance between faces / bodies; `compare` for version compare (regions of material only one side has, volumes) | `Triangles`, `Closest`, `Comparison` |
| `assembly::dynamics` | Dynamic Simulation (spec 7.2), GUI-free: occurrences + joints + Physical Properties → SolidCraft's multibody solver (`vendor/solidcraft-dynamics`); `simulate`, `simulate_in`, sample `pendulum`; the second joint origin's z is turned round unless `aligned` (the solver's frames coincide) | `Settings`, `Run`, `Sample`, `JointSpring`, `Load` |
| `part::face_export` | Export Face As (spec 7.7 §3a): planar faces (one or several parallel, by name) → `FaceOutline` of 2D loops seen from outside (lines / arcs exact, splines as points; shared edges dropped, coincident loops once, holes by nesting, moved to positive coordinates) → DXF R12 (closed POLYLINEs with bulges, CIRCLE; layers OUTER / INNER) or SVG in mm; GUI: the planar face's right-click menu and File › Export Face As (`FXF`) in `gui/sel_menu.rs` | `FaceOutline`, `Loop2`, `Seg`, `FaceFormat` |
| `part::import` | Import of STEP (spec 7.7a, `BodyOp::Import`, format revision 42): Inventor `.ipt` / `.iam` are `SourceKind::Inventor`: `part::inventor` restates a part's stored bodies, or an assembly's tree with its linked files read from disk, as STEP text through MitCad's readers (`vendor/mitcad`, the core's feature `inventor`; `inventor/step_out.rs` writes the neutral B-rep), what it cannot bring over as header comments read by `inventor::notes`, properties and Grounded / Visible / Suppressed flags as header lines `inventor::apply` puts on the documents `AssemblyImport::documents` lists (`apply_top` for a part; the Material property onto our library through `apply_material`), visibility from the active view representation (a part hidden inside a subassembly from the top: `Occurrence::hidden_inside`, id paths from that occurrence down, honoured by `tree::leaves` and the browser's nested rows) and suppression from the `UFRxDoc` occurrence table (never from the occurrence record's flags, which Inventor 2027 leaves alone), body and face colours as STEP styles (a face found by its stored inside point, `step_out::face_at`; per-part texts of an assembly keep their styled items), missing linked files looked for in the active design project (`source_text_in`) (no format revision); the file's text embedded in the feature (`Arc<str>`), bodies from `kernel::exact::step_bodies` (vendor `step_in` reader) named `Import1`, `Import1#2`…, faces `<body>:F<STEP face entity>`; GUI `gui/import.rs` (the planned Import panel's Browse / OK, File → Open of `.step`); `examples/step_info.rs`; assemblies in `assembly::import` (one document per product, each part embedding only its solids' entities cut out of the source text — never re-export imported bodies through the kernel: it lost faces of supplier files); Reference Model = `ImportOp::link` (`SourceLink`: absolute, or relative to the file holding it after Pack and Go; read it only through `locate(owner)`), Update (`ImportOp::updated`) matches faces by geometry into `keep` (entity → old entity), the QAT Update button polls the files every 2 s; an assembly opened from STEP keeps `AssemblyDocument::import` (`AsmSource`: the top's link, the occurrences that came from the file) and `assembly::import::update_project` walks the old and new trees by occurrence name (parts' faces by geometry, ids kept, the user's own occurrences untouched), on a worker thread with a copy of the design file; `ImportOp::found` = the file's body names / colours (never saved); meshes (STL / OBJ) are embedded as OBJ text (`mesh_text`, `ImportOp::is_mesh`) and built as mesh bodies (`exact::mesh_solid`; the display B-rep's `Solid::mesh` = triangles in one face with an empty loop, never validated) | `ImportOp`, `StepRead`, `AssemblyImport`, `SourceLink` |
| `part::recognize`, `gui::recognize` | Recognize Features of imported bodies (spec 7.7b; stage 1 holes, stage 2 rounds and chamfers in `recognize_blends.rs`, stage 3 pockets / slots / steps / bosses in `recognize_shapes.rs`: floors with walls along their normal up to one entry plane, open sides pushed out of the body, islands, through pockets, bosses; a sketch of the exact outline (shared points, H / V / tangent) + Extrude Cut / Join, the faces healed by the same Delete Face, else a fill / cut-off; pockets claim their corner rounds from stage 2; stage 4 the base in `recognize_base.rs`: a part of one imported solid, the body after the heal read as a prism along an origin axis or the direction of its walls (Extrude from the origin plane, a hidden offset work plane or a hidden Fixed one on its end) or a body of revolution about an origin axis or its circles' axis (meridian from the faces' triangles, a face's normals in the planes through the axis (`meridional`: a flat face's corners lie on a circle in (r, z) too), NURBS rims / seams read from their points, a face going all round a circle in the section = a whole circle (a ring, a torus patch and the rest round it), Revolve about a hidden Fixed work axis when off the origin); rounds and chamfers coaxial with a turned base go into its section (`release_turned`); blends hide a pocket from stage 3, so the shapes are read again on a healed copy (`shapes_after_blends`) and the Fillets are ordered and their edge faces mapped by place (`add_blends`), built on a copy without the Import, checked against the peeled body, the peeled face names mapped by place (`face_map`, `Found::renamed`) and the rest built on it; every recognised sketch dimensioned from the projected origin by `recognize_shapes.rs::dimension` (one rank pass `Sketch::independent_constraints` — `add_if_independent` per candidate took minutes on a 750-curve section — DOF 0, nothing redundant; values through `rounded`)): `find` grows each hole from an inner cylinder (a whole turn: a strip of a cylinder is a round) over the faces of revolution about its axis, read from their display triangles (`Piece`: bore, cone, flat), parses seat / bore / end into a `HoleSpec` (sizes matched to `part::standards`), groups equal holes per plane with a `Layout` (full or gapped grid, circle or arc with empty places = suppressed copies, Mirror of a half); rounds = cylinder / torus strips tangent to exactly two faces, chamfers = 4-sided planar strips between two planes meeting beyond them (setback ≤ half the face) or cone strips between a square plane and a coaxial cylinder (`cone_strip`), chained by size; a torus round rolling along a corner round of another size has it as a rail (`rolls_along`); `Found::items` = hole groups, blends, shapes, then the base; `propose` = per body one Delete Face with Heal of the items' faces + Hole (+ Pattern / Mirror: origin axes / planes, else the body's straight edges, Revolved Face axes, Midplane work planes, else hidden Fixed ones) and Fillet / Chamfer features (holes first, else blends first), accepted only when `verify` (volume, `exact::distance::compare` both ways) passes, item by item when all at once does not (a two-distance chamfer is tried both ways round); GUI the window from 3D Model › Create (`RG`), the Import's browser menu, a body's menu; OK through `part_job` | `Found`, `Item`, `FoundHole`, `HoleGroup`, `Layout`, `FoundBlend`, `FoundShape`, `Proposal` |
| `part::repair`, `gui::repair` | Repair Bodies (spec 7.7d, Inventor's repair environment as one planned panel whose tabs are its commands): `find_errors(&BRep, names)` → `BodyReport`s (Inventor's `Health` classes; findings by `ErrorKind` with edges as arena ids of the body checked, face names, place, size: gaps = a free edge's middle within `GAP_LIMIT` of a free edge of another vertex-connected loop or body, openings = the loops left, edges run twice one way, non-manifold edges, undrawable faces, tiny edges, Euler), `gaps_within` (Heal's Analyze), `stitch_op` (Stitch / Heal OK through `surface_commit`), `unstitch_op` (Copy Object with Delete Original), `transfer` (Copy Object + Stitch, two features in one `part_job`: `repair_ok`), `patch_op` / `extend_op`, `relabel`; bodies by `PartDocument::body_display_name` (the browser's name, also `item_label`); GUI `RepairPanel` in `PartDialog::repair`, rows lit only while `body_key` is the one found on (`repair_fresh`), marks drawn by `draw_repair_marks` | `BodyReport`, `Finding`, `ErrorKind`, `Health` |
| `part::derive` | Derive Part (spec 3.10 §3.5, T5): an Import whose STEP text is **generated** from a source part's exact bodies (`ImportOp::derive: Option<DeriveLink>`: source `DocRef`, style, filters, excluded bodies, scale, mirror, the source's `signature`); `add_derive`, `update_derive` (text again through `ImportOp::updated`: faces keep their names), `break_derive`; scale / mirror through `kernel::exact::similar`; GUI `gui/derive.rs` (Browse... = the Place window with `place_for_derive`, OK, `derive_follow` when a part is shown); sources are parts or assemblies (`DeriveSource`: parts with their placements); Make Part / Make Components in `assembly::make` (`make_part`, `make_components`, `update_derived` for every derived part of the file; GUI `gui/make.rs`, `make_follow` when a document is shown) | `DeriveLink`, `DeriveStyle`, `MirrorPlane`, `DeriveSource` |
| `part::simplify`, `kernel::exact::simplify` | Simplify (spec 2.18 part, 3.11 assembly, format revision 74): `SimplifySpec` (feature rules by kind and size, exclusions, envelopes, internal bodies, voids), `BodyOp::Simplify` at the history's end — the features its rules remove come from the history (`simplify_kind`) and are gathered into `cond_suppressed` by `evaluate_parameters` (`simplified_away`, like Suppress if); its own step `simplify_bodies`; `add_simplified_variant` = a new variant whose Simplify is active (the others suppress it); a linked part = `DeriveLink::simplify` (`simplify_assembly` for an assembly source, `DeriveSource::paths`), `assembly::make::simplified_part`; kernel side: `envelope`, `fill_voids`, `visible_from_outside` (14 directions); GUI `gui/simplify.rs` | `SimplifySpec`, `SimplifyOp`, `Envelope`, `Removal` |
| `assembly` | assemblies, step A1 (`docs/spec/3.1-assemblies.md`), GUI-free: `AssemblyDocument` place / names `Part:k` / ids (never reused, `fix_ids` on load) / remove, `move_by`, `rotate_about`, `PickMesh` (a part's triangles, local) and `pick` / `pick_among` (ray into each occurrence's frame; only `Occurrence::pickable` ones), boxes; `Occurrence` flags `suppressed` (out of view, picking, solver, BOM) / `enabled` / `transparent`; `interference.rs` Analyze Interference (BSP CSG of display triangles cut to the pair's common box; GUI `gui/interference.rs`: worker thread, result window, red volumes); `physical.rs` assembly Physical Properties (each part once, `MassProps::moved` per occurrence, shown in the part's Physical window and by View › Center of Gravity `draw_cog`); `pattern.rs` Pattern Component (Rectangular / Circular / At Placements layouts — Placements: a reference frame (plane, point, orientation) onto each picked place's frame, `places_from_picks` reads the Places picks, a lost place keeps its copies and makes the node sick through `place_report` → `AsmUi::pattern_health` (spec 3.7a); copies as occurrences placed after every solve; GUI `gui/asm_pattern.rs`: preview, browser node, Edit / Delete); GUI `gui/assembly.rs` (`AsmUi`: selection, Place / Free Move / Free Rotate, browser tree, Properties, scene); `looks.rs` appearance overrides per occurrence / feature / face (`Occurrence::looks`, copies in `AssemblyDocument::appearances`; face > feature > occurrence > the part's own), GUI `gui/asm_select.rs` (selection priorities `AsmPriority`: Component / Part select occurrences `AsmUi::sel`, Feature / Faces and Edges select `AsmUi::sub`; per-face tint and override via `material::add_part_meshes_with`; the QAT Appearance list in an assembly) | `Occurrence`, `PickMesh`, `Hit` |
| `drawing` | drawings, GUI-free (`docs/spec/4-drawings.md`): `DrawingDocument` (standard, sheets, views; ids never reused), view frames and projection (first / third angle, `ViewFrame::projected`), placing / aligning / deleting views; `sheet.rs` sheet sizes, border and title block as `Prim`s (one list for screen and export; a sheet's own border parameters `resources::ZoneParams` in `Sheet::border_params` — read the frame only through `sheet::frame` / `margins`, GUI `gui/drawing_resources.rs`, spec 4.13); `fields.rs` live fields of texts (`Piece`s, `<…>` tokens, `expand`; the GUI's Properties through `FieldProps`, the sheet's values inside `drawing`); drawing sketch texts `view_sketch::DrawingText` (GUI `gui/drawing_text.rs`); the user's title blocks `resources::Definition`s in `DrawingDocument::resources`, kept with their lower right corner at the origin, placed by name in `Sheet::title_def` — read the block's rectangle through `sheet::title_rect_in`, never `title_rect` (the standard's only); the user's borders `resources::BorderDef` (sheet mm as drawn, `zones` for a zone border) placed in `Sheet::border_def`, a title block's corner on `resources::title_anchor` (the border's connection points); model fields read `DrawingDocument::source_model` (`Sheet::source_view`, else the first view) and `CadCraftApp::model_properties` (linked files too), never `views.first()` with `document()`; parameters and physical fields only when a text uses them (`resources::model_value_fields`, mass cached per body in `DrwUi::physical`); dimension types of spec 4.14 (revision 69): every view point goes through `annot::point_in` / `dim_refs` (`PointRole::Mid`, `Quadrant`, `Tangent`, `Intersection` with `PointRef::other`), an arc's direction through `arc_sweep`; sketched symbols `AnnotationKind::Symbol(resources::PlacedSymbol)` (revision 67, pictures in `parts::Tables::symbols`, GUI `gui/drawing_symbols.rs`); `hlr.rs` hidden line removal on the display mesh with each piece's model edge (`part_model`, `ViewLines::edges`: names, exact circles); `annot.rs` dimensions / centre marks / centrelines / texts by (view, edge name), orphans; `render.rs` the sheet's display list; `pdf.rs` PDF via krilla; `style.rs` drawing styles (`DrawingStyles` in `DrawingDocument::styles`, defaults per standard, `look()` resolves the Object Defaults for `annot::resolve_with`); GUI `gui/drawing.rs` (`DrwUi`: sheet view, Drawing View / Edit Sheet dialogs, browser, Properties) and `gui/drawing_annot.rs` (annotation tools, picking, PDF window); `gui/drawing_orient.rs` the base view's preview in the Drawing View dialog (ViewCube, Custom View, corner scale, projected triangles; `ViewOrientation::Custom`, revision 27); `gui/drawing_planned.rs` every other Inventor drawing command as a dialog with OK disabled (data-driven `Planned::pages`, spec 4.7); `parts.rs` parts lists, balloons and their BOM tables; `dimtext.rs` Edit Dimension's text / precision / tolerance / inspection and the dimension label's layout (GUI `gui/drawing_dim.rs`), `fits.rs` ISO 286 limits and fits; `dimset.rs` baseline / chain / ordinate sets (revision 29; drawn by `annot::set_members` / `Draw::dim_set`, GUI `gui/drawing_dimset.rs`); `arrange.rs` Arrange Dimensions (GUI `gui/drawing_arrange.rs`); `hole_table.rs` hole tables over `ViewEdge::hole` keys (revision 32, GUI `gui/drawing_holetable.rs`); `chamfer_note.rs` chamfer notes from a chamfer edge + reference edge (revision 33, GUI `gui/drawing_chamfer.rs`); Break Out (`BreakOut` in `DrawingView::break_outs`, `hlr::OutCut` in `Aligned::outs` — a view with only break outs has `line` zero; To Hole = From Point at depth 0 + `hole` key; To Sketch = a plane through a line of another view, so `OutCut` cuts at `depth_at(q)` (affine), never a constant depth; the Break Out draft waits in `DrwSketch::parked` while its depth sketch is open; a suppressed break / break out is skipped by `lines_job` / `BreakMap::new`, which keeps the indices; GUI `gui/drawing_breakout.rs`, browser nodes in `drawing_tree`); `brk.rs` break views (`ViewBreak` in `DrawingView::breaks`, `apply` clips the lines, `BreakMap` in `ViewLines` / `Placement` shortens on the way to the sheet; GUI `gui/drawing_break.rs`); `view_sketch.rs` sketches in a view's plane (`ViewSketch`: a section line's sketch, its chain = the line; GUI `gui/drawing_sketch.rs`: the part sketch's `SketchTools` and `overlay` on the sheet through `overlay::Projector`; the user's own sketches are `view_sketch::DrawingSketch` in `Sheet::sketches` / `DrawingView::sketches`, drawn by `render::sketch_prims` on the Sketch Geometry layer, a sheet sketch edited as view `drawing_sketch::SHEET` (0) at an identity placement; Draft View = `ViewKind::Draft` (revision 65) with `DrawingDocument::draft_lines` as its lines, spec 4.12); `table.rs` general tables (Empty / CSV, cells copied) and `revision.rs` revision tables / tags / clouds (revision 36, GUI `gui/drawing_revision.rs`: Table dialog, Revision Table dialog, tag and cloud tools, editors; a table standing on the title block grows upwards); flat pattern views (`hlr::flat_lines`, `SheetView`) and bend notes (GUI `gui/drawing_sheet.rs`, spec 4.8), bend tables with tags (`bend_table.rs`, GUI `gui/drawing_bend.rs`: the Table command on a flat view; revision 28) (GUI `gui/drawing_bom.rs`: assembly views, Parts List / Balloon / Auto Balloon, parts list editor) | `DrawingDocument`, `Sheet`, `DrawingView`, `ViewFrame`, `ViewLines` |
| `document` | file types per document kind (`filetype.rs`: `.ccpart` / `.ccasm` / `.ccdrw` / `.ccpres`, package `.3dcadcraft`, project `.ccproj`), design projects (`design_project.rs`: workspace, libraries, search order; spec 0.6a), Pack and Go (`pack.rs`: `collect` the links from the manifests, `plan`, `run` — a file whose links change is re-zipped with only the manifest's paths changed, `format::copy_relinked`; spec 0.6d; a link's place is `library::locate`: stored path, next to the file, the design project's folders), projects with many documents (`documents.rs`: unique names, users of a document, duplicate / rename / delete; `storage.rs`: Save to Separate File / Embed / Embed All / Separate All keeping document ids, link paths rewritten per file, a link back to the file itself becomes local; spec 0.6b), `.3dcadcraft` ZIP/folder format (optional `thumbnail.png` + `manifest.preview`; `format::read_preview` for the Open dialog), Link/Append/Pack | `Project`, `DocumentData`, `Resolver`, `FilePreview` |
| `document::templates`, `gui::design_projects` | templates (spec 0.6c): a template is a single-document `.ccpart` / `.ccasm` / `.ccdrw` in the templates folder (`DesignProject::templates`, else `<settings>/templates`, `CADCRAFT3D_TEMPLATES_DIR`; built-ins written by `ensure_builtin` into an empty default folder), `Standard.<ext>` = the default of a kind (missing = the built-in document), `instantiate`, `save_as_template`; Create New File in `gui/new_file.rs`; the active design project (`ProjectList` in `settings.json` `projects`, `ActiveProject`), switching only with no changed documents (`switch_project`), the Projects editor | `Template`, `Folder`, `NewDocument`, `ProjectList`, `ActiveProject` |
| `diagnostics` | session log (`log.rs`, own logger + ring buffer), action journal with JSON-delta part snapshots (`journal.rs`), `replay.rs` (journal → parts, first differing step), autosave + Restore decision (`recovery.rs`), panic hook / crash reports / emergency autosave (`crash.rs`), Save Diagnostics zip (`bundle.rs`); GUI hooks in `gui/diag.rs` | `Journal`, `Outcome`, `Step`, `Autosaver`, `Offer` |
| `command` | Undo/Redo (snapshot history, coalesced gestures); selector flow of command dialogs (`flow.rs`: active selector, auto-advance, Continue/Back/Enter, accepted `PickKind`s, Face Draft/Shell selector lists — GUI-free); one selection model (`selection.rs`: categories, user `Filter`, Select `Priority`, `effective` = selector kinds ∩ filter, pick order, `box_takes`, Shift + right-click menu content); later the Command enum | `History<T>`, `Flow`, `Selector`, `Filter`, `Priority` |
| `presets` | feature-command presets (user settings, never document data): `PresetData` trait (setting keys, `strip_inputs`, `capture`/`apply`), `apply_in` (re-evaluates stored equations), `CommandPresets` (Last Used, New Default, Sort, built-ins), `PresetStore` (one atomic JSON file per command in `presets/` of the settings folder); GUI row in `gui/presets.rs` | `PresetData`, `PresetStore`, `CommandPresets` |
| `gui::commands`, `command::matcher` | command registry (`COMMANDS`: id, `Action`, English/Inventor/Bulgarian names, aliases, key, icon, places Tab › Panel, environments, tooltip, spec, FEATURES section if planned; `AppCmd` for menu/key-only commands), `remember` (recent commands → `AppOptions::recent_commands`), `search` (exact alias → recent → alias prefix → word prefix → fuzzy, `*`/`?`, Cyrillic↔Latin; other-environment and planned commands last); the GUI-free matcher is `command::matcher` | `Command`, `Env`, `Hit`, `Tier` |
| `gui::part_planned` | part commands with their panel only (rule 15, spec 2.0): `PartPlanned` (44 commands), `pages()` as data (tabs and rows: selectors with `PickKind`s, checks, radios, combos, expression numbers), `PartDialog` (values, picks, the `Flow` of its selectors — `command_ui` `Cmd::Planned` serves Enter, the right-click menu, prompts and the pick filter); OK disabled | `PartPlanned`, `PartDialog` |
| `gui::asm_planned` | assembly commands with their panel only (rule 15, spec 3.0): `AsmPlanned` (37 commands: Component, Pattern, Productivity, Simplify, Interference, the Design tab…), `pages()` as data; shown by `part_planned::PartDialog` whose `kind` is a `Planned` (`Part` / `Asm`); in an assembly `PickKind::Body` = a component, faces / edges via `geom_under`; OK disabled | `AsmPlanned`, `Planned` |
| `gui::if_builder` | decisions without typing their syntax (spec 0.5): `CondBuilder` (rows *parameter · comparison · value* joined by and / or, read back from a typed condition, else text), `IfBuilder` + `window` (the If window of a field: `>` → If..., Parameters' **if** button), `if_hint` / `draw_hint` (the `if(` argument hint under a field), `condition_now`; Suppress if uses the same rows | `CondBuilder`, `IfBuilder` |
| `gui::keymap` | the user's keys (spec 0.15 §4.3, G5): `Keymap` in `AppOptions::keymap` (aliases / key per command id, only differences), Tools → Customize → Keyboard (`CustomizeUi`), the ribbon buttons' right-click menu (`button_menu`, Blender's Assign Shortcut; requests through egui temp data), `user_key_shortcuts` (before the built-in keys), `commands::alias_match_in` | `Keymap`, `CustomizeUi` |
| `doctor`, `gui::design_doctor` | Design Doctor (spec 0.22): every problem of the active document as `Issue`s (subject, area, severity, cause, `Remedy`s, safe) gathered from what already knows them — `Sketch::diagnose` per sketch (reference curves left out), `PartSketch::health`, `feature_health`, the last solve's `Solved::sick`, `AsmUi::pattern_health`, the sheet's orphans (`DrwUi::orphans`, filled by the annotation pass); treatments go through their own commands (Sketch Doctor's `treat` + regenerate in `part_job`, Suppress Features, `asm_try`); the status bar's `n problems` reads cached health only (`quick_count`), never a diagnosis per frame | `Issue`, `Subject`, `Remedy`, `DesignDoctorUi` |
| `gui::sketch_marking` | the sketch's constraints in a ring (Ctrl + right click), when chosen in Application Options › Sketch; the default is the column in `select.rs` | `constraint_menu_ui` |
| `assembly::select`, `gui::asm_select_modes` | the assembly's component selection modes (spec 0.9a §6b): Size, Offset, Sphere, Plane, External / Internal (`exposure`: rays on a worker thread), All in Camera; GUI-free logic and one small window, live, OK / Cancel | `CompBox`, `RayPart`, `SelMode` |
| `gui::steps`, `gui::cursor_value` | rule 21: Next / Back of every command (`step_flow`: the inputs of whatever is open, `step_next`, `step_menu`, Flip Direction, OK / Cancel as injected keys); the value next to the cursor and its editor (panel fields register in `field_row` / `ExprValue::cursor`; spec 0-ui §4.2) | `CursorValue`, `PanelField` |
| `gui::sel_menu` | rule 17 menus: `SelKind` of the selection, `entries(kind, one)` (Inventor's order), `run_entry` starts each command with the selection as its first input; a right click selects the item under the cursor first (`select_for_menu`) | `SelKind`, `Entry` |
| `gui::view_style` | View › Visual Style (`VisualStyle` → `renderer::ViewStyle`: faces, depth-only faces, edges, dashed hidden edges, monochrome) and Section View (`Section`: 1–2 `PlaneRef` with offset / flip → `renderer::Cut`, Quarter = both planes cut, Three Quarter = either; `view_cut` gives Slice Graphics first) | `VisualStyle`, `Section` |
| `part::plastic` | plastic part features (spec 5.8, format revision 64), each a `BodyOp` variant: `grill.rs`, `boss.rs`, `rest.rs`, `snap_fit.rs`, `lip.rs`, `rule_fillet.rs` (edges found at every regeneration from the owners of their faces, never stored); `common.rs` exact offsets of lines + arcs (`Piece`, `offset`, `open_band`), drafted prisms without a Boolean (`prism` over `exact::prism_between`), `wall_at`, `fillet_where`; GUI `gui/plastic.rs` (panel to op and back, a sketch pick keeps the clicked point = which region, curve or point) | `GrillOp`, `BossOp`, `RestOp`, `SnapFitOp`, `RuleFilletOp`, `LipOp` |
| `part::body_op` | body operations of 3D Model › Modify / Surface as one feature type `Feature::BodyOp(BodyOpFeature { op: BodyOp })` (format revision 31): `Thicken(ThickenOp)` — faces (`FaceRef`) or quilts (surface body names), Solid (Join / Cut / Intersect / New Solid) or Surface; geometry `kernel::exact::{face_sheet, thicken_sheet, thicken_faces, offset_sheet}` + `part/exact.rs::body_op` (sees the surface bodies); GUI `gui/thicken.rs`; `CopyObject` (`part/copy_object.rs`, revision 40: faces / bodies into surfaces, a composite, a solid or solids; new bodies `<id>`, `<id>#2`…, faces `<body>:<source face>`; GUI the planned panel through `gui/surface_cmd.rs`) | `BodyOpFeature`, `BodyOp`, `ThickenOp`, `CopyObjectOp` |
| `part::direct_edit`, `kernel::exact::direct_edit`, `gui::direct_edit` | Direct Edit (spec 5.5a, `BodyOp::DirectEdit`, format revision 79): `DirectStep`s Move / Offset / Radius / Rotate / Delete / MoveSolids / Scale built on the body as it stands; kernel side `offset_faces` (along a plane's normal, rounds follow), `transform_face` (other moves, Rotate; Automatic Blending takes off the rounds whose `<id>:Round[A|B]` names list the face and rounds the moved edge again), a round's radius = Delete Face (heal) + `fillet`, a through hole's radius = wall deleted + cylinder cut again (`rebore`, checked by volume; else `offset_faces`, ~1 s); GUI the planned Direct Edit panel with logic (`row_hidden` per operation, preview through `plastic_preview`, `ManipOwner::Direct` arrow / arc) | `DirectEditOp`, `DirectStep`, `FaceShape` |
| `part::freeform`, `gui::freeform` | Freeform (spec 5.5): `FreeformOp` (a plane, sizes, cage face counts, symmetry, moved points `CageMove` — offsets in the plane's frame) as `BodyOp::Freeform` (format revision 59), built by `kernel::exact::surface_ops::freeform_sheet` (vendor `bspline_sheet`: clamped cubic B-spline whose net is the cage); GUI Freeform Plane through the planned panel, Edit Form (`FfEdit`: cage overlay, pick, view-plane drag with falloff and symmetry, numbers; every change `replace_feature`, one Undo step per drag) | `FreeformOp`, `FfEdit` |
| `part::sketch3d`, `part::sketch3d_curves`, `gui::sketch3d`, `gui::sketch3d_view`, `gui::sketch3d_insert`, `part::sketch3d_derived`, `gui::sketch3d_other` | 3D sketch (spec 1.10, revision 71): `Sketch3d` in `PartDocument::sketches3d` (points with ids, lines, three-point arcs, splines (interpolation / control vertex), helices, `Bend3d` at corners, `Constraint3` incl. dimensions, a small min-norm solver), `chains()` / `pieces()` = one chain as `PathPiece`s (Sweep path / rail, Loft rails / centre line: `PathRef::Sketch3d`; `Feature::sketch3d_ids` joins the regeneration key); GUI: the 3D Sketch ribbon tab (`Tab::Sketch3d`, `Env::Sketch3d` with its own aliases, `Action::Sk3Tool(i)` = `Tool3::ALL[i]`), the panel holds the tool's options, `sketch3d_view` draws dimensions (click = in-place `value_field`) and glyphs (click selects, Del deletes) and the 3D Move triad (`Gizmo`: drag an arrow / plane square, click an arrow to type; rotation rings 6..9 drag / click to turn; it shows on any selection; moved points held while `solve` moves the rest); `Sketch3d::mirror`; `sketch3d_curves` = Intersection / Project to Surface / Silhouette on display triangles and Equation Curve points (Project to Surface, Intersection of named faces and Silhouette (Newton on n·d = 0, `silhouette_exact`) are then carried onto the exact surfaces — `kernel::exact::face_eval::FaceSurfaces` Newton foot points, `Snap` — and refined until the spline is within 1e-5 × size: `sketch3d_derived::pieces`, which the GUI's Create uses too), added through `part::sketch3d_derived` (`Sketch3d::derived`: `CurveDef` by persistent names / sketch ids / the equation, computed again in `build_features` before the first feature using the 3D sketch, else after the last; same shape = the points move with their ids, else made again; a lost input = `feature_health[sketch id]`); Select Other in `gui/sketch3d_other.rs` (`Want3` per tool, `sk3_pick` = its choice or the nearest; every 3D sketch pick goes through it); `Tool3::AutoBend` is a toggle, not a tool | `Sketch3d`, `Sk3dEdit`, `Tool3`, `Gizmo` |
| `sketch::text`, `sketch::fonts` | sketch text (spec 1.11, revision 63): `SketchText` on a construction line (start = top left, direction = writing), outlines stored in the sketch (rule 8), `layout` (size = capital height, no kerning), `regions_at` (curves as arcs within 0.0002 x size: B-spline walls broke the Booleans), `GlyphSource`, `LoadedFont`; GUI `gui/sketch_text.rs` | `SketchText`, `TextSpec`, `GlyphSource`, `LoadedFont` |
| `part::emboss` | Emboss / Engrave (spec 2.17, `BodyOp::Emboss`, revision 62): `EmbossOp` (style, depth, side, taper, wrap); From Face = the first face the direction reaches (flat: a prism; curved: its offset shell cut by the profile's prism), From Plane adds from outside the body and cuts from inside it; `kernel::exact::emboss::ring_sector` for Wrap; GUI through the planned panel in `gui/surface_cmd.rs` | `EmbossOp`, `EmbossKind`, `EmbossSide` |
| `part::frame`, `assembly::frame` | frames (spec 6.1, F1): section table `data/profiles/profiles.csv` (built in; shapes SHS/RHS/CHS/angle/I-beam/flat/bar, channels / I beams with tapered flanges `upn` / `ipn`, square / hexagon bars, cold-formed lipped C / Z `ccf` / `zcf`, EN and ANSI families, drawn as lines + tangent arcs, bounding box centred on the origin), closed-form section properties (`Section::properties`), member parts (`member_part`: section on XY extruded along +Z, Stock Number / `G_L`); `assembly::frame::insert` one member part + grounded occurrence per skeleton line (`Skeleton`: a straight model edge or a sketch line of a component part; linked part files through `tree::Linked`), `placement` (anchor, offsets, rotation, mirror, flip), `solve` follows the skeleton and re-applies the end treatments (`Treatment::Miter`; a member part is rebuilt — `member_part_cut`: extrusion past the ends + one work plane and Trim Solid per cut — only when its `Shape` changed, all changed members in parallel threads), `AssemblyDocument::frames`; GUI `gui/frame.rs` (Insert Frame's OK through the planned panel, section-table drop-downs `frame_combo`, `follow_frames` when the assembly is shown; `frame_overlay` draws the components' visible sketches in the assembly view and Insert Frame picks their lines); exact selection per command in `gui/frame_select.rs` (member selectors take only frame members, Inventor's yellow / blue picks tinted in the scene, Lengthen's end dot); a frame from a solid (`straight_edges`: Select Face / Body Edges), group Position (`Layout`: each
member's anchor towards / away from the lines' centre), corners by vertex kind (`corner_treatments`: 2 members the Corner
Type, 3+ the column through, T joints a Notch) and `edit_frame` (the frame node's Edit Frame); a member's Edit Member opens Insert Frame on it (`PartDialog::members`:
the Members list, per-member anchors picked on the points in the view, OK = `edit_members`); Notch = `Treatment::Notch` (Basic Profile: the notching member's outer outline as a sketch on a
work UCS + Extrude Cut in the notched part, `part::frame::NotchTool`; widened 0.1 mm across the notched member — equal
tubes in a T took the kernel 11–15 s); editing in `gui/frame_edit.rs` (the frame's browser node with members and End Treatments, Edit / Delete of one treatment through `PartDialog::frame_edit`, the members' *Frame Generator* menu, Change = `assembly::frame::change`, `delete_members`); joints (spec 6.1 §3.14): `assembly::frame::joints` / `set_joint` (`frame/joints.rs`: corners and T joints of a frame, the pair's joint treatment replaced), GUI `gui/frame_joints.rs` (an icon per joint, a click opens its panel whose choice is applied to the project at once as the preview — `JointEdit::before` holds the frame to put back on Cancel, `leave_document` cancels it); the placement-point picture under Anchor `gui/frame_anchor.rs`; Insert Frame's sets become the panel's again (`PartDialog::frame_set_current`, `frame::panel_sets` is what OK and the preview read — never `frame_sets` alone); a Pattern Component of frame members from the parent lives in the frame assembly (`frame_sub::layout_down`, `asm_pattern::MEMBER_TAG` picks); own sections: `Shape::Channel` / `Tee` / `Custom` (`Loop::Path` lines + arcs), the user folder `part::frame::user_dir` (`*.csv` + `*.json` of Author Frame Profile, `Library::current` / `reload` — the GUI lists `current()`, never `builtin()`), `SectionData::loops` copies a custom outline into the member (rule 8); ASTM S / C sloped flanges (`Shape::IBeamSloped` `sbeam`, `ChannelSloped` `cchan`) are stored as `custom` outlines like T-slots (`assembly::frame::stored_as_outline`, no format revision) and `FrameMember::section` gives the library template back while the outline matches; Family / Size rows show the section's outline (`frame_anchor::section_icon`); Change of several members is `change_keeping` (only what differs from the panel's first values reaches all), Change Reuse / Refresh / `edit_caps` / `rename_members` (Frame Member Naming: the insert waits in `AsmUi::frame_naming` until OK), appearances by `set_member_appearance` (occurrence override, or the part with Apply Appearance to Part; a rebuilt member part keeps its look through `keep_looks`) | `Section`, `Library`, `Frame`, `FrameMember`, `Orientation` |
| `assembly::frame_sub`, `gui::frame_ctx` | the frame as a subassembly (spec 6.1 §3.6a, Inventor's model): a frame assembly document holds the members and one hidden Reference occurrence per skeleton source; `AssemblyDocument::frame_links` (`SkeletonLink`) of the parent tie them, `follow` re-places them and solves; `skeleton_down` / `geom_down` translate the parent's picks, `*_up` back. GUI: every Frame command works on `frame_doc()` / `frame_asm()` with member ids of that document (`frame_ctx`: the frame assembly here, or the active assembly: one opened alone, a frame saved flat); `frame_selected` reads `AsmSub::Part`, the Create New Frame dialog; Pattern / Copy / Mirror of members picked in the parent work on the frame assembly (`pattern_members`, `copy_members_run`), and `follow` re-places the frame's patterns (`place_patterns`) | `SkeletonLink`, `Target`, `FrameCtx` |
| `analysis::beam`, `assembly::frame_analysis`, `gui::frame_analysis` | Frame Analysis (spec 7.1a): GUI-free Euler-Bernoulli 3D beam solver (skyline L·D·Lᵀ with RCM, releases by static condensation, rigid links by eliminating the child, modes by subspace iteration); `Simulation` in `AssemblyDocument::simulations` names places as (member, distance), `convert` finds the nodes again each time (ends, crossings, near beams by rigid links); the environment's tab, browser, panels and results take over the assembly view while `fa.active`; each simulation keeps its last results (`SimResults`: `of` / `restore` / `stale`, compare inputs through `Simulation::inputs`, never the whole simulation — it holds the results), Frame Analysis Settings in `AssemblyDocument::fa_settings`, a beam-axis Floating Pinned is `Model::skew`; the Report is a `design::record` revision (`frame_analysis::report`, kind `FRAME_ANALYSIS`, owner `simulation:<name>`); reference cases `analysis::reference` over `tests/data/frame_reference` (closed forms, CalculiX runs) | `Model`, `Beam`, `Simulation`, `SimResults`, `Converted`, `FaUi` |
| `assembly::features` | assembly features (spec 3.10 §3.8, T7): `AssemblyDocument::features` (`AsmFeatures`: the hidden tools part's occurrence + participants per tool body); `ensure_tools`, `refresh` (new bodies take the components they reach), `cut` (a part copy minus the tools in its frame), `built` (a never-shown document's bodies); GUI `gui/asm_features.rs` (Assembly Features `AF` = Edit in place of the tools part, cut copies cached in `AsmUi::cuts`, the browser folder with Remove / Add Participant) | `AsmFeatures` |
| `assembly::motion`, `assembly::motion_link`, `gui::motion` | spec 3.1b, adapted from SolidCraft: `MotionData` in `AssemblyDocument::motion` (links, contact sets, studies, exploded views), `mesh_overlap` on `PickMesh`; window **Motion and Contact**, `motion_links_follow` (after each solve, over the GUI-free `motion_link::follow`), `contact_guard` (drags), `drive_with_contact` (Drive's Collision Detection); links from picks (§3.4a): `motion_link::make_motion` (a turning side nothing holds gets a Mate of axes with `recognize::coaxial_faces`; the relationships' directions are folded into the stored ratio; a rack whose slide nothing measures is tied to grounded planes by `hold_slide`, from `recognize::planar_faces`), `make_transitional` (the cam is the picked face's tangent chain, `cam_chain`, kept by name in `LinkSpec::chain`; `transitional_value` touches only those faces, `PickMesh::only` / `of_faces`), `constraint_set`, the Constrain rows' XY / XZ / YZ quick choice (rule 24: `ConstrainDraft::slot_kinds` / `offers_planes` / `quick_plane`, assembly UCS = the tools part's work planes), the Constrain dialog's tabs in `gui/constrain/tabs.rs` (child module: it reads `ConstrainDraft`'s private fields), the browser's Motion folder (`motion_links_tree`); `MotionLink::spec` keeps the picks for Edit | `MotionData`, `MotionLink`, `ContactSet`, `MotionStudy`, `ExplodedView` |
| `assembly::browser`, `assembly::restructure`, `gui::file_explorer` | the assembly browser's component rows (`rows`, `OccRow` with its relationships, cached in `AsmUi::tree_rows` by `key` + the linked files; Edit in place path names `crumbs`); Demote / Promote, `BrowserFolder` (`AssemblyDocument::folders`), drag and drop `reorder`; the browser's Files tab (the file's documents by kind, the folder), `active_document_menu` replaces the row of document chips | `BrowserFolder`, `Demoted`, `FilesUi` |
| `gui::inventor_keys`, `gui::view_nav` | Inventor's key combinations and the import of the installed Inventor's; Previous / Next View, Zoom Window, Zoom Selected | `DEFAULT_KEYS`, `ViewHistory` |
| `components` | Component Library (spec 6.3): a folder of categories under `root_dir()`: `Samples/` (`samples.rs`: one small family per kind of component, plain parts), `User/` (families published from a part with a `part::family` table); `catalog.rs` lists them, `member_file` writes a member once with ids derived from its identity (`write_part`), so links survive a rebuilt library; GUI `gui/library.rs` (Place from Library) and `gui/part_family.rs` (Create Part Family, Publish); `fit.rs` Smart Drop's choices without a window (`Fit`, `Target`, `choose`, `goes_in`, `seat_transform`), `gui/smart_drop.rs` its pointer, toolbar and commit, and Change Size; `part::connection` a part's named connections | `Catalog`, `Family`, `Entry`, `Sample`, `FamilyTable`, `Fit`, `Target`, `Connection` |
| `part::axial`, `kernel::exact::axial_stack` | a library fastener's stepped body (`BodyOp::Axial`, format revision 61, spec 6.3 §6.0b): its meridian as runs (turned chains of lines and arcs, hexagons with optional cone ends) joined by planar faces, built face by face in `kernel::exact::builders::axial_stack`, no Boolean; faces `<id>:<role>` with the template's roles, the same at every size; templates in `components/samples.rs` | `AxialOp`, `AxialRun`, `AxialShape` |
| `assembly::bolted`, `gui::bolted` | Bolted Connection (spec 6.2): hole sizes per thread size (`hole_sizes`: ISO 273 / ASME B18.2.8 clearance, tap drill), the axis from the start plane, Linear edges / a centre and the termination (`axis`, errors as panel messages); the plate stack along the axis (`stack_along`: lines beside the axis, which itself runs through existing holes; `auto_end` = the termination when none is picked) and where a click goes (`route`, the smart selectors: a hole's rim gives start plane + centre + Concentric); the panel's own pieces on top of the planned panel (`BoltPanel` in `PartDialog::bolt`: selectors per Placement / Type through `sel_hidden`, table lists through `combo`, `row_off`, the fastener stack with move / insert towards the plates (`insert_at`, `move_item`: one bolt, first), `stack_problems`, `bolt_click`, `bolt_follow` found again only when its inputs change, the schematic preview `bolt_preview`); the connection (`BoltedConnection` in `AssemblyDocument::bolts`, revision 66): `layout` (seats, bolt length range), `choose_length`, `hole_ops` (`BodyOp::BoltHole` bodies in the tools part, `part/bolt_hole.rs`), the first plate's seat `HoleSeat` (Modify › Hole Type: countersink / counterbore from the standards tables, `seat_spec` in the panel; a counterbore sinks the head, `seat_sink`), `make` / `remove` (all or nothing on a copy of the project; fasteners mate their Z axis to `BoltHole<N>:Wall` and their XY plane to the start plane / termination); GUI `gui/bolted_ok.rs` (OK = plan from the panel, then `make` and a solve; Edit = the panel on the record, OK replaces; Delete; `bolts_tree`); the strength calculation (spec 6.2 §3.7) is `design::bolt` (GUI-free: `BoltCase` → `analyse` / `checks` / `rows`, design modes `design_diameter` / `design_number` / `design_material`, explanations `design::explain_bolts`), read from the panel's stack by `gui/bolted_calc.rs::case_of`, stored on the connection (`BoltedConnection::calc`, additive) and as a record of kind `BOLTED` owned by `bolt:<id>` | `BoltKind`, `Reference`, `Axis`, `BoltPanel`, `BoltedConnection`, `Making` |
| `design`, `gui::shaft` | machine elements with calculations (spec 6.2-design-calculators): formulas only from free sources cited in rustdoc (NASA RP-1123 shafts, RP-1152 gears, RP-1105 bearings `bearing.rs`, Kimball & Barr 1909 keys and springs `spring.rs`; §0 of the spec); `shaft.rs` sections → one `BodyOp::Axial` (roles `S<k>`, `S<k>:Fillet`, `S<k>:Groove<n>:Floor`, caps `Start` / `End`) then Extrude Cuts for keyways, bores, the through hole and wrench flats (`Wrench`, taken in the calculation as the circle between the flats); a picked cylinder proposes the diameter through `ShaftDesign::fitted_to`, a changed length moves the loads by `ShaftLoads::follow_length`; the Graphs' ideal diameter is `shaft_calc::ideal_diameter` (eq. 17 solved with the size factor of the diameter found); a groove may not overlap an edge feature's stretch (`edge_extent`, the meridian would run back on itself); `PartDocument::generator` keeps the input for Edit Shaft (`shaft_edit`, component menu); `shaft_calc.rs` beam on any number of supports (flexibility method: outermost two + redundant forces) with point moments, hollow sections, RP-1123 eq. 17 / 19 / 28 / 31 / 32 / 33; `gear.rs` J by laying out the tooth (`Tooth`: involute + tip-round envelope, Lewis parabola on the fillet only, Kf at the fillet's smallest radius) and Kv of Fig. 25; `gear_model.rs` gear and key parts (one sketch + Extrude, no Boolean; OKs in `gui/gear_key.rs`), `key.rs` DIN 6885 A + check, `gear.rs` geometry with profile shift, eq. 53 bending, eq. 67–75 life; worked examples of the sources are the tests, also as data in `tests/data/calc_reference/*.json` run by `reference.rs` (`tests/calc_reference.rs`; the report shows *Checked against*); `record.rs` saved calculations (`Document::calculations`: records with revisions — inputs as the generator's JSON, results with formulas and numbers, sources, graphs; out of date when the component's stored input changed), GUI `gui/calc_records.rs` (browser folder Calculations, report window, Recalculate / Compare / Export HTML, PDF; every calculating OK goes through `design_ok`; Shaft / Spur Gears / Key / Spring build their parts on a worker through `generator_job` → `background::parts_job`, the `then` places them and saves the calculation); GUI `gui/shaft.rs` (`PartDialog::shaft`: the Shaft Generator window — profile with in-place dimension boxes, sections, features, Calculation, Graphs — a worker-thread preview drawn by `shaft_preview_scene`, `shaft_follow` once a frame; OK = a new part document + occurrence); any field takes a unit by its label with `ExprValue::unit("N·m")` (`FieldSpec::quantity`). Generated elements are placed from their picks by `elements::axis_frame` (the GUI's `axis_placement` is only the picks' geometry) and sit by relationships made where they stand (`assembly::elements`: axis Mate + start plane, UCS seats in the features part, the gear pair's Rotation link, the key in the shaft's frame); a turn is measured on frames made in the part's own coordinates, then moved (a frame made from the moved axis loses the part's turn and the link's offset came out wrong). The planned-panel generators keep their values in `PartDocument::element` (additive field, no revision) for Edit. Every calculator explains its fields (`design::explain`, `gui/explain.rs`, spec §3.6): a new field needs an entry or `every_field_of_every_generator_is_explained` fails; an English explanation of the form `Words: …` is rewritten `Words; …` or the i18n test demands the Bulgarian keep the English words. A generator's selectors take one pick each, a new one replacing it (`PartDialog::single_key`; Belts' pulleys many), a gear's second start plane is the first's until picked (`shared_from`: read picks through `PartDialog::ref_of`, never `refs` by hand), and every pick is drawn in its selector's colour in the assembly view (`planned_picks_overlay`). Spur Gears, Key, Bearing and Compression Spring draw their planned panel in a generator window (`gear_key::in_window`, `results_pane`); the window lays its footer out first, is constrained to the work area above the status bar, and splits the rest by rectangles (`ui.columns` reaches the window's full height and ran under the OK row), its labels through `panels::set_label_width_override`, and neither the mini-toolbar nor the value at the cursor shows over it; Spur Gears' Gear 1 / Gear 2 rows are one table (`gear_window::spur_gear_table`: a property per row, a gear per column; `panels::set_labels_off` makes `row` draw the value alone) when the two do not fit side by side; a generator's red message clears once the picks that caused it change (`part_planned::stale_message`); Spur Gears' picture is `gui/gear_picture.rs` (dimensions clicked to edit), its preview / layout / rack logic `gui/gear_window.rs`; a rack (`design::rack`, `gear_model::rack_part`) is held by three plane holds to its UCS, the YZ offset being the slide a Rotation–Translation link drives (`elements::rack_seat`, `rack_link`) — a Slider's frame would turn it; options shown without logic go through `gear_key::row_later`. A pair placed without picks sits on a hidden, ungrounded carrier part (`elements::carrier_seats`, `CARRIER`: one UCS per gear), so it moves as a pair and turns through its link; Edit moves the carrier's UCS (`seat_frame`, `move_seat_ucs`). Model = Feature cuts the teeth into the picked part (`gear_model::cut_gear_teeth`: a hidden UCS + an Extrude Cut of the tooth gaps). A component's Edit entry (`gear_key::element_set` / `editable`) also shows when the whole generated set is selected, as it is right after OK. After each solve (never in a drag) every generated gear pair's mesh is checked (`elements::mesh_pairs` / `mesh_fault` against the generator's centre distance / shaft angle, `gear_key::MeshWatch` keyed by the gears' places and the history: a status-bar warning and a `!` on the gears' browser rows). Bevel Gears and Worm Gear (`design::bevel`, `design::worm`, GUI `gui/gear_more.rs`) build mesh bodies (`design::gear_mesh`: closed rings of tooth outlines, an Import of OBJ text like the spring) and link the turns by `elements::rotation_link` (a ratio about the gears' own axes, signs from the Mates); their explanations fall back to Spur Gears' entries for the shared fields (`explain::input`). The other generators' pictures are `gui/elem_picture.rs` over `gear_picture::draw_dims` (a `Dim` names its tab); on a screen under 1500 × 860 the window opens at the right (`shaft::element_window_place`); each generator keeps its own place and size (layout key = `explain::generator_of`), and for its first `GROW_FRAMES` frames the window's `min_size` is what its first page and picture took (measured the frame before), so it opens with every row in sight and stays resizable and a window under 640 px lays picture, inputs and results out in one column. The Calculation Report recomputes from `PartDocument::element` (never stored results). Bores are nominal; their fit is the custom property *Bore Fit* (`design::fit_note`, H7). `tests/element_audit.rs` places every generator on varied targets (inclined, linked, nested, imported) and `tests/element_standards.rs` measures the holes against the standards: a new generator joins both; a key's shaft is read through the pick's path (`hold_key(&GeomRef)`), never the top occurrence's origin. The spring model is `design::spring_model` (end types, ground ends pressed flat, a mesh body: a varying-pitch Coil took 15 s). A floating window over the view is not the view: `cursor_value` only takes digits over the background layer. Cams (`cam.rs` motion laws and contact kinematics, `cam_model.rs` parts: disc / linear one sketch + Extrude with splines and dwell arcs, cylindrical a mesh body; GUI `gui/cam_window.rs` + `cam_picture.rs`; `assembly::cam_drive` seats the cam, holds the follower on a coordinate system so only its Y slides, and adds a Transitional link) and pins (`pin.rs`, GUI `gui/pin_window.rs` + `pin_picture.rs` (the picture shares `cam_picture::dims_ui`), `cam_drive::place_seated`); their explanations in `explain_cams.rs` (segment rows `Segment 3 Lift` share `Segment Lift`). Extension / Torsion / Belleville Spring: `design::extension_spring`, `torsion_spring` (Kimball and Barr §43 / §44, Machinery's Handbook 1924), `disc_spring` (geometry only: no free source for a coned disc's load), their wires and discs as mesh bodies by `design::wire_mesh` (`tube` with rotation-minimising frames, `revolve`), explanations in `design::explain_springs` (shared coiled fields under `COILED`); GUI `gui/spring_window.rs` (pages, `row_off` through `gear_key::row_later`, `sync_rows` writes the greyed rows each frame, `spring_follow` = picks propose once per pick + the worker preview of all four springs, `spring_kind_ok`) and `gui/spring_picture.rs`. The Beam and Column Calculator places no part: `design::beam_column` solves the bar by `analysis::beam` (one piece between neighbouring supports; model y horizontal, z vertical) and the column by Euler / Johnson / Rankine; GUI `gui/beam_window.rs` (pages, the supports and loads `BeamList` in `PartDialog::beam`, saved in `Element::extra` — restore a panel from a record through `calc_records::dialog_from`, never `from_values` alone), `gui/beam_picture.rs`, OK = `beam_save` (a record owned by the picked member). | `ShaftDesign`, `ShaftLoads`, `GearPair`, `KeySize` |
| `design::weld`, `design::hub`, `design::power_screw`, `design::limits_fits`, `gui::calc_window` | calculators that place nothing (spec 6.2-calculators): welds (throat statics, distortion energy), press fit (Lamé, Kimball & Barr §74) and cone joint, power screw (Kimball & Barr §54–67, Euler / Johnson), limits and fits over `drawing::fits`; one `Calc` per `AsmPlanned` variant, pages / values / results / picks in `calc_window.rs`, pictures in `calc_picture.rs` (dimension labels must be tab-0 rows: `dims_ui` writes `set_num(0, ..)`); OK = `calc_save_from` (a record without a component); explanations `design::explain_calcs` | `ButtWeld`, `FilletWeld`, `PressFit`, `ConeJoint`, `PowerScrew`, `Fit` |
| `design::tolerance`, `design::clamp_hub`, `design::brake`, `design::explain_mech`, `gui::mech_calc`, `gui::mech_picture`, `gui::handbook` | calculators of spec 6.2-mechanical-calculators and the assembly's Tolerance Analysis (3.5a): `Calc` variants of `calc_window` (pages, rows, OK and records are the calculators'); the dimension chain is `PartDialog::chain` (`ChainList`, saved in `Element::extra`, drawn by the `Note(CHAIN)` row; `Values::chain` gives it to the results), Tolerance Analysis's faces (selector `stack`, in `MANY_KEYS`) become members in `stack_follow` (positions along the first face's normal, typed deviations kept by place); a brake's solved value and a hub's designed size are `row_off` ("Found by the calculation"); the Engineer's Handbook (`AppCmd::Handbook`) lists every calculator's `explain::method` / `formulas` and tables — a new calculator adds its generator id to `handbook::CALCULATORS` | `Member`, `Stack`, `ClampHub`, `Brake`, `ChainList` |
| `design::belt`, `design::chain`, `design::belt_model`, `design::belt_layout`, `design::belt_library`, `assembly::belt_drive`, `gui::belt_window`, `gui::belt_grid` | V-Belts, Synchronous Belts, Roller Chains (spec 6.2 §3.8): `belt::path` = the belt round N pulleys by signed radii (negative = a back-side idler; the sweeps must sum to 2π, a clockwise list is turned round), `offset` adds to every radius, `slide_to_length`; V sections / synchronous profiles / ISO 606 chains as tables; checks of Kimball & Barr §131 / §140 and Machinery's Handbook 1924 (`v_belt`, `sync_belt`, `chain::check`); parts: pulleys / sprockets / the band (`belt_model`, one sketch each, no Boolean) and `Drive` (members, `ratio(i)` by teeth or radii, negative on the back); `belt_drive::place_on` seats every pulley (axis Mate + plane: pulleys 1 and 2 on their picked shafts and plane, else coordinate systems) and links the driver to the others; the panel's rows and `drive_of` / `sized` / `results` (GUI-free over the `Values` trait), OK = `belt_ok` through `generator_job`; explanations in `design::explain_belts` (shared fields under `ANY`, found by `explain::input`); the pulley list (2026-12-11): `belt_layout::Row` per member (grooved / flat, inside or on the back, size, bore, `Place`: coordinates, geometry, free / controlled sliding, rotation-driven arm), `meet_length` moves the last moving row (`belt::slide_to_length` / `turn_to_length`), `flip` moves a pulley across its span; the GUI keeps it in `PartDialog::belt` (`BeltPanel`, stored as `Pulley k …` values by `encode` / `decode`, old two-pulley drives converted), the Design page and library in `gui/belt_grid.rs` (`belt_library` entries, sold sizes disabled with the reason, section pictures drawn from the tables); one Shaft selector shows the current row's pick (`belt_rows_follow` swaps it per row); each row has a `belt_layout::Source` (Component / Existing = a picked part of the assembly, linked through `elements::existing_axis`, nothing made / Virtual = no part, no BOM row), placed by `belt_drive::place_members` / `replace_members` (`MemberPart`; links from the first member that turns, `link_ratios`; `place_with` / `replace_with` are the all-Component wrappers; such a drive does not follow moved shafts yet); the band stores its pulleys' centres, radii, teeth and section in `Element::extra` (`belt_drive::belt_extra`) and `belt_drive::drifts` (after each solve and at the end of a drag, `belt_drives_follow`; an Existing member counts where its linked axis crosses the belt's plane — `member_centres`, `old_drive` finds it by its Mate of the picked round face — a Virtual one stays where the belt stored it) moves it with pulleys moved together (a tensioner arm's Rotational joint has turn limits from the belt: `belt::arm_range` keeps ≥ 1° of contact and no pulley hit, `belt_drive::set_arm_limits`; the belt's status-bar text goes with Undo / Redo, `CadCraftApp::drive_warning`); moved apart, `follow` slides the last moving row's seat UCS or turns its tensioner arm to keep the length (the rows and Lock Belt Length are read back GUI-free: `belt_layout::rows_from_values` / `locked`), makes the band again and the GUI solves once — on a copy, inside the move's Undo step; a Rotation Driven row rides on a tensioner arm part (`belt_model::arm_part`, `belt_drive::Arm`, `place_with` / `replace_with`; element `extra["arm"]` = its member) on a Rotational joint to a UCS at its centre or an axis Mate on the picked shaft; per-row selectors Shaft / Arm Center / Slide Along (`ROW_SELECTORS`, `BeltPanel::picks_of`); `belt::path_or_fault` names failing rows in the list's order (red rows); the drives' seat UCSs are listed under the belt (`belt_drive::drive_seats`, cached `AsmUi::drive_seats`) | `Pulley`, `Path`, `Drive`, `Member`, `ChainSize` |
| `assembly::pin_holes` | the holes generated pins cut (spec 6.2-design-calculators §3.10): `cuts` walks every shown part along the pin's axis (`bolted::crossings` / `intervals`, parts boxed out first) — through, blind where the pin ends inside, blind to the gap's middle when more of the part lies beyond; `drill` writes a Hole feature into the part (a sketch on the entry face when it is square to the pin, else on a hidden Fixed work plane), `make` (all or nothing, old holes of the same pin removed first) records them in `AssemblyDocument::pin_holes` (`PinHoles`, additive field, no revision); `place` = the GUI's OK without the GUI (pin placed into the material along `frame`, holes, Pin Hole Fit note, Mate to the first hole's wall); `remove` with the pin's Delete; linked parts through `Project::linked_edits` like Bolted Connection. Bolt fasteners and other pins are never cut (`never_cut`) | `PinHoles`, `PinHole`, `Cut`, `Making` |
| `assembly::recognize`, `gui::asm_recognize` | Recognize Relationships (spec 7.7c): an imported assembly's touching components get Insert (coaxial rims on resting planes), Mate of axes (round face in a coaxial hole), Mate of planes (opposed, overlapping triangles), Flush (same plane, same way, touching pairs only); each pair belongs to its component farther from the grounded ones (so the set has no redundancy at all); a candidate stays only when `solve::solve` on a copy (that component free, its partners grounded) lowers its DOF and moves nothing past 2 × tolerance; `keeps_places` solves the whole set; `apply` adds them (OK through `asm_try`, one Undo step); the hovered row is lit by `draw_geom` | `Options`, `Proposal`, `Recognition` |
| `assembly::generated`, `gui::generated` | generator runs (spec 6.2-design-calculators §4e): `GeneratedSet` in `AssemblyDocument::generated` (additive) = what one generator OK made, found by comparing the project before and after (`record`: occurrences, relationships, motion links, documents, features added to parts already placed — the tools part is shared, never a run's document); `delete` removes all of it on a copy (cuts latest first, linked parts through `put_part`), `cut_target` / `part_copy` / `put_part` read and write the part a pick lies on (this file, a subassembly, a linked file); the GUI records after every generator OK (`generated_after_ok` from `generator_job` / `design_ok`) and draws the Design Accelerator folder (Edit / Visibility / Delete); a run keeps every pick (`GeneratedSet::picks`, a pulley list's rows as `shaft:<row>`) and Edit fills the selectors no relationship tells from them (`run_picks_for`: an Existing gear or pulley, a Feature's cylinder); its seats (tools-part UCSs) show in a Seats folder under its node (`run_seats`), not the root's work features | `GeneratedSet`, `CutTarget` |
| `assembly::reps` | View / Positional representations and Variants (Inventor: Model States) of an assembly and a part (spec 3.9); GUI `gui/reps.rs` (browser folders, Override window), `gui/variants.rs` (the Variants window over `part::variants::Table`) | `Representations`, `ViewRep`, `PositionRep`, `Variant` |
| `api` | MCP server for AI agents (spec 0.7, `docs/MCP.md`), GUI-free: `session.rs` (`Session`: project, file, active document, Undo of whole calls), `tools.rs` the command layer (`Tool` table: name, Inventor command name, schema, `Effect`; `call` = copy → run → commit, so a failure changes nothing; `batch` atomic, naming the failing entry), `part.rs` / `asm.rs` tools over the `add_*` operations (sketch handles `p<n>` / `e<n>` / `c<n>` from slotmap slots, edges as `FaceA\|FaceB`), `mcp.rs` stdio JSON-RPC (reader thread, each call on a worker copy with progress notifications, `status` / `cancel` while busy; `Options` / `run` = the command line `--read-only` / `--attach`), `more.rs` (mirror, work features, sweep, loft, Component Library), `names.rs` (face descriptions and aliases `Top` / `Extrusion1:+X`, resolved by `resolve_face` in every face argument; answers always give persistent names; `face_at`), `log.rs` (one `ai` line per call in the action journal), `host.rs` (the running app's endpoint: a local pipe + a token in `<settings>/mcp-connector.json`, the `--attach` bridge, `HostCall`s for the main thread); GUI `gui/ai_connector.rs` (Tools › AI Connector, status-bar `AI`, `ai_tick`: reads at once on the project, changes as the background job `ai_job` → one Undo step `AI: <cmd>`, refused while the user edits); binaries `3dcadcraft-mcp` (`src/mcp_main.rs`, core package) and `3dcadcraft --mcp`; tests `tests/mcp.rs` | `Session`, `Tool`, `ApiError`, `Host`, `HostCall` |
| `gui` (feature `gui`) | Manage › Documents (`documents.rs`, spec 0.6b: `DocCmd`, `DocsUi`, the Documents window, Rename, browser menus; changes go through `docs_edit` = try on a copy, one Undo step); Home start page (`home.rs`, spec 0.17: `HomeUi`, a tab of its own — `home.shown` hides the browser / Properties and replaces the view; settings in `settings.json` `home`); keyboard rules of every command (`keys.rs`: `OpenState` from `CadCraftApp::open_state` = the one "a command is open" check, Repeat on Enter/Space/menu, letters without Ctrl/Alt, `PanelKey` Enter/Ctrl+Enter for panel OKs); Sweep / Loft commands (`sweep.rs`: selectors Profiles → Path → Guide Rail, Sections, preview, panels); Coil / Rib commands (`coil_rib.rs`: `command_ui::selector_rows`, picks, preview, panels, Properties); breadcrumb of every feature panel (`breadcrumb.rs`: `BreadcrumbState`, `show`); command guidance (`command_ui.rs`: selector rows with dot/count/`x`, the right-click menu of an open command, Enter/Ctrl+Enter, cursor hint, minimal breadcrumb rename; Face Draft, Shell, Combine and Split use it); Combine / Split commands (`combine_split.rs`); panel/window layout and persisted UI settings (`layout.rs`: `UiSettings`, `AppOptions`, `LayoutUi::place` for floating windows, View → User Interface, Clean Screen, Full Screen, debounced atomic save into `settings.json` keys `ui`/`options`); Hole / Thread commands (`hole.rs`, panel `hole_panel.rs`), Materials/appearances/Physical Properties (`material.rs`: QAT lists, browsers, Adjust, Clear, Styles Editor, Manage tab, coloured scene), Rebuild All (`rebuild_all`, QAT + Tools), Fillet/Chamfer select modes and types (`blend.rs`); the Loft panel (`loft.rs`: Curves / Conditions / Transition tabs on the shared selector flow); selection modes and multi-select in the idle view (`select.rs`: `SelectMode`, `SelItem`, box/tangencies/invert/previous; part-side helpers in `part/select.rs`); navigation (`nav.rs`: Free / Constrained orbit about the model point under the cursor, zoom to the cursor, zoom out when the edited sketch or a placed component leaves the view — `keep_in_view`), Inventor-like shell: ribbon (large/small/icon-only buttons), vector icons (`icons.rs`), expression fields with the `>` menu (`valuefield.rs`), feature manipulators (`manip.rs`: distance arrows, taper grip, revolve angle arc), sketch pattern command dialog (`pattern_dialog.rs`: selectors, preview, OK/Cancel), part Rectangular/Circular Pattern and Mirror command (`pattern_feature.rs`; its panel in `panels.rs`), browser, properties, ViewCube, viewport, overlays; sketch tool state machine (`sketch_tools.rs`: Line/Circle/Arc/Rectangle/Slot/Polygon/Spline/Point, constraint tools, General Dimension) | `CadCraftApp`, `SketchTools` |

Data flow: GUI action → `checkpoint(label)` (Undo snapshot) → `part::`/`sketch::`
operation on the active `PartDocument` inside `Project` → `regenerate()` if the body
changed (rebuilds body, re-resolves every sketch) → `scene_dirty = true`.

## Rules (invariants — do not break)

1. **No `unsafe`** (`forbid` at crate level). Numbers are `f64`, mm and radians.
   Compare geometry only through `Tolerance`, never with `==`.
2. **Reference model topology by persistent name, never by arena ID or index.** IDs
   change on every regeneration. Faces/edges/vertices carry `name: Option<String>`
   (`"<feature id>:<role>"`, e.g. `Box1:Top`, `Box1:V101`, `Box1:E000-100`).
3. **Feature identity ≠ display name.** A feature's `id` is immutable and is the
   topology-name prefix; `name` is free to rename. Never derive names from `name`.
4. **Every user mutation records an Undo checkpoint first** (`CadCraftApp::checkpoint`).
   Continuous gestures use the same label so they coalesce into one step; call
   `history.break_coalescing()` when a gesture ends.
5. **Failure leaves state unchanged.** Solver failure reverts the sketch; an
   unresolvable placement sets `PartSketch::health` and keeps the last good plane
   (Inventor: sick sketch / frozen projections). Never silently "fix" user data.
6. **File format is additive.** New fields get `#[serde(default)]` (+
   `skip_serializing_if` where sensible). Breaking changes bump `FORMAT_VERSION` and
   add a migration in `document::format::load_with`. Something old builds cannot read
   (a new enum variant) bumps `FORMAT_REVISION` and adds fixtures under
   `tests/compat/r<N>/` (`CADCRAFT_WRITE_COMPAT=1 cargo test --test compat`); never
   edit existing fixtures or `tests/compat/expected.json`. Saves must stay atomic and
   deterministic; `serde_json` keeps `float_roundtrip`.
7. **Ribbon lists the full Inventor command set.** Unimplemented commands stay
   disabled with the `docs/FEATURES.md` section in the tooltip; implemented ones get
   an `Action`. Keep Inventor's command names (English), except its own brand names (owner's rule, 2026-11-02): Content Center = Component Library, iPart / iAssembly = Part / Assembly Family, iFeature = Feature Template, iMate = Connection, AutoDrop = Smart Drop, iProperties = Properties, iLogic = Rules, Inventor Studio = Render Studio, Shape Generator = Shape Optimization, ViewCube = View Cube; `.inv(..)` keeps Inventor's name for the command search only. Command ids stay (settings store them).
8. **Assembly-ready part data** (assemblies come next; don't block them):
   - a `PartDocument` must regenerate from its own features only — deterministic,
     no dependency on where/how often it is placed (it is shared by N occurrences);
   - no per-occurrence state in the part (placement, per-instance visibility/colour,
     positional reps belong to the assembly);
   - everything in part-local coordinates; assembly code transforms (e.g. picking
     transforms the ray into the occurrence's local frame — `BRep::pick_face` takes
     a local ray);
   - assembly references will be `(occurrence path, persistent name)`; cross-part
     (adaptive/in-place) references must be explicit new `PlaneRef`/ref variants with
     visible dependencies, never hidden lookups;
   - a missing referenced face/edge must surface as "health", like sketches do.
9. **Docs move with code.** Update statuses in `docs/FEATURES.md`, progress in
   `docs/ROADMAP.md`, shortcuts/UI in `docs/UI.md`, and this file.
10. **Every feature has a spec** in `docs/spec/<section>-<name>.md` (template in
    `docs/spec/README.md`): Inventor's behaviour option by option, in our own words
    (never copied Autodesk text), with our status per option. Write it *before*
    implementing; keep the statuses true (✅ only after a visual check).
11. **UI requirements** (look, colours, glyphs, command lifecycle, picking priorities,
    status-bar prompts, error/warning wording, previews) are in
    `docs/spec/0-ui.md`. New commands must meet them.
12. **Preview + manipulators + expression fields.** Every command that can have them
    gets a live preview and drag handles in the viewport (arrow for distances, arc
    for angles) that edit the same value as Properties; every numeric field accepts
    expressions and parameter names, with the `>` menu (`docs/spec/0-ui.md` §2.7–2.8).
13. **Every numeric input is the sketch's field** (owner's rule, 2026-10-23): no plain `TextEdit` /
    `DragValue` for a number anywhere — panels, in-place boxes in the view, tool dialogs all go through
    `valuefield::value_field` / `ExprValue` / `field_row`, so each one has the same additions:
    expressions with units, parameter names, the `>` menu (List Parameters, Recently Used, Measure),
    a parameter dropped on it by the pick whip, and a tolerance where the value is a dimension.
    Dynamic Input next to the cursor follows the same evaluation (`expr::eval` with the parameters).
    Panels live inside the Properties scroll area; viewport handles keep a fixed size on screen.
14. **Every command has a keyboard shortcut** (owner's rule, 2026-10-26): each `COMMANDS` entry in
    `gui/commands.rs` gets a `key` or at least one `.alias(..)` of 1–3 characters — Inventor's alias when
    it has one (e.g. `E`, `RP`, `TH`), otherwise ours, built from the command name (`SMF` Sheet Metal
    Flange, `BV` Base View). Aliases must not collide within one environment (the commands test checks
    it); list them in `docs/UI.md`; each command also gets its **own icon** (no shared generic one —
    the sheet metal commands all had one until 2026-10-26). `every_implemented_command_has_a_shortcut`
    fails for a runnable command without one; `the_most_used_letters_start_at_once` keeps E, H (part) and
    L, D, O, X (sketch) free of longer aliases. With the alias field off, multi-letter aliases gather in
    the status bar (`alias_input.rs::alias_buffer_keys`, spec 0.15 rule 2).
15. **Interface first, then logic** (owner's rule, 2026-10-26): before a new feature's logic, build its
    complete Inventor-like interface — ribbon button with icon and alias, the dialog / panel with
    **every option of the spec** (tabs, selectors, fields, check boxes, defaults, presets row, tooltips,
    status prompts, right-click menu), laid out as close to Inventor 2027 as we can. Options whose logic
    is not there yet are shown but disabled, with the spec row in the tooltip (like rule 7 for the
    ribbon). The owner checks the interface visually; only then the logic is implemented row by row.
16. **Every change is checked in the running app by the agent** (owner's rule, 2026-10-26): each new
    feature, fix or interface change is driven through the real GUI with the scripted tools
    ([Visual testing](#visual-testing): `tools/gui_win.py` on Windows, `gui_sim.py` on Linux) —
    launch, perform the user's clicks / keys, screenshot, read the screenshot against the spec. Any
    mismatch (layout, wording, missing option, wrong result, error) is fixed and checked again until
    it matches; only then the work is reported done, with what was checked. The owner's own check
    comes after that, as the final validation.
17. **Selected geometry offers its commands** (owner's rule, 2026-10-26): every command that can take
    what is selected (a face, an edge, a sketch, a feature, a body, a work feature…) as an input is
    listed in that selection's right-click menu, and starting it from there fills that input (like
    Inventor's selection menus and mini-toolbar). A new command adds itself to the menus of the
    selection kinds it accepts (`PickKind`s of its first selector).
18. **An icon is grey until its logic exists** (owner's rule, 2026-10-29): a command that has only its
    interface (rule 15: the panel opens, OK disabled) draws its ribbon icon in the disabled palette
    while the button stays clickable, and its tooltip adds "Interface only: the logic comes later". The
    icon gets its colours with the logic's first row. One place decides it:
    `commands::interface_only(action)` (`PartPlanned` / `AsmPlanned` through `Planned::has_logic`,
    `SmPlanned` through `PlannedKind::has_logic`, every drawing `DrwCmd::Planned`) — a command that gets
    its logic is added to `has_logic` in the same change.
19. **The active selector filters the selection by itself** (owner's rule, 2026-10-31): while a command waits
    for an input, only what that input takes is highlighted under the cursor and taken by a click — a frame
    member's line selector takes edges and sketch lines (no faces, no whole component lit), Chamfer takes
    edges and faces but never a vertex. A selector whose kinds depend on an option (Insert Frame's Select,
    Copy Object's Select) returns them from `PartDialog::accepts`; a whole component lights up only for a
    selector of bodies (`frame_hover`). The user's selection filter can only narrow this further.
20. **Interaction budgets** (owner's rule, 2026-10-31): a pick, a hover or a command's OK on a typical model
    stays within 100–200 ms, and an idle / hovering frame within a frame (~16 ms). Anything per frame is
    cached (edge lists per part, `asm_edges`; resolved skeleton lines); quadratic walks over a body's edges
    × faces are never per pick (`edge_ref` per edge took 4.4 s on one faceted part).

21. **Next in every command** (owner's rule, 2026-11-02): every command with more than one input has **Next**
    and **Back** on top of its right-click menu (`gui/steps.rs`): Next is the next selector, then the panel's
    values one by one in the editor next to the cursor (`gui/cursor_value.rs`, spec 0-ui §4.2). Example: sketch
    Mirror: select the lines, right click, Next, pick the mirror line; Extrude: pick the profile, Next, type the
    distance, Flip Direction in the same menu. A new command gets this by having a `Flow` (`command_ui::Cmd`, or a
    branch of `step_flow`) and by its numbers going through `field_row` or `ExprValue::cursor(label)`.

22. **Compiled files are deleted after use** (owner's rule, 2026-11-05): when the work that needed a build is
    reported, its `debug`, `release` and `doc` folders go (`cargo clean --profile dev`, `--release`, `--doc`), wherever the target
    directory is. Screenshots, logs and saved files next to them stay. Never while a build or another session uses that directory.

23. **Every pick is marked, items are shown with an icon and a text** (owner's rule, 2026-11-07): whatever a command's
    selector holds is drawn in the view in that selector's colour for as long as the command is open (a face tinted,
    an edge thick, a point or a circle's centre marked, a distance as a dimension), and what it would take is lit under
    the cursor (rule 19). Lists and rows of things (fasteners, components, families, members) show the thing's icon
    beside its description wherever an icon exists (`icons::paint_category` for library families), so a list is read at
    a glance. A command panel that shows a pick only as text is not done.

23. **Check solidcore for updates before kernel work** (owner's rule, 2026-11-06): before starting kernel work (a speed
    fix, a kernel bug, a pin move) and at least once a day while it goes on, fetch `tangency-labs/solidcore` main and
    `tangency-labs/solidcraft` main. On new solidcore commits: list those that touch `crates/solidcore/src` (tests and
    docs need nothing), rebase our fork's branch (`velog/solidcore`, `vendor/README.md`) onto them, drop our fixes upstream
    now has, rebuild, run the kernel's lib tests and our suite, repin `[patch]` in `Cargo.toml`. On new SolidCraft
    commits in `crates/smlib` / `crates/kernel`: port them into `vendor/` with a README row. Report what changed.

24. **Every plane input offers the standard planes at once** (owner's rule, 2026-12-04): wherever a command waits for a
    plane or a planar face (sketch plane, Freeform, work plane, mirror plane, section, Split, Face Draft's pull…), the
    origin planes XY, XZ and YZ (and the active UCS's) are one click away without opening the browser's Origin folder:
    a quick choice next to the selector (buttons or a drop-down) and the origin planes shown in the view while that
    selector is active. A new plane selector gets it through the shared plane-selector helper, never by hand.

## Exact kernel (SolidCraft / truck) — see `docs/SOLIDCRAFT.md`

- **Branch `solidcore-probe`:** the kernel is SolidCraft `8f67c7f` on solidcore (`kernel/exact/compat.rs`, `vendor/README.md`), and notes below about truck describe main. Open items: `docs/ROADMAP.md`, "solidcore probe". A dense point path is a polyline with mitres there: give the kernel a spline's Bézier spans (`PathPiece::Spline`).

- **The boundary's contract is `docs/KERNEL_API.md`** (every operation, the naming history it must
  give, the truck workarounds to drop with another kernel). SolidCraft paused its truck kernel work
  (its #3992) for solidcore (a Rust port of NVIDIA's SMLib); keep the boundary clean for that.
  `tests/compat/names.json` holds the face names of every old fixture (`face_names_stay`): a changed
  name breaks old files even with the same volume.

- Geometry is moving to `solidcraft-kernel` (git dependency pinned in `Cargo.toml`, MIT OR
  Apache-2.0, on truck). It is reached **only** through `kernel::exact`; no truck/solidcraft
  type leaves that module. Every call goes through a guard (panic → error).
- Our persistent names are built from its exact history (`FaceOrigin`), never from indices.
- `solidcraft-kernel` is a router over solidcore's adapter `solidcraft-kernel-solidcore`, which is patched
  (`[patch]` in `Cargo.toml`) to `vendor/solidcraft-kernel-solidcore`: the pinned commit plus our fixes, each listed in `vendor/README.md` and proposed upstream in
  `docs/SOLIDCRAFT_ISSUES.md`. Change it only there, with a README row; drop it when upstream has them.
  SolidCraft carries solidcore as a subtree (split into `solidcore-kernel`, `-blend`, `-sweep`, `-offset`… behind the facade `solidcore`): the `[patch]` maps every one of those crates to our fork, and `solidcraft-smlib` / `solidcraft-dynamics` / `solidcore-record` come from the SolidCraft pin. `vendor/solidcraft-doc` is only the old sheet metal model (upstream rewrote sheet metal, #6748). Upstream's newer builders face sheets by their curves; where our code turns a sheet itself, call the `*_legacy_sides` variant (`revolve_sheet`).
- Anything adapted from another project gets a row in `ATTRIBUTION.md`. Never read or copy
  GPL/LGPL code (OpenCASCADE, FreeCAD, SolveSpace…); never take data from commercial CAD.
- No `unwrap`/`expect`/`panic`/`unreachable!`/`todo!` in non-test code — enforced by `#![deny(...)]` in `src/lib.rs` (`clippy.toml` allows them in tests); only `gui/demos.rs` has a reasoned allow. Tests use `panic!` instead of `unreachable!` (clippy has no in-tests exemption for it).
- Regeneration (`part/exact.rs`): exact first; `Fail::User` → feature health, `Fail::Kernel`
  or an unsupported option (`Ok(None)`) → the **whole part** is rebuilt faceted (the faceted
  CSG cannot work on a converted exact body). `PartDocument::exact` tells which ran.
- `kernel::exact::to_brep` stores the kernel's triangles in `Face::mesh` (display/picking);
  seams (a face meeting itself) are not drawn. Blend faces are named after the replaced
  edge (`Fillet1:Round[A|B]`); `blend::face_matcher` finds old faceted names by feature.
- **Names that follow the kernel** (`exact::is_renamable`): a blend's corner patches and a sheet's rims and
  bends are found by the reference's point when their old name is gone; any other missing name stays a
  missing reference. Do not widen the list: a deleted face must surface as health (rule 8).
- **A taper that collapses the profile is refused before the kernel** (`kernel::offset_collapses` in
  `part/exact.rs::extrude_pieces`): since the solidcore pin the kernel builds a circle tapered past its apex (a body
  crossing itself), where it used to refuse and the faceted rebuild said "taper too large" (FreeCAD recipe 68).
- **`to_brep`'s circle fit** (`circle_through`) takes its tolerance from the samples' extent, not the radius: an S-shaped
  spline edge whose middle sample lies on its chord gave a circle of radius 1e15 that "fitted" everything, and every
  split by an open spline failed "edge start vertex is not on its curve".
- **A Cut flush with a face after the nudge** left a skin a hair off the face, with the same volume: only the
  area shows it (oracle 23, 39). `coplanar::tool_past_flush_faces` sweeps the tool past the face first.
- **Reference tests** (`tests/oracle/`, from SolidCraft): never edit `expected.json` to match
  the program; a case that cannot pass yet goes into `known_failures.txt` with the reason,
  and a known failure that starts passing fails the run. Every crash or geometry fix lands
  with a regression test. `tests/boolean_identity.rs` checks Boolean volume identities.
- Report geometry changes with measured vs expected values (volume, area, faces) and,
  for visible behaviour, screenshots taken by the agent itself.
- **Edit Feature** = `PartDocument::rollback` (build only features before k; the edited
  feature's own sketch follows that body, later sketches keep their state) +
  `replace_feature` (keeps id/name/sketch; a failing edit restores the old one). Drafts carry
  `edit: Option<usize>`; Cancel/Esc call `end_feature_edit`. Previews run on a worker thread
  (`preview_async`, `PREVIEW_PENDING`) — never compute kernel work in the frame.
- Blends never fall back to the faceted kernel (it froze the UI 15–20 s and could overflow
  the stack); chain: kernel → `loop_blend` → `wedge_blend` (chamfers of straight edges,
  Cut convex / Join concave) → feature error. Nearest-edge lookups must measure distance
  to edge *segments* (a straight edge split by a Boolean has 2 pieces ending at the same
  point; `edge_points`), and split pieces are joined (one kernel point / one prism).
- **Regeneration cache** (`part::BuildCache`, shared by clones): a step's key is the previous
  key + the feature (JSON) + its sketch's *geometry* (`ps.sketch`, never the `PartSketch` —
  its visibility flips after `add_extrude` and made every key miss). The feature's own sketch
  is updated *before* the key is taken. Work features are not cached.
- **Many profiles in one cut**: `exact::union_apart` joins tools apart from each other into one
  (SolidCraft's fast path); never cut a body once per tool (36 holes took 30 s).
- **Cuts straight through a prism** (spec 0.19 §3.2, Application Options › Part, on by default): an untapered
  extrusion keeps its `through_cut::Prism` (plane, caps, region, face indices), and so does a Box (`box_prism`: without it
  every hole pattern through a Box took the general Boolean, 1024 holes 10 s); a Cut whose tools pass through both
  caps, apart from one another, the outline and the holes, is the extrusion of the region with the tools' sections
  as holes (`exact::cut_through`, also in the pattern loop before `join_apart`) — no Boolean, the same names
  (`tests/through_cut.rs` compares every case with the general path). `transformed` keeps the prism only when the
  names are unchanged. Long jobs report through `part::progress` (`Reporter::install` per worker job,
  `progress::feature` / `stage`), drawn in the status bar after 1 s (`panels::progress_bar`).
- **Regions:** coincident pieces (a curve on a projected edge, squares on the plate outline)
  are deduplicated in `Sketch::regions`; two edges between the same vertices lost regions.
- **Circular pattern through its centre**: `copy_geometry_keeping(.., Some(center))` keeps the
  centre shared and `tie_copy` skips points a copy shares.
- **Every numeric field takes expressions** (rule 12): feature fields via `field_row`
  (equations stay with the feature, also in drafts via `apply_draft_field`); plain tool
  values via `valuefield::ExprValue` (drop-in for `DragValue`, unit from the suffix,
  parameters from `set_frame_table`). Box sizes are parameters (`length/width/height`).
- A chamfer larger than an arc of its loop: the kernel's chamfer fails; `loop_blend` cuts
  wedges along the extended lines (sharp corners). A tool face must never end on an edge of
  the result (it left sliver faces) and a cone tangent to a plane breaks truck's Booleans —
  hence `cone_corners` (cone variant) still reports "not supported yet".

## Feature workflow (mandatory, in this order)

Every feature — new or a fix to an existing one — goes **spec → interface → logic → proof**.
Never implement from memory of "how Inventor probably does it".

### 1. Specify: `docs/spec/<section>-<name>.md`
- **Where:** the section number comes from `docs/FEATURES.md`, e.g. `2.2-revolve.md`,
  `1.4-dimensions.md`. UI-wide rules are in `0-ui.md`. One file per feature or
  mechanism. Add it to the table in `docs/spec/README.md` and link it from the
  FEATURES section (`**Specification:** [spec/…](spec/…)`).
- **Hard algorithms** (blends at corners, Booleans, offsets, shell…): before inventing one,
  look up how others solve it — SolidCraft source (`~/.cargo/git/checkouts/solidcraft-*`,
  MIT/Apache, adapt with attribution), FreeCAD docs/wiki and FreeCAD run as an external
  oracle, papers. Never read GPL/LGPL source (FreeCAD, OpenCASCADE, SolveSpace).
- **Research:** Inventor Help **2027** first. Readable pages are
  `https://help.autodesk.com/cloudhelp/2027/ENU/Inventor-Help/files/GUID-….htm`;
  the viewer at `help.autodesk.com/view/INVNTOR/2027/ENU/` is JavaScript and not
  fetchable. Find GUIDs by web search (older years share the GUIDs), then fetch them
  with the 2027 path. Use Inventor Help (help.autodesk.com `Inventor-Help`, newest
  year first)
  and the API object model (`Inventor-API`). Use WebSearch/WebFetch; note the GUIDs
  in "Sources".
- **Content** (template in `docs/spec/README.md`), in English and in our own words.
  Never copy Autodesk text. Option and command names stay in English.
  1. purpose;
  2. inputs;
  3. **every option** in a table: Inventor behaviour · restrictions · our status;
  4. browser/editing behaviour;
  5. edge cases and errors;
  6. implementation (modules, topology names);
  7. sources.
- **Statuses:** ✅ done (only after a visual check), 🟡 partial (say what is
  missing), ⬜ to do, ⛔ blocked by another feature (say which). A new spec starts
  with everything ⬜.

### 2. Build the interface (rule 15)
- The whole Inventor-like UI of the feature before its logic: command entry in `gui/commands.rs` with
  an alias (rule 14) and icon, ribbon place, the dialog / panel with every spec option in Inventor's
  order and grouping, selectors with their prompts, defaults, presets row, F1 mapping.
- Options without logic yet are visible but disabled (tooltip: the spec row). Nothing may change the
  model until the logic exists (rule 5).
- Commit it, let the owner check it in the app, adjust, then go on.

### 3. Implement the logic against the spec
- Go through the spec table **row by row**. Each row you implement must match the
  described behaviour: click order, defaults, what gets constrained or named, errors.
  If you deviate on purpose, write the deviation into the row (🟡 + why).
- **Data model** in the right layer (`kernel` geometry, `sketch`, `part`, `document`):
  serde-compatible and additive (rule 6). Respect rules 1–8.
- **Unit tests first** (`cargo test --no-default-features`), one per spec row group.
  Prove the facts that can break silently: DOF and `redundant == 0` for sketch
  builders; volume, Euler and orientation for solids; persistent names; save/load
  round trip; "failure leaves state unchanged".
- **GUI** per `0-ui.md`:
  - ribbon command with an icon (`gui/ribbon.rs`, `gui/icons.rs`); the panel must
    still fit 1400 px;
  - status-bar prompt for every step;
  - preview where possible;
  - options in Properties;
  - Undo checkpoint (and `history.cancel()` on failure);
  - errors as `<Command>: <reason>`;
  - F1 mapping in `CadCraftApp::open_help`.

### 4. Prove
- `cargo fmt && cargo clippy --all-targets && cargo test`: zero warnings, all green.
- **Speed:** every new feature adds a case with a budget to `tests/perf.rs`
  (`docs/PERF.md` has the targets and the log). Over budget → look for a faster way
  (how others do it first), never just raise the number.
- **Visual test of every implemented row** in the running app (recipe below):
  screenshot, read it, fix, repeat. Only then flip the row to ✅.
- Update the spec statuses, `docs/FEATURES.md`, `docs/ROADMAP.md`, `docs/UI.md`
  (keys) and this file (modules, pitfalls) **in the same change** (rule 9).

## Visual testing

Real interaction can be scripted on this machine (X11, `DISPLAY=:0`, python3-xlib,
ImageMagick):

```bash
cargo build
WID=$(tools/gui_launch.sh CADCRAFT3D_DEMO=slot)          # or: tools/gui_launch.sh -- file.3dcadcraft
tools/gui_sim.py $WID shot /tmp/s0.png                   # look at it, read coordinates
tools/gui_sim.py $WID key s move 705 385 click 705 385 shot /tmp/s1.png
pkill -x 3dcadcraft                                      # NEVER `pkill -f` (kills your shell)
```

**Windows** (`tools/gui_win.py`, WinAPI through ctypes, no packages; same commands plus `wheel`):

```bash
cargo build
H=$(python tools/gui_win.py launch CADCRAFT3D_DEMO=slot)  # or: launch -- file.3dcadcraft
python tools/gui_win.py $H shot target/s0.png             # HWND may be omitted with one window
python tools/gui_win.py $H click 30 85 key Escape shot target/s1.png 0 0 300 140 3  # crop ×3
python tools/gui_win.py kill                              # only the launched one
```

`launch` points `APPDATA` at a fresh `target/gui-profile` (default layout, no Restore offer — the
owner's settings, presets, logs and autosaves stay untouched; `--profile user` for the real one), sizes
the client area to 1400×900 and leaves the caller's job (the Bash tool closes its children). Input goes
to the front window (the script brings it forward; the desktop must be unlocked); `shot` uses
`PrintWindow`, so it also works while the window is covered. Coordinates are physical client pixels.

Default window 1400×900: ribbon y≈60–90, browser x<250, properties x>1100,
viewport ≈ (250..1100, 110..875). Coordinates shift with layout — always take a
screenshot and measure first (crop + `-scale 300%` to locate small dots).

## How to debug a user's session

"Something did not work at the end of the last session":
1. Files are in `%APPDATA%\3dcadcraft\logs` (Linux `~/.config/3dcadcraft/logs`): the newest
   `session-*.log` (UTC times, warnings, sick features, slow regenerations, save/open/export),
   `session-*-journal.jsonl` (one action per line: `checkpoint`, `command_ok` with the feature
   JSON, `error`, `health`, `state`…), `session-*.json` (`clean_exit: false` = crash/killed),
   `crash-*.txt` (panic, backtrace, last log/journal lines). The user may send a zip from
   Help → Save Diagnostics instead. Autosaves: `…\3dcadcraft\recovery`.
2. `cargo run --example replay -- <journal>` rebuilds the part state by state and marks the first
   step whose volume / faces / sick features differ from the recording;
   `--part N out.3dcadcraft` saves the part at state N to open in the app.
3. Regression test: copy the journal into `tests/` and assert
   `diagnostics::replay::first_difference(&replay(path)?)` is `None` (see `tests/diagnostics.rs`),
   or build the failing state with `replay::part_at(path, N)`. A failed OK is an `error` line
   with `command` + `attempt` (the feature it tried): `replay::attempts(text)` lists them (with
   the state before), `replay::retry(&mut part, &a.feature)` adds one (see `tests/sweep_session.rs`).
   Journals before 2026-10-20 have only the error text — rebuild the feature by hand there.
- The kernel's expected panics go through `diagnostics::crash::guard` (no crash report); any new
  `catch_unwind` around kernel calls should use it too.

## Pitfalls already paid for

- **Tangency at a shared endpoint** (line→arc chains, slots): "distance(centre,
  line) = r" has a *zero gradient* there (double root) → the solver can't see it,
  reports redundancy and converges slowly. `Constraint::Tangent` detects a shared
  endpoint — or ends joined by a `Coincident` constraint (`joined_endpoints`; found by
  oracle case 64, which stalled at 7e-10) — and uses the first-order form (radius ⟂
  line / centres collinear with the point). Tools should still **share** point ids for
  chains and tangent arcs.
- **An arc's end held on a line it is tangent to** (the owner's arc in a rectangle): `Constraint::Tangent` uses the
  first-order form there too, as a *length* (radius along the line, mm), not a cosine: with the centre near the line the
  radius lies along it, the cosine is at its extreme and has no slope. `|distance| - r` is flat for a centre just past the
  line, so a constraint commit that does not solve is tried again from the centres shifted a little
  (`sketch_tools::solve_from_near`); only a solved result stays. A click on a line's *midpoint* snap is a real Midpoint,
  which can truly conflict. An arc with all three points fixed adds no equation (it read as redundancy on projected loops).
- **Red in the view**: back faces are drawn *under* the front faces without depth (`backfaces_under`): with depth, a
  front face's slope bias pushed its last pixels behind the flat back faces, a red rim along walls seen edge-on. Section
  views keep the old order (the back faces are the section). Red that remains means no front face there: a real hole.
- **Display triangles are not saved** and a free-form face has no tessellation of its own: a part that is not the active
  document opened with its spline wall missing (a hole, red behind it). `Project::rebuild_unmeshed_parts` rebuilds only
  such parts at open (`PartDocument::has_undrawable_faces`); rebuilding all would slow a large assembly. Never triangulate a flat face to ask (`BRep::face_is_undrawable` answers a plane whose boundary lies
  on it at once): a saved plate's cap with 1024 holes went through our ear clipping and the file did not open in 7 minutes.
- **OK builds on a copy, maybe on a worker** (`gui/background.rs`, spec 0.19 §3.3): a command's OK calls `part_job(label,
  checkpoint, work, then)` — `work` runs on a copy of the part (a worker with Application Options › Part › *Build in the
  background*, at once in tests), the Undo checkpoint is recorded only when the copy is taken, and `then` does the panel's
  follow-up (close / Apply / status) on the main thread. Never `checkpoint` + mutate + `history.cancel()` in a new OK, and
  never touch the draft's part in `work`: it is a copy, and the live part must stay as it was on failure. While a job runs
  `apply` refuses everything but view commands (`allowed_while_building`); a new path that changes the document outside
  `apply` checks `refuse_while_building`. Esc cancels (`progress::cancelled` between features).
- **`<Command>: OK (n ms)` in the log counts from when the command opened**, not the kernel's work: never read it as speed.
- **Linked files load off the main thread where they can** (`LibCache::prefetch`, `ready`; `part_file` takes the worker's
  result or waits for it): a large file's parts took a second to rebuild (one part 0.77 s), so threads per part hardly
  help. Place's list and a drag from the Files tab use it. A save's picture shows the file's top assembly when a part of it
  is active (`picture_assembly`). `gui_win.py`: `down x y`, `move`, `up` for a held drag.
- **A sketch far from its origin** (`Sketch::regions`): the merge tolerance follows the coordinates' size, the chord tolerance of the samples the curves' own extent — from the coordinates, a Ø20 circle 100 m away was sampled 10 mm coarse and made no region. Volumes of display triangles are summed from a point of the body, not the origin (`recognize::volume`).
- **Splines divide regions** (`profile_pieces`, `SplineWalk`): crossings come from samples + bisection / Newton, the other
  curve is cut at the same point, the spline by knot insertion into pieces of their own (`split_bspline`); a spline meeting
  nothing stays one edge, so old files keep their names. A tangent touch without a crossing is not found.
- **Redundancy in composite shapes:** every builder in `sketch/shapes.rs` has a test
  asserting exact DOF *and* `redundant == 0`. Known traps: circumscribed polygon with
  even N (Pitot — drop one Equal), arc slot (a construction centre arc would be
  implied by the 4 tangencies — use radial lines), centre rectangle (one diagonal
  midpoint suffices).
- **New constraint kinds:** implement residual via the `Geo` trait in
  `sketch/constraint.rs` (shared by solver and `measure`), and update `validate`,
  `references_point/entity`, `name`, `value(_mut)` and the overlay labels.
- **Offset corners at smooth joins** are double roots too (offset line *touches* the
  offset arc). `Sketch::offset` adds Tangent at those joins and every further
  constraint via `add_if_independent` (rank check) — reuse that for any builder whose
  independent set depends on the geometry.
- **Snap radii** live in `gui/overlay.rs` (`POINT_SNAP_PX`, `CURVE_SNAP_PX`) —
  use them, never literal pixels. At 8 px users missed endpoints and got
  unconnected lines. Dropping a dragged point attaches it
  (`CadCraftApp::attach_dropped_point`); its own curves are excluded from the targets.
- **`Sketch::chain` on a circle/spline** returns just that curve. Before that fix,
  the Offset hover preview indexed a circle's missing endpoints and crashed the app.
  Any helper that walks endpoints must handle closed curves.
- **Point on spline** (`PointOnSpline`) is a *signed* distance at the closest
  point (`constraint::spline_closest`), with no extra solver unknown. `|d|` has a zero
  gradient at 0. Use `Sketch::on_curve` to build any point-on-curve constraint;
  it handles all kinds and refuses a curve's own defining points.
- **Fillet/chamfer corners:** an old corner point that has constraints (dimensions,
  Fix) is kept as a virtual sharp with PointOnLine on both lines. Deleting it silently
  dropped the user's dimensions (seen in the GUI test).
- **Copies of arcs are over-constrained by default.** Each arc carries an implicit
  "end on the circle" equation, so tying all 3 arc points of a copy (pattern, and
  any future "copy tied to original") adds 1 redundant equation per arc. Tie one end
  tangentially only (`arc_center` in Translated/Rotated, see `Sketch::pattern_ties`).
- **Regeneration order:** features are built in history order, and an Extrude
  first re-resolves *its* sketch against the body built so far (`update_sketch`).
  A failing feature goes to `PartDocument::feature_health` and is skipped, so the
  part still builds. `add_extrude` refuses (and rolls back) a feature that fails.
- **Sketches have an immutable `id`** (features reference it); old files get it
  from the name in `regenerate`.
- **Consumed vs shared sketches:** a sketch is consumed if a feature references it
  (`PartDocument::consumers`). It is listed under its first feature and hidden,
  unless `PartSketch::shared` is set. Reusing a consumed sketch shares it
  (`add_extrude`). `owner_of_sketch` decides where the browser puts it.
- **Extrude levels:** `kernel::ExtrudeLevel` (offset + inset) describes any
  extrusion. Two levels give a plain or tapered extrusion; a two-sided taper adds a
  kink level at the start plane. Taper insets offset *every loop to its right*
  (outer CCW grows, holes CW shrink). A cone's rails sample differently, so ruled
  faces are tessellated with a forced common segment count.
- **Every command lives in `gui/commands.rs` first** (id, `Action`, names incl. Bulgarian,
  aliases, key, icon, places, environments, tip, spec / FEATURES section); the ribbon places it
  with `ribbon::c("<id>")` and takes label, icon, key and tooltip from there. Tests fail when a
  ribbon button has no entry (or an entry's ribbon place has no button), ids repeat, aliases
  collide in one environment, or an implemented entry has no `Action`. Ids are stored in
  settings (recent commands, later keymap / marking menus): never rename one. `bound` = the key
  or first alias already works in `shortcuts`.
- **Ribbon width:** all panels of a tab must fit the default 1400 px window
  (screenshot after adding commands). Use `.mini()` (icon only, name in the tooltip)
  for rarely used toggles before adding columns. New commands need an `Icon` in
  `gui/icons.rs`: draw it on the 16×16 grid, with `ink` + `accent`.
- **Inference settings** (`SketchTools::inference`) gate the snaps in `sketch_pick`
  and the H/V/∥/⊥ inference. Without *Persist*, `SketchTools::click` strips the
  on-curve/midpoint snaps before the tools see them.
- **Dimension text** is stored per dimension as an offset from
  `Sketch::dimension_anchor` (`dim_labels`), so it follows the geometry. Lines,
  arrows and arcs are drawn in `overlay::draw_dimension` from the label position.
  A press on a dimension's text drags the text (`dragging_dim`), never the
  geometry.
- **Sketch patterns are objects** (`Sketch::patterns`, `SketchPattern`): they record
  their source, instances, helper lines and constraints. `edit_pattern` rebuilds on a
  clone and keeps the id and suppressions. Copies cannot be deleted one by one (use
  Suppress / Delete Pattern). Geometry-picking tools use `POINT_PICK_PX` (6 px), so
  a small circle is pickable by its curve and not only by its centre.
- **Angle dimensions measure line directions.** The supplement (180° − θ, chosen by
  the placement quadrant) is *not* just another value: the residual wraps by π.
  It needs `Angle { supplement: true }` (line `b` reversed).
- **Tests on free geometry:** the min-norm solver moves *every* free point, so
  assert relative positions/angles, not absolute ones.
- **After a size changes, solve with `Sketch::solve_keeping_sides`** (`PartDocument::solve_sketch` when equations may read driven dimensions): the min-norm solver alone turned a point held by an aligned distance about the moved corner, onto its other side. Drags keep the plain `solve` (the cursor decides). `SolverOptions::hold` is only for that first solve.
- **Driven dimensions are `ParamOwner::Reference`** in `parameter_table` (read only, their value in `fixed_values`, never in `equations`): a new filter on `ParamOwner::Physical` that means "cannot be set" must name it too.
- **Signs of "offset":** a line's signed distance and an arc's radius change have
  opposite signs for the same side of a chain; `EqualOffset` compares magnitudes.
- **Status-bar `right_to_left` layouts reverse widget order** — read coordinates off a
  screenshot before scripting clicks (the "DOF" button sits left of "Relax").
- **egui text fields in popups:** call `request_focus()` only once (track a flag);
  re-requesting every frame swallows Enter.
- **Focus only a widget this frame has drawn, and never show one id on two layers**: `request_focus` for a field that opens next frame stops AccessKit ("Focused ID is not in the node list"); the same id in the panel and in a popup is an egui assertion. Both crashed a debug build on the Hole picture's labels: give the popup's field an id of its own and ask for focus right after drawing it.
- **`annotation_select` returning true skips the sheet's context menu** (`response.context_menu` is not reached that frame): an annotation that has menu items must not count its right click as taken.
- **A hover text on a context-menu item eats scripted clicks**: the tooltip opens over the item after the hover
  delay and the click lands on it (the drawing sketch's Connection Point never fired). Explain a menu item in
  the status bar or a disabled-hover text, not `on_hover_text`.
- **Scripted clicks on menus/buttons** need a hovered frame before the press
  (`tools/gui_sim.py click` sleeps 0.15 s after moving); otherwise menu items and
  even tool buttons are silently missed and later clicks go to the wrong tool.
- **egui 0.36 / eframe 0.36:** `App::ui(&mut Ui, &mut Frame)` (not `update`);
  panels are `egui::Panel::left/right/top/bottom(..).show(ui, ..)`, sizes via
  `default_size`; `ui.close()` closes menus.
- **Missing glyphs** in egui default fonts: `→`, `≡`, `⚠`, `✕`, `✘` render as boxes.
  Use plain text (`:` `Warning:`), and `theme::Glyph` for the small symbol buttons. `✔`, `°`, `±`, `Ø` work.
- **The interface's look is `gui/theme/`** (spec 0.18, 0-ui §2.1a): `theme::tokens()` = the frame's colours by name for the
  current UI Theme (`Tokens::dark` / `light`), Inter font, egui style for both themes, `theme::glyph`, `ok_button`,
  `danger_button`, `tool_button`; icons through `Palette::enabled()` / `disabled()`. A status text uses `tokens().ok` /
  `warning` / `error`, never a literal: `frame_files_do_not_gain_literal_colours` holds the frame's files to a shrinking count. Text on a drawing sheet uses `theme::sheet_font` (Ubuntu-Light, the font the PDF embeds and
  Format Text measures with), never `FontId::proportional`: that one follows the interface.
- **The view's colours are `theme::canvas()`** (`gui/theme/scheme.rs`, spec 0.18), the frame's `theme::tokens()`: never draw on the
  view with a token (a sketch's state in the UI Theme's light green was unreadable on the light view). Scene colours through
  `theme::scene_rgb`; changing a scheme needs `scene_dirty`. A see-through colour must be valid premultiplied (r, g, b <= a).
- **Pictures of the view are gamma data** (`theme::read_picture`, `ViewportRenderer::set_picture`): the shader returns them without `to_gamma`, and samples with `textureSampleLevel` (a plain sample is not allowed after a `discard` branch's non-uniform flow). Hover on the view through `theme::hover_edge()` (nothing with Prehighlight off), a pick that stays lit through `canvas().hover_edge`.
- **A command panel's OK row goes through `theme::panel_footer`**: it stays on the bottom edge while the panel scrolls.
- **`gui_win.py launch --beside` could leave the window's bottom under the taskbar** (outer y 182 on a 1032 px work area): clicks on
  OK / Cancel went to the taskbar while `shot` (PrintWindow) still showed the buttons. `launch` and `place` now move the window
  into the monitor's work area (`keep_in_work_area`; a window larger than it gets a warning on stderr).
- **Letter keys follow the app's keyboard layout** (the owner's is Bulgarian): `gui_win.py key c` presses the C key, which
  types `ц`; the alias field took that text (transliterated `ts`) and started or listed Physical Properties instead of Circle,
  so the next clicks in the view drew nothing. Aliases take the key's Latin letter (`alias_input::alias_letters`), and `type`
  sends a Latin letter the layout has no key for as Unicode text. C in a sketch has longer aliases (it only shows the list):
  script Circle as `key c key Return` or a click on its ribbon button.
- **A quantity field's unit reaches the cursor editor and the mini-toolbar** through `PanelField::quantity` (shown by
  `PanelField::shown`); `ExprValue::unit` evaluates typed text against the quantity (`shown_value`), never as unitless.
- **`gui_win.py`'s input is global, even with an explicit HWND**: it focuses the window, then sends keys and clicks to
  whatever is in front. Another session's window that came forward in between gets them (a scripted `r` opened Revolve there).
- **Drag start:** egui reports a drag only after a few pixels of travel — pick the
  target at `ui.input(|i| i.pointer.press_origin())`, not at the current position.
- **wgpu 30 via eframe:** use `eframe::wgpu` (don't add a direct wgpu dependency).
  The viewport renders offscreen into `Rgba8Unorm` with **gamma-encoded** output
  (egui samples it as gamma data); MSAA 4× when supported. Back faces get a separate
  red pipeline with larger depth bias (red = orientation bug).
- **Solver damping:** Levenberg `λ·I`, not Marquardt `λ·diag(JᵀJ)` — the latter
  lets weakly-coupled DOFs fly away (a tangent line slid 33 km once).
- **Picking order:** faces beat origin planes (origin planes are large and usually in
  front of the face the user aims at).
- **Sketch frame defaults** (Z up): origin planes XY(x=X), XZ(normal −Y, x=X, y=Z),
  YZ(normal +X, x=Y, y=Z); walls have y = +Z; Inventor itself is Y-up by default.
- **`serde_json`** needs `float_roundtrip` or f64 values lose 1 ULP.
- **Cargo** package names cannot start with a digit (`cadcraft3d`).
- **Booleans are faceted (stage 1).** Curved faces after a Boolean/Revolve are planar
  facets with `Face::facet_of` = the exact surface (smooth normals, hidden facet edges,
  `BRep::feature_edges`). Coincident curved faces must share facet vertices or the CSG
  leaves slivers: revolve angles and arc samples use a global grid (360°/96,
  `revolve.rs::grid_angles`). Facets of one surface must share one tag in
  `solid_polygons`, or every old facet edge reappears after the next Boolean.
- **Triangulation with collinear points** (split artefacts) needs scale-relative
  orientation tests (`mesh.rs::clip_ears`, no bridge through a vertex); the fan
  fallback produced overlapping triangles and broke every following Boolean.
- **Sketch ids must be unique**: demo sketches are named `Sketch1 (Slot)` with id
  `Sketch1`; `next_sketch_name` counts digits in names *and* ids. A duplicate id made a
  feature resolve the wrong sketch ("profile no longer exists").
- **Slice Graphics** discards fragments in front of the sketch plane (shader uniform
  `clip`); through the cut one sees the solid's *back faces*, so `fs_backface` paints
  them as the hatched section when slicing (otherwise red = orientation bug).
- **ViewCube** picks 26 directions from 3×3 regions per visible face (`BAND`); arrows
  and roll buttons exist only while looking straight at a face. `OrbitCamera::roll`
  rotates the image; `look_from` resets it. Pick order: Home > arrows/roll > cube regions
  > compass letters > compass ring. `viewcube::ViewCube` owns a drag that *starts* on the
  cube/ring for its whole duration (`drag_hit` feeds `on_cube`, nav is skipped via
  `cube_drag`), so new viewport drag handlers must check `on_cube.is_none()`.
  Clicks/standard views animate (`ViewCube::animate(before, &mut camera)` after changing
  the camera; `ViewAnim` slerps the view direction). The transition yields when anyone
  else changes the camera (`tick` compares with the camera it set last) — never rely on
  the camera being at its end value right after `set_view`/`cube_clicked`.
- **Orbit has no pitch clamp**: pitch is wrapped to (−π, π] and may exceed ±90°
  (upside down). The view's up is `OrbitCamera::up()` = d(eye)/d(pitch), never world Z;
  use `frame()` for (back, screen-up) and `set_frame(dir, up)` to place the camera (it picks
  the yaw/pitch branch and roll). Never test "top view" by pitch value — use the eye
  direction (`is_ortho`, `face_on`).
- **Pattern element offsets:** pattern copies are chained (`Translated` from the
  neighbour). An offset element gets `offset = own − neighbour's` and so does the
  next one (negative), so the chain returns to the grid. Defining copies (first of
  each direction, last when Fitted) cannot be offset. `SketchPattern::offsets` and
  `targets` (Pattern at Points) survive `edit_pattern`.
- **Pattern along Path** places stations `H_k` on the curve (`on_curve`) at equal
  *chords* (first chord dimensioned, the others Equal construction lines) and moves
  each copy by `H_k − start` (`Translated`). Station points are listed in the
  instance's `points` so `clear_pattern` removes them. Copies do not rotate yet.
- **Command dialogs own the Properties panel** (`0-ui.md` §2.9): while a pattern
  dialog is open, clicks go to its active selector (`SketchTools::dialog_pick`),
  `picks_geometry()` follows the selector kind, nothing is created before OK
  (`dialog_ok`), and the sketch's own properties are hidden. The pre-selection is the
  Geometry input, so a stale selection becomes the input — clear it in tests.
- **`tools/gui_launch.sh` runs the app under `timeout 300`**: after 5 minutes it
  silently exits and later scripted clicks hit nothing. Relaunch for long sessions.
- **Sketches resolve against the body at their place in history**
  (`PartSketch::after_features`), inside `regenerate`'s feature loop. Resolving them
  against the final body made a sketch on a face that a later Join swallowed "sick".
- **Model picking in the view** (idle 3D): `edge_under` (screen distance to sampled
  `BRep::visible_edges`, occluded ones skipped) beats faces; `candidates_under` feeds
  Select Other. The edge cache key is a cheap body signature — keep it when bodies change.
- **`gui/i18n.rs`**: `tr()` translates *whole* hint sentences; a changed English prompt
  silently falls back to English, so update the table with it.
- **Fillet / Chamfer** (`part/blend.rs`, `Feature::Blend`): each edge becomes a tool body
  (profile across the edge extruded along it, or revolved about a cylinder axis) that is
  subtracted (convex) or joined (concave). Edges are `EdgeRef` = two face names + hint
  point. All tools of one feature are built from the body *before* it, and targets are
  found by `Solid::name` (ids change with each Boolean). Circular edges: decide the
  sides from the cylinder *face* (its mesh and sense), never from the edge's start→end
  (a closed circle has one vertex → NaN). Tangent contact can leave degenerate slivers:
  the Boolean is retried with the tool moved 1 µm into the material, and
  `add_polygons` drops loops that collapse below three vertices.
- **Fillet/Chamfer of whole loops**: when the selected edges cover the outer loop of a
  planar face whose walls are perpendicular (lines + arcs, `cap_loop`), the loop is treated
  at once (`apply_loop`): a tapered extrusion through section levels (`ExtrudeLevel`) is the
  kept region; tool = frame − kept. Corners come out spherical; the strips are then marked
  as facets of the exact cylinder/torus/sphere (`BRep::mark_facets`). The exact tangent
  levels are skipped (near-parallel faceted faces break BSP CSG): a ~r/1000 step remains.
- **Circles are sampled on a global angular grid** (`mesh.rs`: multiples of 2π/96k from
  world X projected), so coaxial arcs of different features share facet angles.
- **GUI picking uses `PickCache`** (triangles + edge→faces, built once per body via
  `body_key`). Never call `BRep::pick_face`/`edge_faces` per frame or in loops: on a
  faceted part (10–20k faces) that made frames take 200+ ms. Normalize ray directions
  before comparing ray parameters with mm tolerances.
- **Work features** (planes, axes, points) are `Feature::Work(WorkFeature)` (`part/work.rs`),
  computed in the regeneration loop into `PartDocument::work` (`WorkGeom`, runtime only);
  others refer to them by `PlaneRef::Work` / `LineRef::Work` / `PointRef::Work` and resolve
  via `placement::plane_of/point_of`, `LineRef::resolve`, `SketchPlacement::resolve_with`.
  Any new `match` on `Feature` must handle them (no body). GUI: `gui/work.rs` (one
  command per kind; the method follows from the picks, `WorkDraft::def`).
- **Bodies have persistent names** (`Solid::name` = id of the creating feature; a
  boolean result keeps the target's name). Features pick bodies by it
  (`solids`); display names `SolidN` come from `PartDocument::bodies_before`.
- **References** of a sketch: `PartSketch::references/break_link/delete_reference`;
  ends shared by another reference edge stay linked.
- **Projections from other sketches** (`part/link.rs`, GUI `gui/project.rs`): a `GeometryLink` names its
  source by sketch id + point/entity id (`LinkSource::Sketch`) or `EdgeRef` (circular edges), and keeps the
  target points in the source's point order. `update_sketch` takes `(&mut [PartSketch], i)` and calls
  `link::apply` first, so a sketch reads its sources' *current* state: a source must come before the target
  in history (`link::order_key` = `(after_features or MAX, index)`), else the link is sick. Circles/arcs only
  onto parallel planes; a projected circle holds its radius via `Sketch::set_radius_fixed` (no solver DOF).
  Use `PartSketch::is_reference(e)` (not `reference_lines.contains`) to refuse edits of projected curves.
  The GUI regenerates on Finish Sketch when `link_dependents` of the sketch is non-empty.
- **`EdgeRef` hints lie on the curve** (`blend::edge_ref`): a curved edge's hint is half way along it, never its
  chord's middle — the kernel splits a circle into two half arcs whose chord middles are both the centre, and the
  second half resolved to the first (a projected hole rim had one arc twice). Project Cut Edges never splits the solid (the
  kernel's split + `to_brep` took 2.5 s for 36 holes, and its section curves are splines ~7 µm off the circle): it
  crosses each face's display triangles and takes the geometry from the face's exact surface (`cut_edges.rs`).
- **`SecondaryMap<K, ()>` does not round-trip through serde_json** (`Some(())` and `None` both become
  `null`: "inconsistent occupation in Slot"). Store `bool` (see `Sketch::fixed_radius`).
- **Path sweeps of a whole circle** (`sk::sweep_path`, sampled paths such as splines): one closed edge has a
  single vertex and the kernel panicked "two same vertices"; `kernel::exact::sweep::quartered` splits arcs
  into quarter turns first (lofts already did).
- **Interpolation spline handles**: `SplineFit::handle(k, n)`; an interior handle is a
  double knot (C1 there); a closed curve repeats its first point at the end of the
  point list (`closed`), so `points.len()` counts it twice.
- **Dynamic Input (HUD)** lives in `gui/mod.rs` (`Hud`, `hud_fields/apply/keys/click`).
  Tab must be taken in `App::raw_input_hook`, before egui uses it to move widget
  focus (otherwise Tab focuses "File" and the next Enter opens the menu).
- **Interpolation splines** are `Entity::Spline` + `Sketch::interp` (fit data). Their
  control points *and knots* come from `Sketch::spline_def` (chord-length parameters,
  knots at the fit points); every consumer must pass the knots on
  (`ProfileCurve::Spline`/`Segment2::Spline::knots`, `BSplineCurve::sketch_spline`,
  `Geo::spline`). Empty knots = clamped uniform (CV splines, old files). End handles
  are dimensionless (1 = chord speed); set them via `set_spline_handle_grip`.
- **Manipulators** (`gui/manip.rs`) are drawn last in `viewport` (above every preview: the sheet metal preview is
  painted see-through over the flange its height arrow lies on and hid it). They are built from the feature definition each frame
  (`extrude_handles`, `revolve_handles`); a drag maps the eye ray to a value
  (`drag_value`), snaps it, updates the dialog live but an existing feature only on
  release (one regeneration, one Undo step). They are picked before sketch drags and
  orbiting (`manip_drag`).
- **Field expressions:** feature fields go through `params::eval_field_in` on a *copy*
  of the parameter table (the dialog holds `&mut self.extrude`); drafts store the
  equation in `FeatureParams` before the feature exists, `sync_parameters` names it.
- **Sketch solver is sparse**: `solver.rs` differentiates each equation only over the
  unknowns it reads (`Eval` logs them), takes the rank by sparse elimination
  (`Echelon`), and the DOF analysis reduces "is this motion fixed" functionals against
  that echelon form — no SVD/eigen (both stay as `#[cfg(test)]` cross-checks that run on
  every lib test). Above 150 unknowns a step uses a sparse LDLᵀ in minimum-degree order
  (`sparse_ldl_solve`; CG needed ~500 iterations on the near-singular matrix of an
  under-constrained sketch) and starts nearly undamped. A new residual must read geometry **only through `Geo`** or the sparsity
  misses it.
- **Polygon triangulation with many holes** (`mesh.rs::triangulate_with_holes`): several
  holes can bridge to the same outer vertex; each bridge must attach to the *pass* of that
  vertex whose wedge holds it, and an ear test must check the edges leaving other passes
  of its corners (by position in the ring, not by index — indices repeat). Otherwise
  ear clipping stalls and the fan fallback overlaps (a 40-hole plate shaded 6× its area).
- **Selection drawing**: selected/prehighlighted faces go into the 3D scene (offset
  outward, depth-tested; `scene_sel` triggers a rebuild); edges are drawn in 2D only where
  the eye ray does not hit a face first. Overlay fills without depth showed faces through walls.
- **Perf tests and the build cache**: clones share `BuildCache`, so a timed `regenerate`
  on a clone measured cache hits (0 ms). Give timed clones `build_cache = Default::default()`.
- **Extrude starting profiles** (`extrude::default_profiles`): one region → it; many →
  every region closed by the user's own curves (no projected edge) that does not fill
  another one's hole. Window/crossing box picks profiles too (`extrude_box_pick`).
- **Edge picking under perspective**: the occlusion test must use the 3D point of the edge
  segment nearest the eye ray (`closest_on_segment`), never the screen parameter mapped onto
  the 3D segment — on a long straight edge (2 samples) that was millimetres off and the edge
  was "hidden" (unpickable). Highlights skip hidden pieces via `draw_visible_polyline`.
- **Edge middle**: `sample_edge` of a straight edge has 2 points, so `pts[len / 2]` is an
  *end*; use `select::polyline_middle` (convexity was wrong at pocket corners).
- **A blend that runs on tangentially** (an earlier round's floor arc into the floor's wall edge): SMLib cannot end it at
  that vertex (status 1001, "continues tangentially"); `part/exact.rs::kernel_blend` then blends the picks' tangent chain
  (`exact::tangent_chain`, same convexity only), as Inventor's fillets roll on. A cusp where a convex and a concave edge
  leave one vertex along one tangent is not built (solidcore #2256; `tests/fillet_tangent_rim.rs`, ignored case).
- **Chamfers of whole circles on turned parts** (owner 2026-11-13: a flange's rim whose face runs on into a cone, SMLib status
  1001 while the other rim worked): when the kernel, `loop_blend` and nothing else take them, `part/exact.rs::rim_chamfer` cuts
  (outer corner) or fills (inner corner) a ring: the chamfer's triangle in the meridian plane revolved a whole turn, for faces
  that are surfaces of revolution about the circle's axis (`tests/revolve_flange_chamfer.rs`, volumes by Pappus).
- **Fillet types** (`BlendFeature::fillet_type`: Constant / Variable / Chord / FullRound) and
  further constant sets (`sets`, fields `radius2..9`) go through `part/exact.rs::special_fillet`
  (kernel `fillet_each` / `fillet_variable_points` / `fillet_chord`); failures are feature
  health, never a faceted rebuild. Full Round derives edges and radius from the middle face
  (`select::full_round_edges`). Select modes (Loop / Feature / Solid) live in `gui/blend.rs`.
- **Tangent snap** (`Snap::Tangent`, Line tool): the end lies on the circle (PointOnCircle) and
  the line is Tangent — a double root; `Constraint::Tangent` uses the first-order form
  (radius ⟂ line) when a line end is held on the circle, like for shared endpoints.
- **Combine / Split** (`part/combine.rs`, `part/split.rs`, GUI `gui/combine_split.rs`,
  `docs/spec/2.13-combine-split.md`): bodies by persistent name; Combine's result keeps the base's
  name (so its appearance); consumed tools leave `solids` (deleting the feature brings them back),
  kept ones go to `PartDocument::hidden_bodies` (skipped by `material::add_part_meshes`,
  `PickCache`, `edge_polylines`; `body_key` includes the list). Split Face pieces are
  `<face>~<split>.<k>` (k from the tool's back) and `history::names_feature` treats `~<id>.` as a
  reference to the split. **SolidCraft's draft and shell of a convex body work on whole planes**:
  drafting one piece tilted every piece of that plane (volume unchanged) — pieces go through
  `split::draft_pieces` (a prism cut / joined per piece); a shell removing one piece still opens
  the whole plane (known gap). Split Solid: `sk::split_body` (fast imprint) with `split_by_plane`
  as fallback; never classify the parts by `measure` (0.7 s each through rounds) — use an edge
  midpoint. The new body is `<id>#2`; sections are `<id>:Cut` / `<id>#2:Cut`.
- **Shell** (`part/shell.rs`, `kernel::exact::shell`): faces are `FaceRef` (name + point);
  `exact::faces_named` gives the piece nearest the hint and `face_samples` a point on each
  kernel face (centre of its largest triangle at size·1e-4 — the kernel picks faces within
  size·1e-3). Inside uses `sk::shell`; Outside/Both/closed use `offset_faces` minus a cavity
  whose faces are pre-named `Shell1:Inner[..]`. The rim keeps the removed face's name.
  After an Inside shell the outer straight edges may be split at the floor level — select
  every piece (blends join them). Rounds ≥ the wall at an open face: the kernel refuses the
  rim; `shell_with_openings` = closed cavity + a prism of the face outline grown by
  0.001·t (a prism side along the round's tangent edge only *touches* it and the cut fails).
- **Face Draft** (`part/draft.rs`, `kernel::exact::draft`): Fixed Edge = a neutral plane square
  to the pull through the picked face's nearest edge square to it; faces with different
  neutral planes are drafted group by group, re-found by name on each result (names are
  kept). Automatic Face Chain can reach faces not parallel to the pull (a bottom round →
  the bottom): the kernel refuses those.
- **Command search and alias field** (`gui/cmd_search.rs`, `gui/alias_input.rs`): both run a command
  through `start_command` (ribbon tab forward + `apply`). Alt+S is read at the very top of `shortcuts`
  (before the "text field focused" return). The alias field takes the letter's `Text` *and* `Key`
  events, or the single-letter shortcuts fire as well. Dynamic Input takes letters only after a first
  digit / sign (then the field is an expression evaluated with the part's parameters).
- **Parameter units** (`part::expr::Unit`, format revision 17): every unit is a factor to mm / rad
  (`from_display` / `to_display`); test `is_angle()` / `is_length()`, never `== Unit::Deg`.
- **Quantities** (`part/units.rs`): equations carry a dimension per value (`Dim`, powers of mm kg s K rad
  A cd mol) and are checked against the parameter's `UnitDef` (`Unit::def()` or a user parameter's
  `unit_spec`). `expr::eval` takes `Vars` returning `(value, dim)`; `eval_simple` gives every name the
  target's dimension (only where that is true). A *bare* result takes the target's unit; a unitless
  target accepts anything (old files had `count = d0 / 10`-style mixes). Names: a parameter wins over a
  unit of the same name; after a number a name is a unit. Physical properties are values
  (`eval_all_with` fixed), never equations, and no Dimension / Feature row may reach them.
- **Suppress if health**: a condition that cannot be evaluated (its parameter left with a deleted feature) stays as
  typed and its feature gets `feature_health` "Suppress if: …" at the end of `regenerate` (the feature is built);
  `set_user_unit` refuses a unit that breaks a working condition. GUI state of a condition: `check_condition` /
  `suppress_if_state` (never evaluate it by hand in the GUI).
- **Decisions** (format revision 18): `expr::Value` is a number with its dimension, true / false or a
  text; `UnitDef::logic` says which a parameter holds. `if()` evaluates only the taken branch for errors
  (`Parser::skip`); `split_assignment` must not split `==` / `<=`. Suppress if conditions live in
  `PartDocument::suppress_if` (by feature id) and are evaluated in `evaluate_parameters` into
  `cond_suppressed` (with dependents) — every place that asks "is it suppressed" uses `is_suppressed`.
- **One visible face / edge from kernel pieces** (`kernel::smooth`): truck has no periodic faces or
  closed edges, so a cylinder comes in 2+ faces and a circle in 2+ arcs. Faces on the same *curved*
  analytic surface sharing an edge are one `smooth_group`; the edge between them is a seam
  (`is_smooth_seam`) — hidden in `visible_edges` / `feature_edges` and in `tessellate_solid`'s edge
  lines. Selection draws `item_faces` = every face of the name and its group, an edge every piece of
  `edge_group` (same circle / line, same visible faces). Planes merge only when they keep one name (the sectors of a revolved ring,
  `same_plane_sector`; Split Face gives its pieces names of their own). Geometry and names stay per piece — this is display and selection only.
- **`body_key()` runs many times a frame** (every `picker()`, every hidden-line test): it is
  cached per frame (`body_key_frame`, on only inside `ui`) and never walks face meshes —
  `BRep::bounding_box` reads every mesh position (2.4 ms on a 2500-hole plate; a selected
  face made frames take 80 ms). Keep per-frame code off `bounding_box` on big bodies.
- **"A command is open" has one place** (`gui/keys.rs`, `CadCraftApp::open_state`): a new
  draft / pick mode / modal must be added to its list, or Enter/Space and the menu's *Repeat*
  start the last command on top of it (Fillet, Hole, Work… did). Single-letter shortcuts check
  `keys::letter_alias` (no Ctrl/Alt; Alt+S is reserved for the command search). A new panel's
  OK adds `|| super::keys::panel_ok_key(ui, ok)`: `shortcuts` stores this frame's Enter /
  Ctrl+Enter in egui temp data and the panel takes it (Ctrl+Enter typed in a field also counts);
  commands with the `command_ui` flow get Enter there, not from the panel key.
- **Previews** (`preview_async`, `preview_ready`): check `preview_ready(&key)` *before*
  `self.part().clone()` (copying the part every frame made pattern previews crawl); one job at
  a time (a value changed quickly waits for the running job, then starts the newest key). A
  command whose OK would rebuild the same thing can take the preview's part
  (`preview_part` + `take_preview_part`, matched by key and `part_signature`): Pattern does.
- **Windows paths** (`docs/spec/0.6-files.md`): `canonicalize` returns `\\?\C:\…` — pass it
  through `document::library::without_verbatim` before showing or storing it; the home folder is
  `USERPROFILE` (Git Bash sets `HOME=/c/Users/…`); `C:` alone is drive-relative
  (`gui::files::drive_root`); paths handed to other programs (Explorer) need native
  separators (`Path::join`, never `format!("{dir}/x")`); paths compared with text in docs
  (`xtask assets`) are normalised to `/`. The X11 scripts in `tools/` do not run there; use `tools/gui_win.py`.
- **Presets** (`src/presets.rs`, `gui/presets.rs`, `docs/spec/0.11-presets.md`): a preset is the
  feature's JSON with only `PresetData::KEYS` kept (a key skipped by `skip_serializing_if` is
  stored as `null` = "default"), equations as `params: {field: expr}` without parameter names.
  A feature stores only `preset: Option<String>` (skipped when `None`, so no format revision).
  **New command with presets** (Hole, Pattern…): `impl PresetData for XFeature` (keys + inputs
  hidden in a setting via `strip_inputs`), add it to `builtins`/`factory`/`COMMANDS`, then the
  GUI hooks: `preset_start` when the command opens, `preset_edit` on Edit Feature, `preset_row`
  right after `panel_header`, `preset_stamp` before and `preset_used` after a successful OK /
  Apply. GUI tests never touch the user's folder (`PresetUi` is in-memory under `cfg(test)`);
  `CADCRAFT3D_PRESETS_DIR` redirects the folder for scripted runs.
- **Panels and floating windows** go through `gui/layout.rs`: docked panels use
  `layout.panel_id(name)` (Reset UI Layout bumps a generation so egui forgets dragged sizes);
  a floating window is wrapped as `self.layout.place("key", ctx.content_rect(), sized, Window…)`
  (the *last* call of the builder, so the remembered rectangle wins over `default_pos`);
  Escape-closable keys are in `ESCAPE_CLOSES`. Do not `.anchor()` a window that should
  remember its place. New persisted options: add the field to `AppOptions` and to
  `options_snapshot`/`apply_options`; loading is field by field (`lenient`), so an old file
  keeps its other values. egui's Ctrl+0/Ctrl+± zoom is off (`zoom_with_keyboard`): Ctrl+0 is
  Clean Screen. F11 is Relax Mode in a sketch and Full Screen elsewhere.
- **Resizable egui windows**: never size a list from `available_height()` minus an *estimate* of what
  follows — one pixel too much and the window grows every frame to the screen's height (the file dialog
  did). Lay the bottom out first with `egui::Panel::bottom(id).show(ui, ..)`, then give the list the rest;
  a `right_to_left` layout also takes all remaining height. A `CENTER_CENTER` pivot does not centre a
  window on its first frame (its size is unknown): use `LEFT_TOP` at `centre − default_size / 2`.
- **Preview pictures** (`part::thumbnail`, `thumbnail.png`): drawn on the CPU from the display triangles,
  never read back from the GPU (works headless, in the API and in tests; 8–10 ms for a 36-hole plate). The
  default iso view keeps saves deterministic; *Active view* makes the bytes follow the camera. `Project`
  keeps a loaded picture until the next save replaces it, so an API save of a changed model keeps the old
  picture — call `part::thumbnail::part_png` there when it matters.
- **Main window state** (`UiSettings::main_pos` / `maximized` / `full_screen`, `layout::startup_window`):
  Full Screen is turned on by `full_screen_cmd` on the first frame — given to the window builder together
  with a position, Windows dropped the frame but kept the old place and size.
- **Insertion goes through `PartDocument::insert_feature`** (all `add_*` via
  `insert_feature_checked`): a new feature lands at the End of Part (`eop`), sketches after
  it shift, the marker moves below it. Never `features.push` and never assume the new feature
  is the last one — use the returned index / `last_inserted()`; new sketches get
  `after_features = insert_index()`. `build_limit()` = min(Edit Feature `rollback`, EOP).
- **Suppressed features are skipped *before* their cache key is chained**, so the following
  keys equal those of a history without them; reorder/insert change the chain from that
  point on. Clones share `BuildCache`: a timed second run of the same edit is a cache hit.
- **History dependencies are found by persistent-name strings** (`history::feature_refs`):
  a string equal to a feature id or starting with `"<id>:"` (then a non-alphanumeric) in the
  feature JSON (minus id/name/type/sketch) or its sketch's placement/projections. Keep new
  reference fields as plain persistent names so reorder/suppress/delete see them.
- **Python file edits on Windows** write CRLF unless `newline=''` is passed; the repo is LF.
  In a Python string a `\` at the end of a line is a line continuation: a Rust string continuation
  written through a script came out as a run of spaces. Use `concat!` or one-line strings there, and
  never "fix" text with a regex whose `\s` can cross lines (it joined code into comments).
- **Work features on curved faces** (`part/work/surf.rs`) use the face's *infinite* analytic
  surface (`facet_of` for faceted faces); two-solution methods store `other` / `index`, never a
  hint point. Sketch points/lines used with other inputs become hidden in-line work points/axes
  (`WorkDraft::inline_defs`), since `PointRef`/`LineRef` cannot resolve sketches. A UCS stores its
  parts as `UCS1:XY`, `UCS1:X`, `UCS1:Center` … in `WorkGeom`. Exact cones used to come out of
  `exact::to_brep` as the XY plane (radius 0 refused by `Cone::new`); they are real cones now.
- **Sweep / Loft** (format revision 12; `part/sweep.rs`, `part/loft.rs`, `kernel::exact::{sweep, loft, loft_frames,
  loft_to_point}`): a feature may use several sketches — `Feature::sketch_ids` (profile, path, rail,
  sections) drives `consumers`, the regeneration cache key (all their geometry, or editing the
  path sketch hit a stale cache) and history dependencies. A plain sweep is `sk::sweep` /
  `sk::sweep_path`; taper / twist / rail / Parallel loft placed copies of the profile
  (`loft_frames`). The kernel's loft pairs every section with the *last* one by vertex
  directions, so twists and strongly turning paths are built in chunks (≤ 144°/segments, ≤ 60°)
  joined by Union. A whole circle as one arc (one vertex) panics the kernel's loft — arcs are
  split into quarters (`map_loop`). Holes of loft sections are lofted separately and cut (#1184).
  No faceted fallback: kernel failures and results `to_brep` cannot convert are feature health.
  `to_brep_with(.., lenient)` (Sweep/Loft steps only): a fitted line/circle missing an end falls back to the
  polyline (an intersection curve of a lofted face failed "edge end vertex is not on its curve");
  strict elsewhere: a concave partial-arc fillet (combos.rs) gave a wrong exact volume when lenient.
- **Sweep along a spline** (`sk::sweep_path`, point path): a whole circle as one arc panicked it
  too ("This wire is not simple", owner's session 2026-10-20) — `kernel::exact::sweep` splits the
  profile's arcs into quarters first. `check_bend` refuses a profile reaching past the centre of
  a bend (radius of the circle through 3 path points vs the profile carried by the same
  double-reflection frames) before the kernel sees it. An interpolation spline's end tangent leans
  towards its next points: the kernel keeps that angle, so the volume is A·L·cos θ0 (not A·L).
  Fillet of the cap edge works through our `vendor/` patch of `curveblend` (curved seams at chain
  corners); Shell refuses (B-spline walls cannot be offset).
- **A loft makes a wall per Bézier piece of a spline section** (`sk::loft`): 16 tangent walls round a 16-point oval. The kernel's sheet loft refuses to stitch such columns, so `loft_surface` falls back to the solid loft's walls (`loft_sections(.., smooth = true)` → vendor `loft_smooth`: one wall per run, four at least round a closed spline). The solid loft keeps a wall per piece: joined walls made the bottle's embossed drop take > 90 s, and they did not make an oval loft shellable (SMLib's offset still refuses; `tests/surface_goals.rs` `shell_of_lofts`, spec 5.4a F20).
- **Guided lofts** (`kernel/exact/loft.rs`, `docs/spec/5.2-loft.md`): the kernel lofts only through
  planar sections, so rails / centre line / Area Loft / conditions become ≤ 48 *stations* (planar
  degree-7 Bézier loops) lofted by `sk::loft_matched` (our vendor addition: keeps the caller's
  segment pairing — the kernel's own matching re-indexes every section to the lead and undoes a
  twist). Stations must be evenly spaced: the kernel interpolates across them with *uniform*
  parameters. Loops are oriented counter-clockwise about the direction the loft runs, never about
  the first normal (a ring turns right round). Plain Catmull-Rom shrinks a ring of sections (6 on
  a circle: −2.6 %); origin tangents get the arc length (`through`). The kernel's volume of a
  twisted ruled side (a saddle) is ~1 % low (coarse display mesh), not a geometry error.
  A section that is not square to a centre line keeps its plane: stations blend its tilt (a
  rotation vector in the carried frame) out towards the next section — square stations right up
  to it cut through it (owner's journal `tests/data/loft_centerline_journal.jsonl`, wall below
  z = 0). The kernel accepts self-intersecting lofts, so `check_folds` refuses stations that fall
  behind the previous station's plane.
- **Loft end conditions and merged faces** (spec 5.2, 5.4b): Smooth (G2) packs the stations towards its end and
  gives them a quintic Hermite blend (the kernel's cubic interpolation cannot take a second derivative); a weight reaches
  `exact::reach(w)` = 2w/(1+w) of the gap only when `LoftFeature::weight_reach` is on (new lofts; old files keep w × the
  gap — never flip that default). Merge Tangent Faces goes through `sk::loft_matched_merged` (`merge[i]` joins segment i
  to i+1); on solidcore an all-tangent loop lofts as one closed side face. Boundary Patch's Smooth is `PatchOp::smooth`
  (G2 fill, `smooth` false = the G1 patch old files built).
- **Selection filter** (`command::selection`, `docs/spec/0.9a-selection-filters.md`): the viewport
  sets `pick_filter` once per frame (`update_pick_filter`: the active selector's `PickKind`s ∩ the
  user filter, or the selector alone when that is empty). The shared pickers ask it (`cat_on`):
  `edge_under`, `plane_under`, `face_hit` (use it instead of `picker().pick` for a *selectable*
  face; occlusion tests keep `picker().pick`), `vertex_under`, `work_*_under`, `sketch_under`,
  the sketch inputs of Hole/Sweep/Loft/Coil/Rib/Extrude. A new command lists its kinds in
  `active_pick_kinds` (or has a `Flow`) and picks through these helpers. Idle picks go through
  `sel_item_at` / `sel_candidates` (raw candidates → `filter_candidates` → resolved by priority);
  never add a per-mode branch. Shift + right button sets `shift_rmb` on the press: the plain
  context menu and the Classic right-drag pan are skipped while it is set.
- **Surface bodies** (`Solid::open`) are drawn amber and two-sided; they never take
  part in Booleans (amber unless something assigned them an appearance).
- **Exact surface bodies** (`kernel/exact/sheet.rs`): Extrude / Revolve with Output Surface build
  `extrude_sheet` / `revolve_sheet` into an `ExactSolid` with `sheet = true` (`is_open()`: a full
  revolve's sheet *closes* but is still a surface). `build_features` takes them out of `solids`
  before every step except Split and puts them back after it — a new step never sees them, so it
  cannot Boolean or blend them. A revolve profile's lines on the axis are dropped (`off_axis`):
  the kernel refuses a closed curve touching the axis.
- **Split by a surface** (`exact::split_by_sheet`): each sheet face that reaches the body's box
  splits with its *extended* surface (planes/cylinders through the kernel's `Plane` / one-arc
  `Curves` tools — `SplitTool::Face` of a revolved cylinder took 10 s), faces on a surface already
  used are skipped (a full revolve comes in 3 sectors; splitting a part again along its own
  section never returned), parts are sorted by `SheetSide` (nearest sheet triangle) and joined
  per side. The Trim arrow and the classification use the same `SheetSide` (from the B-rep).
- **Split Solid / Trim by an open chain** (spline, lines + arcs): `split.rs::open_region` extends
  both ends along their tangents to a frame round the body and closes the region on the chain's
  *left* (= front, like the single-line plane); prism Booleans. Self-crossing is tested on true
  curve points (`Segment2::point`, not the control polygon) and must count *touching* segments —
  a symmetric figure eight meets itself exactly at a sample point.
- **Volumes of curved parts in tests**: `volume_at(1e-3)` is ~1e-4 off for a cylinder section
  (inscribed mesh) and the replay journal's recorded volumes are coarser still (a loft: 7178.7 vs
  7189.5); compare a split's sum with the whole measured the same way.
- **Two-sided Face Draft** (Symmetric / Asymmetric, Parting Line, Move Parting Line):
  `kernel::exact::draft_two_sided` splits by the plane (`sk::split_by_plane`), finds each
  half's pieces of the chosen faces by history origin (not by name: both pieces share it),
  drafts each half with its own neutral plane (`−pull` below) and unions them. The plane
  must be square to the pull — `draft_walls` tilts only about lines square to it. A
  Parting Line sketch is the feature's `Feature::sketch()` (consumed, cache key).
- **Automatic Blending** = `DraftFeature::faces_with_blends`: tangent cylinders *along the
  pull* next to a picked face join it (they become cones, still tangent). Without them the
  kernel refused until SolidCraft 2bddc67; now it builds the part with the rounds left out of the draft.
- **Command flow:** dialogs keep only the active selector key and rebuild `Flow` each
  frame from the definition. While a flow command is open, Enter/Space must not repeat
  the last command (it restarted Face Draft). Selector prompts must not contain `": "`
  (the i18n test treats `X: …` as a command name).
- **Shell Center** is the 2027 name; the variant is `#[serde(rename = "Both", alias =
  "Center")]` so files stay readable by old builds. Rounded Corners rounds the offset's
  sharp edges (`round_offset_corners`: convex/concave by probing material around the edge
  midpoint, edges on removed faces skipped) and forces Inside onto the general path.
- **Revolve direction**: the exact kernel sweeps a positive angle *clockwise* about the
  axis direction (seen from its tip). The start rotation (Symmetric / Asymmetric) once used
  the opposite sense and covered 45°..135° instead of ±45°; `RevolveFeature::sweep_in`
  measures To targets in the kernel's sense. Check new angle code against
  `revolve_to_with_minimum_solution`.
- **Extrude terminations not parallel to the sketch** (inclined plane, cylinder) are built
  by extruding past them and clipping (`extrude::Clip`, `exact::clip_tool`); the clip
  solids are named `<id>:End`. The cylinder clip uses a half strip 1.5 r wide so no
  Boolean is tangent. The faceted kernel refuses these.
- **`extend_face` is true by default** (serde and `ExtrudeFeature::new`: old files and API
  users always used the face's plane; false broke the feature matrix). Only the GUI command
  starts with it off (Inventor) and turns it on after a pick when needed (`needs_extended_face`).
- **Predict Boolean vs. auto-flip**: a predicted operation sets `last_op`, so
  `sync_extrude_direction` does not flip the direction for it (they would fight).
- **Breadcrumb jump to the sketch** parks the draft in `suspended_draft`; `finish_sketch`
  brings it back (so `start_feature`, which calls `finish_sketch`, overwrites it).
- **Open profiles (Match Shape)** live in `ExtrudeFeature::open` (curves, side, flag); the
  loop is closed by a frame around the body's box (`extrude::open_loop`); a Join with Match
  Shape is also intersected with that box.
- **Pattern placements need the sketches and the original's place** (`PatternFeature::placements_in` with `PlaceCtx`): a path direction or a Sketch Driven pattern without them errors. `exact::pattern` computes `near` (the middle of the copied tools / solids) and returns the placements it used; hole copies take those, never a second `placements` call. Suppressed copies keep their numbers (`all_placements` vs `placements_in`).
- **A 3D sketch has its own environment** (`Env::Sketch3d`): its single-letter aliases (L, B, D, M…) start at once (`alias_input`), the part's built-in letters are off while it is open, and Esc only steps back inside it (box / triad → tool → Finish) — a plain Esc used to run the global Esc path, whose `cancel_extrude` finished the sketch.
- **A Revolve about a model edge reads the edge before the revolve**: `build_features` puts the edge's line into `WorkGeom::edge_lines` before the step (the edge may be gone after it); later readers (manipulators, the revolve-axis closure of work features) go through `world_axis_in(.., works)`, never `world_axis` (no work geometry).
- **Feature patterns copy tools, not faces** (`part/pattern.rs`, `exact::pattern`): every
  Extrude/Revolve (and feature pattern) records its tools (`ToolSet`: solids before
  `combine`, operation, target `solids`) by feature id during `build_features` — also in
  `CachedStep`, or a cache hit leaves a later pattern without sources. A new tool-making
  feature (Hole) only has to push its `ToolSet`. All copies of one tool set go through one
  `combine(.., lenient = true)`: copies missing the body are skipped, an error only if none
  hits. Copy k's faces are `<pattern id>#k:<name>` (`exact::transformed`; no profile frames,
  so its edges get generic `E[..]` names). Solid-mode patterns skip the source lookup.
  Kernel failures of a pattern are health (no faceted rebuild).
- **Patterns of thousands** (`docs/PERF.md`, 5041 holes 7 s, 10000 in 14 s release): never mesh
  the compound tool or the result more than the display needs. `combine` skips `meets` for
  `lenient` (pattern) cuts and decides "did it cut" by the face count first (a volume only when
  equal, at a tolerance from the *smaller* of body and tool: `size·1e-3` of a 355 mm plate
  missed an r1 hole). `apart` tests copies as oriented boxes (turned AABBs of a circular
  pattern touch) from `exact::bounds`, whose tolerance follows the box's smallest side (a long
  Through All tool padded by 2 % of its length hid 1 mm gaps → one Boolean per copy, 22 min).
  `to_brep` takes all face surfaces in one `sk::face_surfaces` walk and chains loops through a
  start-vertex map (both were quadratic). Kernel side: `vendor/solidcraft-kernel-solidcore` (see
  `vendor/README.md`) — budgets that scale with the operands, no orientation meshes of joined
  or healed pieces, exact prism volumes; a lost prism history falls to
  `provenance::trace`, which is quadratic (2500 holes: 9 s) — keep the lineage budgets.
- **Appearances** (`part::appearance`, GUI in `gui/material.rs`): the scene is built by
  `material::add_part_meshes` from `SolidMesh::face_triangles` (per-face triangle ranges);
  see-through faces go to the renderer's transparent pass (`add_mesh_transparent`: blended,
  no depth write, two-sided, drawn last), never to the red back-face pass. Viewport colours
  are `(srgb/255)^2.2` (`Appearance::shader_rgb`, the shader gamma-encodes with 1/2.2);
  glTF needs true linear sRGB (`Appearance::linear`). A face override's `hint` picks the
  piece when a Boolean split one name into several (`appearance::nearest_face`). GUI
  mutations go through `edit_part` (on a copy; Undo only on success). STEP export must not
  call `exact::face_point` per face (it made the export 2.5 s) — only for split names.
- **Stepped bodies** (`vendor/.../axial.rs`): a run's rings are taken from its shell (`extract_boundaries`) so the planar face between two runs shares their edges and nothing needs intersecting; faces come in either sense from truck's sweeps, so `oriented` turns them alike by shared edges, and the outside is read off the lowest planar face (`Body::new_placed`; the orientation mesh was most of a domed nut's time). A coned hexagon's cone is one sector per corner, its rulings at the corners, so every sector lies in one sheet of the surface's parameters. Measuring what a chamfer removes on a grid over the section loses it in the hexagon's own area: integrate the depth in polar form (`chamfer_removes`).
- **A Cut's profiles touching only at corners** (the sectors of a radial grille) leave material meeting along a line: no solid holds that, the kernel refuses (`status 1001`) and the faceted rebuild came out non-manifold with a wrong volume. On that refusal `exact::extrude_corners_apart` moves the shared straight corners 1 µm into their own profiles; only then, so working files keep their geometry.
- **A wall exactly tangent to an edge on a revolved face's seam** (rim teeth as deep as the rim's chamfer, the first on
  the X axis): the kernel's Cut came out invalid or its check refused it. A refused or invalid Cut is cut again with the
  profile `exact::TANGENT_NUDGE` (1 µm) smaller, then larger (`nudged_cut`, after the corner retry), only after the
  refusal. A part with anything but boxes, extrusions, revolutions, work features and Combine is never rebuilt faceted
  when the kernel fails (`faceted_rebuilds_well`): the feature is sick (`kernel_failures_are_health`) and the rest stays
  exact. A faceted rebuild of a chamfered disc took seconds every regeneration and then refused the pattern
  (`tests/rim_teeth.rs`).
- **CI runs with `CADCRAFT3D_NO_BUDGETS=1`**: every timed assert in `tests/` must honour it (`perf.rs::within`, or
  `|| std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some()`); an unguarded one failed the Linux job on loaded runners.
  The Linux job tests release without LTO (`CARGO_PROFILE_RELEASE_LTO=false`): the thin LTO with one codegen unit linked
  ~110 test and example binaries, most of the job's 5-6 hours (the build alone took 275 min on a busy 24-core machine).
- **What a general Boolean costs** (`vendor/.../ops.rs`, `boolean_record.rs`, `heal.rs`): on a cut over a rounded box the intersection was 122 of 853 ms; evaluating an intersection curve projects onto both surfaces (~0.5 ms a point on a revolved cylinder), and the healing, the edge checks and the mesh all did. So curves known from their surfaces are written at once (`analytic_curve`: plane with plane or cylinder), and only intersection curves are sampled. Before optimising a Boolean, time `truck_boolean` against `truck_result` and `check`. A nearest-point search without a hint evaluates a whole grid (NURBS 51², revolved 101²); the grids are kept per thread (`vendor/truck-geometry/src/presearch_grid.rs`), and copying curves and surfaces costs almost nothing (1–8 ms a blend): measure before suspecting them. A wider chamfer is one ring cut (`part/exact.rs::ring_chamfer`, sides named after the old wedges' bevels).
- **Interference must see whole meshes**: the BSP classifies by the planes of every polygon, so cutting a
  body down to the triangles near the overlap box first left it open and lost 20 % of a holed plate's
  overlap (or all of it). Cut the closed body by the box with `csg::intersect` instead (`tests/interference.rs`).
- **Physical Properties** integrate the tessellation (tetrahedra from the origin); planar
  bodies are exact, the exact kernel's `measure_full` is the cross-check in tests.
  part in Booleans.
- **Holes** (`part/hole.rs`, `part/exact.rs::hole`): each centre gives tools of revolution
  (`kernel::exact::revolved_tool`), cut in two stages — every seat, then every bore through
  their floors (one Boolean each, tools joined by `union_apart`). One stepped tool per hole
  made 36 counterbores take 43 s (n^1.4) instead of 1.6 s. Tools start above a start face
  (in the air); a centre not on a face asks `exact::contains` first. Faces are
  `<id>:<role>:<k>` (k from 1). The numbers from the standards tables are copied into the
  feature (the part regenerates the same without the user's tables, rule 8).
- **Coil** (`part/coil.rs`, `kernel::exact::coil`): one kernel call per coil — `sweep_helix`
  (constant pitch, no taper), `sweep_path` along the centre (round sections), one smooth `loft`
  (≤ 48 steps, ≤ 45° apart), else `mesh_body`. Never join pieces of a coil: the union of
  B-spline pieces touching on a section failed after 83 s. Reject a loft that came back ruled
  (more faces than segments + 2): it lost 2.5 % of the volume. Never call `measure_full` on a
  helical body in a hot path (8 s for 3 turns; tests use the display triangles). Coil Booleans
  go through `coil_boolean` (faceted ring zone in ~4 mm slabs, one thread each); a Join that
  only touches the body (`inside` empty) is exact. Start and End caps can lie in one plane:
  name them by the nearer section centre.
- **Rib** (`part/rib.rs`): `Rays` (display triangles, odd hit count = inside) finds where the
  body begins; webs extrude a mitred band (`offset_polyline`) to the deepest entry + a little;
  ribs extrude curve + "shadow" polygon. Extend Profile probes along the end tangent at half
  the web's depth (from the plane itself the ray grazes the rim).
- **Modeled threads**: never cut a smooth `sk::sweep_helix` groove with the exact Boolean —
  measured 2.5 s for half a turn through a bore, > 60 s once it crosses a plane, 8 turns
  did not finish in 15 min. `kernel::exact::cut_threads` splits the solid into the exact
  rest and a ring zone around the thread and cuts only the zone with `faceted_boolean`
  (36 stations a turn; zones in parallel). Grooves are recorded per feature and cut after
  the last feature (`finish_threads`, cached), so no later Boolean meets a faceted zone.
- **Thread zones are cut in slabs** (`exact::slab_threads`, 2 turns each, parallel): the
  faceted Boolean grows faster than the groove (M8 × 11 turns in one zone 13.6 s, slabs 1.6 s).
  A slab's mesh is only the stations reaching into it (`GrooveHelix`, stations on a fixed
  10° grid so neighbours share triangles). Slabs fail by chance where a plane lies near a
  face of the body (`ThreadGroove::avoid`) or a row of the bore's facets: a failed slab moves
  its planes, then merges. Every slab must pass our `to_brep` + `validate_solid`. A slab cut
  out of a very large body is imprecise (planes tilted 1e-6, circles 1 µm off: the kernel's
  tolerances follow operand size) and always fails: `square_to` detects it, `near_zone` cuts
  it again from the body in a box around the zone.
- **A bore reaching the far side** (Distance ≥ the thickness) is cut as Through All: its cap on
  the far face / cone in the air sent the kernel's Cut down a 6 s path (sometimes invalid), and
  a groove "stopping square" there put its corners exactly on the far face (150 s, then refused).
- **`faceted_boolean` history**: one edge whose origin `Sources::edge` could not tell (`None`)
  dropped the whole result's history (all face names). Patched in `vendor/` (no origin instead).
- **Replay vs. sketch edits**: the GUI does not regenerate while a sketch is open, so states
  journaled then carry the old body; they are marked `in_sketch` and the replay does not compare
  them. Finish Sketch regenerates. A replay "difference" on an old journal at Edit Dimension /
  Drag inside a sketch is this, not non-determinism.
- **Thread zones are matched by their box, not their middle**: the zone's top used to
  follow the hole tool's start margin (1 % of the part), so on a thin plate of a large part
  its middle lay above the plate and the groove was skipped silently (the owner's "the thread
  makes no geometry"). `ThreadGroove::zone_box` is the match; the groove runs one pitch past
  the face; a groove no solid takes is the feature's health. Fine threads in thin plates of
  very large parts (300 mm, M3) fail in the kernel's faceted cut (its circles in so large a
  face are approximations; SolidCraft's whole-body cut fails too) — reported, not hidden.
- **Hole sketch**: centres are Center Points (`sketch::PointStyle::Center`); edge dimensions
  of the Hole panel become `project_segment` reference lines (associative, by vertex names)
  plus `PointLineDistance` dimensions of the hole's sketch at OK; `PartDocument::project_edge`
  is also the sketch's Project Geometry (straight edges only).
- **Tabs of one file share one project** (`gui/doc_tabs.rs`, spec 0.6 §3.2): a tab is (group, document, view); the group's project / Undo / saved state live in the app's fields when the active tab is of the group, else in exactly one `DocTab` with `holds` (`take_holding` moves it). Never write a tab's `project` or read its `dirty` without `holds`; open another document of the file with `open_document_in_tab`, never `activate_document` (that replaced the assembly: the owner's "opening the part closes the assembly"). A file open in another tab stands for itself in assemblies (`share_open_tabs` → `LibCache::take_open`, keyed by the tab's signature). An assembly's pending edit of a linked file (`linked_edits`) is not written over a file saved after it began (`Project::linked_bases`).
- **Document tabs** (`gui/doc_tabs.rs`): the active document stays in the app's fields (`project`,
  `part_id`, `history`, `file_path`, `saved_sig`, camera, selection); the others are `DocTab`s in `tabs`
  (the active slot is `None`). `switch_tab` first calls `leave_document` (Finish Sketch, every draft
  cancelled) — a new draft field must be cleared there too, or it points into the wrong document. An
  inactive tab cannot change, so its `dirty` is taken once at the switch. New / Open / drop add a tab
  (no "save changes?"); quit asks tab by tab (`quit_dropped`).
- **Measure into a field** (`gui/measure_pick.rs`): a field asks through egui temp data
  (`request_id` → `(field id, unit)`), the answer comes back as `result_id(field id)` and `value_field`
  takes it as its commit; the Edit Dimension box sets `DimEdit::text`. While it runs, the view's click is
  removed from the `Response` (`flags`), so the open command does not pick the same click; Esc is taken
  at the top of `shortcuts`.
- **Hole placement dimensions** (`gui/hole_dims.rs`): `DimRef::Draft` (this command's clicks,
  `HoleDraft::dims`) and `DimRef::Sketch` (the hole sketch's `PointLineDistance`, on the working copy
  `HoleDraft::sk`, loaded by `hole_load_sketch` on Edit Feature, written into the part at OK and put
  back on failure; `rev` keys the preview). Arrows go through `ManipOwner::Hole`: the dragged target is
  found once by grip (`hole_drag`, cleared on release) because `Handle::field` cannot name it.
- **Countersinks** are tapered discs (`exact::cone_tool`, as SolidCraft's `extrude_tapered`): a tool of
  revolution with the same cone took 2.6× longer in the Boolean. A **90°** countersink whose ring lies on
  one planar face square to the hole (`ring_on_square_face`) is instead the kernel's equal chamfer of the
  bore rim after the bores (`exact::chamfer_circles`, faces renamed `<id>:CSink:k` / `FarCSink:k`; 36
  holes 40 s → 2.3 s); its cone tool still goes into the `ToolSet` (Pattern / Mirror copy it) and is cut
  when the chamfer fails. The far side's `Rays::exits` distance counts from `o`, not from the probe start. Cones still take truck's general path
  (ROADMAP K4: ~0.33 s a hole, more than linear in one feature) — measure before adding cone tools.
- **Hole data for drawings**: `PartDocument::holes()` (filled during regeneration, also from
  cache hits via `CachedStep::extra`). Pattern / Mirror must push `h.transformed(&m)` copies
  (with the element index in `copy`) into `hole_instances` at their place in the loop.
- **Cylinder face side** (`hole::cylinder_face`): decide shaft vs hole wall from the face
  mesh normals against the radial direction; `Face::sense` of an exact-kernel hole wall
  said "Same" (the Thread fit check called an M8 tapped hole a Ø6.6 shaft).
- **Revolved cones** (drill point, countersink) come back from `sk::face_surface` without
  an analytic cone (our `Surface` is a plane there); don't test for `Surface::Cone`.
- **Cosmetic thread texture** (`part::hole::ThreadBands`, renderer pipeline `threads`,
  `viewport.wgsl::fs_thread`): one sleeve per `CosmeticThread` (2 rings, phase
  `h/P ∓ θ/2π` per vertex), lifted `BAND_LIFT` (0.016 mm > the kernel's 0.01 mm display
  tolerance + `BAND_SAG`) towards the air, built in `build_scene` only. It is blended as
  `2·src·dst` over the shaded face (no depth write) so it keeps the appearance and light — no
  per-face colour lookup. Pattern / Mirror push `c.transformed(&m)` copies into
  `extra.cosmetic` like holes (a mirror flips the hand). `fwidth` must come before the
  `discard` (uniform control flow); `renderer::tests::viewport_shader_validates` runs naga on
  the shader. Option: `AppOptions::thread_texture` (Application Options → Display). An assembly gathers every occurrence's threads into one sleeve mesh (`occurrence_threads`); the library's preview draws outside threads as helix lines (`draw_preview_threads`).

- **Assemblies (A1)**: the active document is `part_id` — a part *or* an assembly of the same project
  (`activate_document`; the browser's other documents open on double-click). While an assembly is
  active, `part()` is the empty stand-in, `viewport` hands over to `assembly_viewport` right after the
  ViewCube, `build_scene` to `assembly_scene`, Properties / the status prompt / the browser tree to
  `gui/assembly.rs`, and `apply` refuses commands whose `Command::valid_in(Env::Assembly)` is false
  (File / View / Help / Undo / Options are valid everywhere; `Envs::ANY` means *part + sketch*). Ribbon
  tabs follow `Tab::shown(assembly)`. A new viewport feature for parts must stay below that hand-over.
  Occurrence meshes are the part's display meshes moved per occurrence on a scene rebuild
  (`material::add_part_meshes_at`); picking caches `PickMesh` per `DocRef` by `body_signature()`.
  Components are reached only through `with_part(DocRef, f)` (`gui/place.rs`): a part of the same file
  or a **linked part file** (owner's choice 2026-10-23: Inventor's file model — the assembly is its own
  file, Place links part files by a relative path; `LibCache` loads + regenerates each file once and
  reloads it when its time changes). Linking needs a saved assembly (`Pending::Place` after Save As).
- **Representations** (`assembly::reps`, GUI `gui/reps.rs`, spec 3.9): occurrences and relationships always hold the active
  representations' state, so readers need no change. `CadCraftApp::reps_tick` syncs that live state into the active entries once a
  frame (a locked view stores nothing); `activate_*` syncs, then `compose` writes the new state, and the GUI solves through
  `asm_try` (rule 5). A new per-occurrence display field must join `OccDisplay`; a command that adds or deletes components or
  relationships must call `reps_refuse_structure` (they belong in [Primary]).
- **Variants** (Inventor: Model States; `part::variants`, `assembly::reps`, GUI `gui/variants.rs`, spec 3.9): the active variant follows
  the live state, so never edit the active entry directly (the next sync overwrites it): go through the table's `Set`s or activate another
  first. Maps by id are lists of pairs (`id_map`): a `u32`-keyed JSON map fails inside the internally tagged `DocumentData`, though a direct
  round trip of `AssemblyDocument` passes (test through `Project::save` / `load`). `DocRef::variant` = which variant an occurrence places: read
  parts only through `with_part`, compare documents with `.base()`; `DocumentData::references` / `remap_references` see base references and
  keep the variant. A new row kind is a `RowKey` + a cell in `assembly_table` or `variants_table` + its case in `apply_set` / `set_variant_info`.
- **A vertex in a Mate is a `GeomRef::FacePoint` read as a point** (`relation::for_kind`): a snapped point is a frame for joints, and `is_axis_like` is true of a frame, so read a Mate's ends through it. `Solved::sick` also lists what cannot be met (geometry found), not only lost geometry. Assemble moves its first selection by solving a copy with the target grounded, then adds an ordinary relationship with nothing left to do (`gui/constrain.rs::assemble_commit`). Glyphs and free motions: `gui/asm_relations.rs`, `Solved::free`; Show Constraints / Show Joints are `RelGlyphs::all` / `joints`, a glyph's ends are read through the cached `relation_local` (never `asm_local_geom` per frame), a joint glyph's drag locks the value while it lasts and puts the lock back at release (`relation_glyph_grip`). A relationship in focus (selected / hovered row, a motion link's two) is `gui/rel_focus.rs`: its tints go into the overlay (`add_rel_focus`, kept by a hash, `rel_focus_tick` sets `overlay_dirty` only when the focus changes), its glyph through `RelGlyphs::focus`, one right-click menu (`relation_menu` → `RelCmd`) for the row and the glyph; glyph → row is `select_relation` + `Reveal` (the component node unfolds, the row scrolls). BOM item numbers and static quantities: `AssemblyDocument::bom` (`assembly::bom::BomEdits`), by part number.
- **Assembly constraints (A2)**: data in `AssemblyDocument::constraints` (`assembly::relation`), solved by
  `assembly::solve` (6 unknowns per free component, turn about its own origin scaled by 50 mm, min-norm
  Levenberg, dragged component weighted). GUI changes go through `asm_try` (solve a copy, commit only when
  it converges — rule 5); drags call `asm_solve(Some(id))` after each move, then `adapt_drag` (an adaptive part stretches
  with the drag: `adapt::adapt_dragged`, the drag's goal a weak residual of the joint solve). Plane normals are *outward*
  (face sense); a circular edge's normal is the outward normal of its planar face (a hole rim points out
  of the hole), which Insert's Opposed / Aligned rely on. `GeomRef::Origin { occurrence: ASSEMBLY (0) }`
  is the assembly's own origin (identity, never solved); `Work { id }` reads `PartDocument::work`, so
  resolve through `relation::resolve_in(part, r)`, not `resolve_local(body, r)`. An Angle's residual is the angle itself (`atan2(|ua×ub|, ua·ub) − d`), and at exactly 0 / 180° the vector `ua ∓ ub`: `cos θ − cos d` is a double root at the ends (the solver stopped ~1e-4 rad short, DOF left open).
- **Joints (A3)** are `ConstraintKind` variants (Rigid … Ball, `is_joint()`) with `locked` / `min` / `max`
  on `Constraint`, so the browser, Suppress / Delete and `asm_try` serve them unchanged. The solver turns
  their geometry into frames (`Geom::as_frame`, `assembly::joint::frame_of`) *in part coordinates* before
  moving it — a frame's x axis must turn with the part. A plane face's point is its area-weighted centre
  (the joint origin snaps there). Limits: a value past one is locked at it and the solve runs again.
- **Sheet metal (S1)**: `kernel::exact::sheet_metal` (SolidCraft's `solidcraft_doc::sheet`, a git dependency
  at the pinned commit) → `part::sheet_metal` (rule, `Feature::SheetFace` / `SheetFlange`) →
  `PartDocument::sheet_models` (runtime, one `SheetState` per sheet body, also in `CachedStep::metal`).
  Sheet steps' cache keys include the rule (a new thickness must rebuild them). Flanges store the sheet's
  own edge names (`SheetEdge`), resolved through the model. A sheet changed by another feature (Hole, Cut)
  refuses further flanges (its face count changed) until S2 keeps cuts in the model. GUI `gui/sheet_metal.rs`.
  `solidcraft-doc` is vendored too (`vendor/solidcraft-doc`, rows in `vendor/README.md`): Width Extents are our
  `add_flanges_spans`. A converted sheet (`Feature::SheetConvert`) has no sketch curves: `ksm::convert` names
  its base edges `E<k>` and tags its panels `<id>.<k>`, or `edge_name` returns nothing (no flange could be
  picked on it). `PartDocument::with_box(id, ..)` names the faces `<id>:Top` — use `"Box1"` in tests.
  Hem / Fold / Contour Flange / Unfold / Refold / Cut are one feature type, `Feature::SheetOp` (`SheetOp` enum,
  `kind` tag; regeneration in `part/exact.rs::sheet_op`) — a new sheet operation is a new `SheetOp` variant
  (format revision), not a new `Feature` variant. SolidCraft's hem rolls *round* the edge (past it by
  gap + T); a fold line through an existing bend is refused by the kernel.
  GUI (`gui/sheet_metal.rs`): one `SmDraft` holds the `Feature` being defined (`SheetFace` / `SheetFlange` /
  `SheetConvert` / `SheetOp`) — its `flow()` is the selector list, `build()` makes it (new or Edit Feature through
  `replace_feature`, which must list each sheet feature type), the preview is its own worker job (`SheetUi::job`)
  returning the new faces' triangles + edges (`new_faces`), drawn see-through in `sm_view`. The command is
  `Cmd::Sheet` in `command_ui` (right-click menu, Enter, Esc, prompt). Corner Seam corners come from `base_pairs`
  (a corner relief moves the bends' ends off the corner, so `corners()` sees none).
  A sheet edge is `<panel>:<side>:top|bottom`: a second click switches to the other face's edge
  (`sm_other_face_edge`), Ctrl+click removes. A Flange's own corner settings (`corner_shape/size/gap`,
  `seams` by edge index) are applied in `ksm::flanges_model` by swapping the model's `relief`/`gap` for its call.
  **Further Bends** (`SheetFlangeFeature::bends`, `FlangeBend`): bend `k` stands on `<prev tag>.<n>:far:<side>` of every
  panel of the bend before (side = that bend's edge face, toggled by `flip`: same face = same turn, a U); its panels
  are tagged `<id>-<k>.<n>`; fields `height<k>` / `angle<k>` (`bend_fields`). The levels only change the model
  (`ksm::flanges_model`) and the solid is made once (`ksm::sheet_solid`): one solid per level took 4× as long.
  A sheet metal Cut's profiles are `PartSketch::own_regions` (projected edges do not split them): a rectangle
  sketched across a face's edge is one profile, which Cut Across Bend carries over the bend (owner's journal
  `tests/data/sheet_cut_across_journal.jsonl`). Old Cuts still resolve their profiles by the seed point.
  Commands with a panel and no logic yet (rule 15: Bend, Contour Roll, Lofted Flange, Rip, Corner Round, Corner
  Chamfer, Punch Tool) are `Action::SmPlanned(kind)`: `gui/sm_planned.rs` holds the panel state (`Planned`, not
  saved), carried in `SmDraft::planned` with a stand-in `feature`, so selector rows, picks (`Pick::Item`), Esc and
  prompts are shared; OK stays disabled. A selector row's label is its widget id — two rows must not share one.
  Flange corners: `vendor` `corner_pairs` walks corner pairs level by level (base → returns → returns on returns);
  a closed corner stops a bend short of its parent's end, so walking existing levels uses `near_far_end`, not
  the exact `on_far_end`. The Flange / Hem hover offers only edges `ksm::can_flange` accepts (a 2D trial on a model
  copy, cached per edge in `SheetUi::free`).
  Hem types (`SheetOp::Hem::hem_type`, revision 43; `ksm::hem_shape`, vendor `add_hem_shape`): `None` = a hem saved
  before them (SolidCraft's `add_hem`: gap = inner radius, rolled round the edge) and must keep that geometry; typed
  hems trim the edge's panel by the first bend's outer radius (Inventor: the outer face stays at the edge) and fold
  over the picked face. Inventor's flat lengths and heights are the expectations of `tests/sheet_hem_types.rs`.
  Bend (`SheetOp::Bend`, revision 45; vendor `join_bend`): the second face's sheet becomes flanges of the first (its
  face the last flange's `shape` panel, mapped by `region_to_flat`); regeneration drops its solid and `metal` entry
  (`part/mod.rs`: the sheet that is not the result's). Only a one-face second sheet: when only the first is plain the two
  swap (`ksm::is_plain`), so the kept body may be `other`. Edges of different lengths bend over their shared part
  (`aligned` = Aligned to Side Face). Planned-panel items of its edges are `<body>|<sheet edge>`.
  Imported sheets (`SheetConvertFeature::recognize`, revision 46; `ksm::recognize` in
  `kernel/exact/sheet_metal/recognize.rs`): panels walked across round bends on the base face's skin, each next
  panel a flange `shape` through `region_to_flat`; the refolded volume must match the body's (else refused).
  The Convert panel sets `recognize` whenever no bend edge is picked.
  Unfold of chosen bends (revision 48): vendor `SheetBody::open` (flange indices) lays a bend's zone flat as a strip of
  its parent panel (`cells`: `Piece::Panel(parent)`) and skips its motion in `fold`; `stay` keeps a panel's folded
  place (`world`). Bends are named by flange tag (`ksm::bend_tag_at`). Face naming goes through
  `panel_faces_at` (one flat computation for all faces: per face it took 4 s on an unfolded box). Rays given to
  `face_hit` must be unit vectors when the hit point is used (`o + dir * t`).
  Rip (revision 50): a converted closed shape keeps its body and `SheetState::closed` (`ClosedSheet`: the body, the
  base point, the rips); `sheet_of` refuses it and the flat is `None`. Each Rip walks the converted body again
  (`ksm::recognize` with every rip): gap strips split the planar faces into pieces, each piece a panel of its own;
  Face Extents leaves its bend out. On an open sheet a rip is a Cut (`ksm::rip_open`).
  Cut extents (revision 52): `SheetOp::Cut::direction` `None` = a Cut saved before (keep its old modes); with a
  direction every extent is vendor `CutMode::Span` (signed distances along the sketch normal: whole walls cut out,
  partial ones pocketed) or `Next`; Default = `ksm::cut_side` (towards the nearest parallel wall). `sheet_op`
  resolves Cut To's `PlaneRef` through the `plane_of` closure given by the regeneration loop (body + work planes).
  Flange Between / Height To (revision 53): `FlangeRef` (point or plane) resolved by the `resolve` closure of
  `exact::sheet_flange` into `RefAt`; Between becomes per-edge offsets, Height To the first bend's height from the
  virtual sharp. Edge Select Loop is GUI only (`SmDraft::loop_mode`; the face comes from `picker()`, the Edges
  selector's filter leaves faces out).
  Contour Roll (revision 55, `kernel/exact/sheet_metal/roll.rs`): the section = the faces of a 1 mm Contour Flange
  in the sketch plane, joined one by one (`planar_regions_boolean` does not join regions within its second set),
  revolved; the state's model is a Contour Flange as wide as the unrolled length (its flat is the roll's), so
  `SheetState::rolled` blocks further sheet features (`blocked()`). Planned panels' sketch curve items are
  `<sketch id>|<entity key>`.
  Lofted Flange (revision 56, `kernel/exact/sheet_metal/lofted.rs`): a strip of triangles thickened and made a
  B-rep of planar faces by vendor `polyhedron_body` (`mesh_body` gives a mesh body with no B-rep: `to_brep` shows
  nothing). Faces named `<id>:Smooth:<side>` are one smooth face for display (`smooth.rs::same_facets`). The flat is
  developed over the coarse strip (one triangle across each generator); `SheetState::extra_bends` holds a Press
  Brake's bend lines. A zero-size viewport (a minimised window) made `OrbitCamera::projection` panic: the aspect
  falls back to 1. Model vertex picking tests
  visibility along the ray through the point's own pixel (`vertex_under`; the cursor's ray hid edge midpoints).
  Laser-ready corners are per Flange feature (`relief_placement`, `laser_corners`; serde defaults = the old
  behaviour, so `tests/compat` sheet fixtures keep their volumes and face names — never change corner geometry
  of old files without such a field). Corner reliefs (Round / Square) are cut-outs in `SheetBody::holes` about the crossing of the bends' centre
  lines (bends and base stay whole; `corner_relief` / `reliefs_fit`, all of a feature's or none). A return's
  bend end is mitred (`SheetFlange::mitre`: Hermite nodes (s, u, du/ds) of a curve in the flat, `mitre_end`;
  every reader of a bend end goes through `end_offset` — `zone`, `bend_end`, `bends()`), the parent's end
  leaning back when the bend must start in from it (`retract_far_end`). Flat-pattern outlines are checked for jogs by
  `tests/sheet_metal.rs::flat_steps`; `cargo run --example flat_dxf -- file out_dir` dumps a project's flats.
  The flat pattern is unfolded once per sheet step result: `SheetState` caches the flat, its extents and
  its B-rep (`OnceLock`s, cleared by building a new state) — never unfold per frame (the Flat Pattern
  view's Properties did, 50–150 ms a frame). Face / Cut / Contour Flange / Fold consume their sketch
  (`add_consuming`: hidden, or shared).
  Corner Round / Corner Chamfer (`SheetOp::CornerRound` / `CornerChamfer`) are cut-outs of the flat (vendor
  `rim_corner` finds the corner by its rim faces `<panel>:rim.<edge>`, `cut_corner` adds the region); their
  faces are named through `SheetBody::corner_faces` *before* `panel_face_at` (a round took a rim's name or
  `Bend:k`). Their GUI is the planned panel with logic (`Planned::has_logic` / `op` / `from_op`;
  `SmDraft::sync` keeps `feature` in step, `stub()` = no logic yet). An inside corner is filled, not cut: the fill region goes to
  `SheetBody::adds` with its panel (`None` = base) and is unioned into that panel's cell and the flat. An inside corner is filled, not cut: the fill region goes to
  `SheetBody::adds` with its panel (`None` = base) and is unioned into that panel's cell and the flat. Their preview shows only their own faces
  (every touched rim changes; drawing the whole sheet made frames take 0.9 s).
- **Aborts leave no crash report** (owner's Cut crash 2026-10-26: Windows `0xc0000409`, subcode 7 = `abort()`;
  a stack overflow aborts too). The desktop binary links a 64 MB main-thread stack (`build.rs`; Windows' default is
  1 MB and OK builds features on the main thread), and `diagnostics::activity` writes the last checkpoint /
  preview into the session sidecar, which the next start logs as `previous session … ended while: …`. The
  Windows event log (`Get-WinEvent` Application, id 1000) shows the exception code.
- **`finish_sketch` must not force the ribbon tab**: it returns to `tab_before_sketch` only when the Sketch tab
  was showing (it used to jump to 3D Model after every command, since commands call `finish_sketch` first).
- **Drawings (D1)**: the active document can be a drawing (`is_drawing()`); `viewport` hands over to
  `drawing_viewport` *before* any 3D work and `build_scene` returns nothing, Properties / browser / status
  prompt go to `gui/drawing.rs`, `apply` refuses commands whose `valid_in(Env::Drawing)` is false (File /
  View / Help / Undo / Options are shared, like in assemblies). A view's lines are never stored: they are
  computed on a worker thread from a *copy* of the part and cached by `(DocRef, body signature, frame)`;
  the frame draws "Computing view..." until then. A hidden piece lying on a visible line (tolerance
  0.025 mm + size·1e-5: two features sample one circle differently) is not drawn — the front view of a box
  showed every back edge dashed over the front ones. A first-angle and a third-angle top view are the same
  picture; only the placement differs (`ViewFrame::projected`). Silhouettes are view edges too, after the model's
  (`hlr::silhouette_chains`: `<face>:Sil<side>[.<k>]`, named from the face and the view only, never from mesh points;
  a cylinder's / cone's put on its exact surface — the mesh's silhouette lies up to r·(1 − cos(π/n)) inside, 0.03 mm on
  a Ø50): a new `ViewModel` builder must fill `faces` and each `SmoothEdge::face`, or its silhouettes cannot be dimensioned.
- **Section participation** (`drawing::participation`, GUI `gui/drawing_participation.rs`, spec 4.15): which components a
  section view cuts is decided in the GUI (part Properties `IProperties::section`, `Occurrence::section`, the view's
  `participation` and `display.standard_section`; standard = a Component Library file or a generated shaft) and handed to
  the worker as `hlr::Aligned::uncut` (instance prefixes `o<id>/`, part of the lines cache key). `ViewModel::mesh_owner`
  chains cut faces per component (`ViewLines::section_owner`, alternate hatch via `render::hatch_groups`): a new
  `ViewLines` filter (breaks, fences) must carry `section_owner` with `section`.
- **Overlay View and view representations** (`ViewKind::Overlay`, format revision 77; GUI `gui/drawing_overlay.rs`): an overlay
  sits on its parent (`aligned_position`, `move_view`), `reps_of` gives the parent's representations with its own position;
  its lines are turned phantom in `sheet_lines` (`overlay_lines`: visible → dashed, `effective` style HiddenShown). Parts
  lists read BOM rows by `parts::ModelKey` = (model, `ViewReps`): a view in another variant has its own rows.
- **Parts lists and balloons** (`drawing::parts`, GUI `gui/drawing_bom.rs`, spec 4.4, format revision 25): nothing
  of the BOM is stored — `Tables::build` (once per frame per sheet) reads the rows through a callback and the
  item numbers through the drawing's parts lists (sort / renumber / Item overrides), so balloons follow them.
  Overrides are keyed by part number. Annotations needing them resolve through `annot::resolve_in`
  (`resolve_with` passes empty tables: parts lists / balloons come out as `NoView`). An assembly view's model
  is `ModelJob` (copies of the components for the worker); its cache key is `assembly_signature`. A linked
  assembly's own links are relative to *its* file (`AsmSrc::File`), not to the drawing.
- **`AsmUi` is reset on every file open / tab switch** (`reset_asm_ui()` in five places; it keeps only `libs`, the
  linked part files — dropping them rebuilt every linked part on each switch to an assembly tab, 0.8 s): an
  application setting kept there is lost and the next settings save writes the default back (the browser's
  Assembly / Modeling View did). Settings live on `CadCraftApp` (`asm_browser`, `select`). Subassemblies
  (`assembly::tree`, spec 3.1a): BOM levels come from `ComponentInfo::assembly` (`bom::rows_in`), Interference
  checks the parts inside one by one even with *Treat subassemblies as components* (then `interference::merge_by`
  sums them: one mesh of touching parts is no closed solid), Physical Properties recurse in `component_physical`.
  Replace / Copy /
  Mirror (`assembly::replace`, `assembly::copy`, GUI `gui/asm_replace.rs`): a mirrored part is a copy with a
  solid Mirror (Remove Original) about its YZ plane, placed by M · T · D (rigid); Replace's Browse reuses the
  Place window (`AsmUi::place_for_replace`).
- **Component patterns** (`assembly::pattern`, GUI `gui/asm_pattern.rs`): a `Lookup` reads geometry, feature patterns *and* edge points (`path`, for `Layout::Path`, revision 78: `relation::path_in`; `Lookup::geometry` has none) — the copies are ordinary occurrences listed in
  `ComponentPattern::elements`; `pattern::place` moves them from their sources at the end of every `asm_solve` /
  `asm_try` (also with no constraints), and `solve` never frees an element (`is_element`). `AssemblyDocument::remove`
  handles patterns (a source takes its pattern, a copy leaves a gap). Associative layouts read the part through
  `pattern::Lookup::feature` (`feature_instances` = `PatternFeature::placements` as rigid motions); `follow_patterns`
  re-places them when an assembly is opened or shown again (a part's count may have changed). Planned assembly panels keep the geometry of
  their face / edge picks in `PartDialog::refs` (aligned with `picks`), so a command's logic never re-parses labels.
- **Flexible subassemblies** (spec 3.1a S5, `assembly::flexible`): a nested component's place in its holder is
  `Occurrence::child_transform` (the holder's `flex` entry when flexible, else its own `transform`) — never read
  `child.transform` of a nested occurrence directly. Solves go through `flexible::solve` (GUI `solve_copy`) and their
  results through `flexible::apply` (it writes `flex` too); a plain `for (id, t) in &s.transforms` loses the flexible places.
  A drag of a part inside is `Drag::inside` (the first-level component); `assembly::mechanisms` builds the arm and delta-robot
  samples (joints on UCS work features) and `solve_in` solves a project's assembly GUI-free, as the app does.
- **References into subassemblies** (spec 3.1a S3): a `GeomRef`'s `sub` is the path below its occurrence; resolve it only
  through `asm_local_in` / `relation::resolve` (geometry in the *top* occurrence's coordinates) and find its part and world
  placement with `geom_part` — never `a.find(g.occurrence())` + `with_part(o.component)` (that is the subassembly, no part).
  Faces / edges are picked over `pick_parts()` (every part at any depth), not over first-level occurrences.
- **Create In-Place** (`assembly::create`, GUI `gui/asm_create.rs`, spec 3.10 T1): a new document of the design file placed
  with its XY plane on the pick (`create::frame_on`) and Flush to it; until Edit in place (T2) the new part opens in its own
  tab. Edit in place (T2) makes the part the active document and draws the rest of the assembly around it from
  `AsmUi::in_place` (`in_place_scene`, valid only while `came_from` is that assembly). A subassembly node lists its components read-only (`asm_browser::nested_rows`, `AsmSub::Part` selection).
- **Edge picking in an assembly** (`constrain.rs::geom_under`, `command::depth`): the occlusion test takes the edge's
  point nearest the eye ray; the face it bounds never hides it (hit a pixel away, it is "in front" at a grazing view —
  with a 0.1 mm margin no plate edge could be picked), any other face does past two pixels of depth. A margin of 2 % of
  the distance, used until 2026-11-23, let the edges and vertices of the plate *behind* win over the face in front. What
  lies behind is reached through Select Other (rest ~1 s, or → / ↓ at once; `cons_select_other`), and Constrain's
  faces are lit in the scene's overlay (`add_cons_faces`, depth-tested), never painted flat over the view. Select Other
  never opens over a popup nor again under the cursor that just picked (`depth::may_open`).
- **BOM** (`assembly::bom`, `gui/bom.rs`): computed every frame from the occurrences and each component's
  Properties (`bom_info` through `with_part` / `part_file`); only `IProperties::bom_structure` and
  `Occurrence::bom` are stored.
- **Properties** (`document::iprops`, `gui/iprops.rs`): on `Document::properties` (skipped when empty);
  standard keys in `STANDARD` are stored in files — never rename one.
- **Model edges have their own GPU buffer** (`SceneGeometry::add_edge_polyline`, used by
  `material::add_part_meshes*`): the visual style draws, hides or dashes them; grid, axes and overlays stay in
  the plain line buffer. New model-edge drawing must use `add_edge_polyline`, or styles will not affect it.
- **Projected curves and closed profiles** (owner's box, `tests/project_box_lip.rs`): the face outline of a new
  sketch projects curved edges as `LinkSource::Edge` links sharing the corner points (`add_curved_outline_edge`);
  a curve that is no circle becomes an interpolation spline (`link::curve_shape`, fixed point count). Model
  vertices sit up to ~2e-6 mm off their curves and the solver leaves ~1e-6: `exact::closed_loop` makes every
  joint of a profile exact before the kernel (which refuses gaps > 1e-6, "profile loop is not closed"), a
  projected arc's centre goes onto its chord's bisector, and `to_brep`'s circle ranges run between the
  *merged* vertices (`curve_range` snaps a start a hair below 0). A Join whose profile is bounded by projected
  face edges starts its tool a hair inside the body (`exact::extrude_from`; flush walls took the kernel 22 s
  to fail); other joins keep their exact tools — old files' face names depend on it. Two regions bounded by
  the same curves (crescents) are told apart by the profile's seed (`ProfileRef::resolve`).
  A Cut whose every curve is projected or fixed (a section from Project Cut Edges, holes included) has the
  body's own walls as its walls: when the kernel finds no result it is retried with the profile grown by
  size·5e-4 into the air (`extrude_from`'s `grow`; 0.01 mm on a 100 mm plate still failed — owner's Test2).
  With holes that hold material somewhere (columns under blind holes) that grown tool still found no result on
  the kernel at d4eeedb: `exact::section_cut_tools` cuts in two, a slab without holes down to just above the first
  material in a hole, then the rest starting in the air it left, so no cap crosses a hole a hair from its wall.
- **Body operations return the surface bodies themselves**: `build_features` puts the sheets back after every
  step *except* a `BodyOp` (Delete Face changes or makes one); a new `BodyOp` must append the untouched sheets
  (`thicken` does). Delete Face (`part/exact.rs::delete_face`, `kernel/exact/delete_face.rs`): Heal only over
  planar neighbours (kernel), Lump or Void through our `vendor` `delete_shell`.
- **Compat expectations are appended by hand**: `CADCRAFT_WRITE_COMPAT=1` rewrites `expected.json` / `names.json`
  in another order; keep the old text and add only the new entry (the r34 commit did).
- **Body operations are one feature type** (`Feature::BodyOp`, like `SheetOp` for sheet metal): Delete Face, Move
  Bodies, Copy Object, Replace Face, Stitch, Trim… are new `BodyOp` variants (each a format revision), never new
  `Feature` variants. `build_features` passes them the surface bodies (`sheets`) as well; their kernel failures are
  `Fail::User` (health), never a faceted rebuild. A thickened face flush with the body's sides merges into them
  (the sides keep their names; walls are named only where they stand apart).
- **Save As to `.ccpart` / `.ccasm` / `.ccdrw`** (`storage::save_as_kind`, spec 0.6a H2): the other documents go to their
  own files first (Separate All, subassemblies too), then the file is saved again. Undo history is cleared after it.
- **Subassemblies of linked files** (`assembly::tree::Linked`, `CadCraftApp::linked`): every tree function takes the linked
  projects; a nested occurrence's `component` is in *its own file's* terms — use `Leaf::component` / `Nested::component`
  (rebased onto the top file) or `tree::rebased` for a copy of the assembly. `library_path` also finds the links of loaded
  linked files (`LibCache::links`). Edit in place of a linked part (`InPlace::linked`) opens its file's tab with copies of the
  other parts; `reset_asm_ui` keeps that `in_place`, Return hands the tab's project to `LibCache::take_open`, and closing a
  tab calls `LibCache::forget`. Drawing views walk the tree too (`drawing_bom::drawing_leaves`, `hlr::Instance::sub`).
- **Cross-part references** (`part::context`, `assembly::context`, spec 3.10 T3, revision 44): a part keeps `ContextRef`s =
  source + a *copy* of the geometry in its own coordinates; `PlaneRef::Context(id)` resolves from `WorkGeom::context`
  (filled from the copies at the start of `build_features`; `add_context` fills it at once). Only
  `assembly::context::update` writes copies (on Return from Edit and Manage › Update) — never look a source up while the part
  regenerates. A sketch-plane click on another component is `PlaneRef::Context("")` + `AsmUi::pending_context` until
  `take_context_plane` adds it after the Undo checkpoint. `asm_solve` (outside a drag) and `asm_try` end in
  `context_follow` (Update + solve, ≤ 8 rounds); inside it solve with `asm_solve_once`, never `asm_solve` (recursion).
  Edges are one reference each (`ContextCurve`: line, circle, arc, spline — revision 51); a face or a loop is many
  (`face_outline`, `edge_loop`), added all or nothing by `project_context_edges`. Find an edge's loop by the edge itself,
  never by "nearest loop to its hint" over sampled points (a straight edge samples as its ends).
  Changes made from an assembly to a **linked** part file (adaptive size, cross-part copies) go into
  `Project::linked_edits` (serde skip, `Arc`: Undo snapshots carry them, `files::signature_of` counts them,
  `save_linked_edits` writes them after the assembly's Save); every reader of a linked part prefers them
  (`with_part`, `linked_from`, `context::part_in`) — read a linked part any other way and it is stale.
- **Adaptivity** (`assembly::adapt`, spec 3.10 §3.4): `PartDocument::adaptive` (sketch / feature ids) +
  `Occurrence::adaptive`. When the rigid solve does not hold (`adapt_follow` in `asm_solve`, and `asm_try` before it
  refuses), the part's free sizes and the joined free components' placements are solved *together*
  (`solve::residuals_at`); nesting the rigid solve inside does not work — it tilts the part to shrink a gap it cannot
  close and the outer step sees no slope. `apply` sums the offsets of one point's x and y unknowns (setting them one
  by one dropped the x). The result is written into the part (rule 8).
- **Cross-part edges** (revision 47): `ContextGeom::Curve` copies reach sketches through `WorkGeom::context_curves`
  (`WorkGeom::add_context` fills planes and curves; use it, never insert into `context` by hand) and
  `LinkSource::Context`. `assembly::context::edge_shape` gives straight edges too (`link::edge_shape` refuses them).
- **`git stash` is shared by every worktree**: in a worktree with only new (untracked) files, `git stash` saves
  nothing and `stash pop` applies *another session's* stash. Never stash in a shared repo; commit or use a
  scratch branch.
- **Ribbon panels collapse** (`ribbon::collapsed_panels`): when the open panels' spans (measured each frame they
  are drawn open, egui temp data per tab) exceed the width, `COLLAPSE_FIRST` panels collapse first, then others
  from the right, `COLLAPSE_LAST` (Sketch, Create, Modify, Constrain, Exit) last — one button each that drops the
  panel down; then folded panels that fit beside the rest open again (a wide one folded last left 200 px empty). A span includes its separator and spacing (12 px per gap was 100 px short). Keep everyday panels in
  `COLLAPSE_LAST`; still check a new panel at 1400 px.
- **Planned part commands** (`gui/part_planned.rs`): a new one is a `PartPlanned` variant + `pages` + `icon` /
  `section` / `about`, a `pp(..)` entry in `commands.rs` (alias, own icon) and a ribbon place; a selector's kinds
  decide what a view click (`part_planned_click` via `sel_item_at`) and the selection at start fill. Scripted key
  presses (`gui_win.py key g`) send no `Text` events, so multi-letter aliases need `type grl`. A part item picked
  for a selector of many inputs keeps that selector active (only `SINGLE_KEYS` advance: a second edge went to Vector);
  an on / off button (Alternate All Faces) is listed in `TOGGLE_BUTTONS` and read with `check`. A `Num` row's suffix other than ` mm` / `°` (` N`, ` MPa`, ` %`) is a quantity (`ExprValue::unit`): shown with its unit, typed `2 kN` converts, the stored number stays in that unit.
- **Thicken of free-form surfaces** (`kernel/exact/thicken.rs`, `tests/thicken_surfaces.rs`): the kernel
  fits a spline face's offset as a B-spline within a tolerance — Optimized tries 0.01 … 1 mm (≤ 2 % of the
  distance), only a "can't be fitted" error is retried. The fit's (u, v) span comes from a *continued*
  closest-point walk round the boundary (`vendor` `surface_offset.rs::fit`): independent searches on a
  revolved face jumped turns and poles (a 190° egg came out 6× too thick). A profile meeting the axis
  with a free spline end is a cone tip — refused; give the spline end handles square to the axis.
  `exact::faces_named` ranks by the distance from the hint to the face's *triangles* (several faces share a
  name — revolve sectors), ties broken by the sample point. Thickening every face of a closed solid is
  `exact::offset_solid` (a Boolean with its own shell finds nothing). Check volumes with Steiner's formula
  ((V_out + V_in)/2 = A·t + 4π/3·t³ for a closed convex surface, A·t for an open smooth one) and Pappus.
  On solidcore (`vendor/README.md`): SMLib's check can refuse a fitted offset whose exported net is fine but for a
  seam a few nm open (straightened before giving up), a fitted wall can pass 2^18 control points, which
  `solidcraft_geom` will not evaluate (the sheet is halved and thickened again), and an offset of a face on its own
  (full-turn spline, pole) fails where the thicken of the same faces holds (`offset_by_thicken`).
- **Face names must not depend on the display mesh's last bits**: `exact::face_samples` takes the largest
  triangle, and on a cylinder many are equal up to rounding, so the sample lands elsewhere on Linux.
  A name decided by "is the sample within a tolerance of X" must not have a face straddle that window
  (a bend's cylinders were named after the rim they hang off on Windows only; CI red 10-25..10-27).
  `face_names_stay` diffs as multisets; check a new naming rule on both CI jobs.
- **A face name can be on several bodies**: Split Solid leaves the names of the faces it cuts on both parts
  (`Extrusion1:Top` is the top of A *and* of B). A feature resolving a `FaceRef` among bodies must use
  `exact::faces_in_solids` (nearest piece over every body), never "the first body that has the name" — Shell,
  Delete Face, Face Draft and Split Face of the second body worked on the first one's piece. `tests/multi_body.rs`
  covers a split plate worked body by body.
- **A Join flush with a face's whole outline** (a lip round a box rim: the outline projected, offset inwards, the ring
  extruded out of the face) is `exact::face_slab_join`: the face thickened into a slab (Union = gluing, 30 ms) and the
  profile's holes cut back out. The plain tool's Union found no result after a minute and the part went faceted. A
  plane's section of a round is an exact arc (`vendor` `splitface.rs::fit_on`); a spline section 0.01 mm off broke it.
- **Walls from a spline edge are cubics over runs of fitted arcs** (`common::prism_smooth`): as exact arcs, or as one cubic per short arc, they follow a circle so closely that the kernel takes them for cylinders and its own check then refuses them by nanometres (`CUBIC_LIFT` lifts a short cubic off the circle). Fewer walls also made a Lip 3-4x faster. A prism's two ends use one division (`cubic_runs`), or a drafted wall cannot pair them. Tangent cubics share a face name (one wall in the view; a few short ones still draw their seams). A bead's foot depth shows nowhere, so `lip` retries other depths when the kernel's intersection gives up on its flush wall.
- **Offset ends that already meet are one joint** (`common::offset`, `JOINED`): model vertices lie up to ~2e-6 off their curves, and intersecting a line with the arc it is tangent to is a double root. No intersection left a straight piece 1e-7 long in the chain, and the kernel's extrude refused it (status 1001) on boxes rounded either way.
- **`select::edge_convex` reads tangency from the normals at the edge's ends**: its side test sees a flat face leave a curved one by the chord of the triangles, so the seam where a wall runs into a rounded corner counted as sharp, and Rule Fillet's Free Edges sent it to the kernel, which refused the whole feature.
- **GPU errors are logged** (`ViewportRenderer::new`: `on_uncaptured_error`, `set_device_lost_callback`); buffers over
  `max_buffer_size` are left out and the view texture is clamped to `max_texture_dimension_2d` (a validation error
  makes egui-wgpu's next upload panic): a surface
  "Validation" status then egui-wgpu's "Failed to create staging buffer" panic (owner's crash 2026-10-27, Extrude after
  Project Cut Edges) left no cause in the log. Text boxes that open for typing use `valuefield::focus_all` (text selected).
- **Free-form faces in sectors** (a revolved or swept spline): the exact kernel's B-spline faces carry a
  placeholder plane; `kernel::smooth::same_free_form` treats pieces with the same name whose mesh leaves that
  plane as one face (no seam drawn, one pick). Revolve open curves: `RevolveFeature::open` (surface only).
- **The status bar's "ms" is the CPU work of a frame** (measured in `App::ui`); `unstable_dt` (time between
  frames) grew while the mouse stood still and looked like a slow view.
- **Surface commands** (`part::surface_op`, `kernel::exact::surface_ops`, GUI `gui/surface_cmd.rs`, spec 5.4):
  `BodyOp` variants of format revision 37 built from the planned panels' picks (`PartDialog::items` keeps the
  `SelItem` and the clicked model point per selector). Edges are `SurfEdge` (a face's name + a point on the edge);
  find the edge again by the distance to its *segments* (a straight edge samples as its two ends — a tie picked
  the wrong edge). A Sculpt / Stitch body closed by a rim patch may come out inside-out: check its volume's sign
  (`surface_ops::reversed`); a revolved dome closed that way still fails the kernel's Boolean.
- **Closed shells from our builders must face out before `Body::new`**: a negative volume at its coarse mesh makes it
  re-mesh 50× finer to check (stitched tangent bridges: 10 s); vendor `stitch` turns the shell round first
  (`orientation_volume`), so its closed result faces out — do not mesh it again to check (Loft's Output Solid spent
  1–5 s there), and never test "faces out" with `exact::contains` per point (each call re-meshes the body: 290 s).
  Nearest-parameter searches along an edge start from the previous point's (u, v): without a hint truck scans the
  whole surface first (tangent bridge directions: 1 s → 60 ms).
- **Bounded Trim** (spec 5.4a T2, `part/surface_op.rs::trim_pieces`): a closed sketch loop or a tool of several walls
  divides the surface first (Split Face) and removes pieces; a tube of walls along one direction is cut by its section
  (`exact::walls_section` → `SplitBy::Curves`), since each wall's extended surface would cut across the whole face. A
  piece's side is taken at its triangle *farthest* from the tool (one beside a circle fell on the wrong side of the
  sampled curve). Sketch curves join into chains end to end (`kernel::join_chains`); a whole circle is one closed arc.
- **Drawing layers are pens in the display list** (`Prim::Pen { color, plot }`, `render::sheet_list`): every group
  (border, a view's visible / hidden lines, hatching, section lines, labels, each annotation) starts with its layer's
  pen, and a layer that is off leaves the group out. `paint_prims` (highlight / preview colour) ignores pens,
  `paint_prims_styled` follows them; the PDF skips non-plotting layers. A new drawn group must push its pen
  (`DrawingStyles::pen(layer)`); an annotation's layer is `Annotation::layer_name` (own layer, else Object Defaults:
  dimensions → Dimension, centre marks / centrelines → theirs, everything else → Symbol). `DrawingDocument::fix`
  adds the standard's built-in layers an older drawing lacks (`DrawingStyles::complete`).
- **Blends of an inclined hole's rim**: the cylinder meets the face in an ellipse the kernel splits into pieces
  (B-splines). Fillet takes them as one chain; Chamfer did them edge by edge and refused the second piece — the vendor
  `chamfer` now tries the whole chain first. An exit over a corner of the part (two faces) is still refused; the kernel's
  `blend` must not retry all orders of such edges (24 orders took 100–200 s on the main thread).
- **Plastic panels** (`gui/plastic.rs`, `gui/plastic_diagram.rs`): a selector the options do not use goes in
  `PartDialog::sel_hidden` (hidden, no picks); `draw_planned_picks` draws every planned panel's picks in the selector's colour.
  The picture's numbers are the panel's rows (`num_mut`), so a new option needs only a `Pic::length` / `chip`. A section's
  polygons are filled as one mesh: separate antialiased triangles show their seams. Fields saved in a plastic op that change
  how an old file builds (`join_first`) default to the old way, or `tests/compat` catches the changed face names.
- **Plane selectors (rule 24)**: `command_ui::selector_row` draws `quick_planes` (XY / XZ / YZ, the UCS planes set each
  frame by `set_quick_ucs_planes`) under every selector whose kinds contain `PickKind::Plane` (`takes_planes`); the choice
  comes back as `RowEvents::plane` and each panel applies it (planned panels `PartDialog::quick_plane`, Split, Face Draft,
  sheet metal, the work feature panel); an origin plane as a pick is `select::origin_item` (`Origin:XY`), read back by
  `plane_ref_of`, never as a work plane id. The sketch-plane pick shows the same buttons at the view's top left, and
  `plane_selector_open` shows the origin planes while a plane selector is active. A selector of model faces only is no
  plane input.
- **Planned panel rows**: `command_ui::selector_row_with` ends its grid row itself; a second `end_row` after it left an empty row under every selector. A face-only selector of an assembly planned panel picks through `face_under_pub` (`planned_geom_at`): through `geom_under_with` a frame member's edges a few pixels away beat its face. A field a calculator solves for (`mech_calc::row_off` FOUND) gets the solved value each frame (`sync_solved`).
- **Planned panels with logic** (`Planned::has_logic`): options still without it are drawn disabled through
  `Planned::option_off(label, choice)` (a check box, or one choice of a radio row). A selector of whole bodies (Copy
  Object's Body mode: kinds `Body`/`Surface` without `Face`) takes the body of the face under the ray
  (`picker().pick`), since the pick filter leaves faces out of `plane_under` / `sel_item_at`.
- **Loft between edges** (`LoftSection::Edges`, revision 41): the loft step gets the part's bodies (solids + surface
  bodies, `LoftFeature::build_in`) to find the edges; two edge sections → `exact::surface_ops::bridge_edges` (vendor
  `bridge_edges`: ruled B-spline between the chains, own edges). A fill of the 4-sided loop (`fill_loop`) was tried first
  and failed on curved trim edges (3e-3 mm off its tolerance).
- **Break views keep true coordinates** (`drawing::brk`): a view's lines, edges and annotation points stay in the
  view plane's true coordinates; only `Placement::to_sheet` pulls the pieces together through `ViewLines::breaks`.
  Map view → sheet with `to_sheet` and sheet → view with `Placement::to_view` (or `breaks.lengthen`) — a hand-written
  `position + (q − center) · scale` (or its inverse) draws or picks a broken view in the wrong place (the GUI's line
  painter did). A new `Placement` literal takes `breaks: lines.breaks`.
- **Sketches outside the 3D view** (drawing view sketches): `overlay`'s sketch functions take a `&dyn Projector`
  (world point → screen), not the `OrbitCamera`; a drawing sketch's plane is `Plane::xy()` = the view plane, and
  `gui/drawing_sketch.rs` maps it through the view's `Placement` and the `SheetCam`. A new overlay sketch function
  must take a `Projector` too, or drawing sketches cannot use it. A view sketch takes the keys in `shortcuts`
  (`view_sketch_keys`) before the drawing's letters, and the Sketch tab's commands at the top of `apply`
  (`view_sketch_action`; `ribbon::for_env` greys what `view_sketch_takes` refuses, `State::drawing_sketch` shows the tab).
- **Coedge senses in `to_brep`** come from each face's display triangles along the edge's samples. A face meshed with
  its own points on an edge it borrows has none there: it runs the edge the other way from the face that does, else its
  geometry decides (it silently got `Reversed`, and closed shells failed validation "edge … used 0× forward, 2×
  reversed"). The geometry's "is this face inside-out" asks the kernel's `contains` (rays at
  B-spline faces, ~0.1 s a point) once per *face* (`flipped` in `add_solid`): per edge it took 17 s on a 78-face supplier
  part. Parity of rays through the display triangles is not a substitute — it accepted a self-intersecting fillet. Loft bridges: a face whose boundary edges stray from its surface is not meshed at all (0 triangles,
  a hole in the view): bridge rows run through 256 points of each edge (64 was not enough on a trimmed wavy edge), so
  the surfaces' own edges can bound them and Stitch / Output Solid close without gaps.
- **Stitch matches edges by geometry** (vendor `stitch`): the same ends and the middle of one on the other curve (two
  curves along one edge are parametrised differently — the parameter middles of a loft bridge's spline and a trim edge
  were millimetres apart), and an edge carrying another edge's vertex within the tolerance is cut there first
  (`t_junction_pieces`). Without both, surfaces split at different places never closed.
- **Free edges of surface bodies** (`exact.rs::add_solid`): an edge listed with one face used to be taken for a seam
  (both senses, broken loops, not drawn — surfaces showed no outline). In a surface body it is a free edge when the
  face's triangles run it one way only; in solids the old rule stays (a seam listed once). `s.is_open()` walks every
  shell: take it once per body, never per edge (it doubled a 5 s Cut).
- **Bosch Rexroth T-slot outlines are fitted, then cached** (`Section::walled_fit`, spec 6.1 §3.11a): wall, corner blocks and core are searched (~10^4 outline evaluations) so the outline has the catalogue's area and second moments; the result is kept per section in a static map, so `loops()` stays cheap. `properties()` returns the published `Ix` / `Iy` (and `torsion()` the published `It`) where `profiles.csv` has them; the outline's own values are `outline_properties()`. Published moments are in *our* axes: a catalogue's Ix of a section wider than high (40x80L: h 40, b 80) is our `Iy`. A straight `prism_between` (both ends square) sweeps under `Validation::Off`: SMLib's check of the sweep was two thirds of its time (~0.7 ms a side) and finds nothing such a sweep gets wrong; the slanted-end path keeps its checks.
- **End caps and reused members** (`Frame::caps`, `FrameMember::reuse_of`): a reused member has no `built` shape and its cuts are its source's, so treatments, Change and caps are refused on it; deleting a source hands the part on (`promote_reuse`). Plate outlines are `Section::cap_section` + `member_part`.
- **Member ids of a frame are ids of its own document** (`frame_asm`), not of the active assembly: `is_top_frame_member` for an id of the active one (ids collide), `frame_selected` / `frame_set_selected` instead of `asm.sel`, stored references through `frame_geom_up` / `frame_skeleton_up` before drawing or showing them.
- **A reversed arc in a path has a negative angle** and the kernel's path tangents ignore that sign (it refused a line-arc-line chain as turning back): `exact::sweep::exact_segs` gives it as the same arc about the opposite axis. A curved frame member is a Sweep along a copy of its path in a sketch of the part; `skeleton_line` stays straight-only (`CURVED`), `skeleton_run` is the general one.
- **A frame's skeleton in a variant** (owner's batch 2026-11-12): `tree::part_of` gives a reference with `DocRef::variant` as the part standing in that variant only when `Linked` holds it (`Linked::insert_variant`; GUI-free `tree::with_variants`, the GUI's `frame_linked()` from `LibCache`'s variant parts). Frame code reads the skeleton through `frame_linked()`, never `linked()`; `frame_sub::sync_links` copies the source's variant onto its reference occurrence. Insert Frame's list (`gui/frame_list.rs`, `PartDialog::skel`) keeps each row's own placement aligned with `PartDialog::skeletons`: change the two together (`pick_skeleton`, `drop_skeleton`). Overlap checks (`frame::lines_overlap`, `overlap_drops`, `overlapping_pairs`) are cached per member transforms in the GUI (`member_lines`), never per frame.
- **Frame members are never Booleans at their ends**: a cut square to the member is the extrusion's end, a slanted (mitred)
  end makes the whole member one `BodyOp::Prism` (revision 57: the section pushed along the member onto both end planes —
  lines stay lines, arcs become exact conics — joined in one kernel call `exact::prism_between`; ~15 ms, a Trim Solid per
  end was ~0.4 s: the kernel's split traces the section and its spline edges are slow to mesh). Only Notches are Booleans.
  Earlier: a Trim Solid of a rounded SHS by an inclined plane is ~0.4 s in the kernel (an
  Extrude To an inclined work plane was 6 s); `assembly::frame::solve` therefore rebuilds a member only when its `Shape`
  (length, extensions, cuts) changed and runs the rebuilds in parallel. Never re-run every member on each solve.
- **A face's outer loop is the longest one in space** (`exact.rs::split_outer`): it once compared the edges' *parameter*
  ranges (a line 0..1, an arc its angle), so a tube cap's hole and outline tied and the hole could become the outer loop.
  Bodies with the kernel's meshes looked right; a body read from a file (no meshes) was triangulated inside out (frame
  members sketched on a work plane: a third of their mass, red caps). Check new B-rep code with a save + load.
- **Properties cannot widen** (`layout.rs`, a child `Ui` the panel does not grow with): a row too long is cut, so wrap
  it (`horizontal_wrapped`). A wide row used to move the view at the first dimension of a sketch.
- **The value next to the cursor is the panel's field**: it registers in `field_row` / `ExprValue::cursor` each frame
  and commits through `measure_pick::result_id`, so it needs no command code. Its Tab, Esc and first digit are taken in
  `raw_input_hook` (Esc in `shortcuts` would cancel the whole command). Scripted `key 5` sends no `Text` event: use `type 5`.
- **A sketch's view moves only at its first dimension and at Finish Sketch** (owner 2026-11-06): `keep_in_view` watches assemblies only; the first dimension's auto-scale (`apply_dimension_text`, `DimEdit::fresh`) scales the camera about the sketch origin with the sketch (`OrbitCamera::scale_about`), and Finish Sketch restores the old direction about the current target / distance, then `zoom_out_to` the sketch's box. Auto-projection in Dimension / constraint tools goes through `gui/project.rs::auto_projects` (Alt = off, with every drawing snap in `sketch_pick`); a projection the tool cannot take is undone and the click dropped.
- **The value next to the cursor only takes a command's panel**: `cursor_value::panel_is_idle` stops `field_row` registering once Properties goes on to the selected item's own panel; a digit typed while picking a sketch plane would have edited the box.
- **Measure's snapped points are `SelItem::Point`** (middles and centres; `part::measure::snap_points`): they exist only while Measure is open (`measure_window` drops them), and a snap radius of 8 px keeps the edge itself easy to pick. A midpoint is off the screen middle of its edge in perspective.
- **A menu's OK and Cancel are keys** (`inject_keys`, pushed in `raw_input_hook`): every panel already answers Ctrl+Enter and Esc.
- **Parts of a design file open without triangles** (`Project::rebuild_unmeshed_parts` rebuilds only those a view cannot draw): `Face::mesh` is `None` and `holes()` empty on the others until the part is activated, so anything reading them from an assembly (`hole::cylinder_face`: "has no length") must build the part first (`smart_drop.rs::drop_prepare`, keeping `saved_sig` when it was saved). In a test a fresh part hides this: check with a saved file.
- **Library parts that take more than ~200 ms get a direct builder** (`vendor/.../axial.rs`, `part/axial.rs` `AxialOp`: `axial_stack_drilled`, `pipe_tee`, `pipe_bend`, `rolling`): 20 bolt holes cut from a revolved disc took 5 s, a tee's equal cylinders 25-39 s. Those fields are additive: an old build finds no runs and reports the feature. Two axial tips with knuckle arcs came out invalid at some sizes (a cap goes through the plain revolve); a shank exactly as wide as an eye only touches its sides and the Union fails after 15 s. Walls drawn for a `RevolutedCurve` surface must run counter-clockwise about its normal, and a generator along the axis makes the normal point inwards. Run the whole `component_samples`: failures hid at other sizes behind a filtered test.
- **A detail at the Full level** (`samples::Finish`) goes without a Boolean where it can: a square neck joined to a bolt took 16 s, one stepped body with a polygon run 66 ms; building the head alone first did not help (planar contact is slow too). A slot through a dome took 4-5 s, through a cone and a flat 0.4 s. Time every row: the cost grew with the length here, not the size.
- **Reading a part's faces in a tool**: a mesh's first normal and `Face::sense` of an exact face may be inside-out, and principal directions of a mesh's points lean towards where it has more of them (a slot's floor came out 3 mm too wide): `fit::slot_floor` takes the smallest rectangle, `fit::slot_in` decides a wall by geometry. A tool that takes only faces picks through `face_under_pub`: edges a few pixels apart win `geom_under` (rule 19).
- **A post tangent to a wall** touches it along a line: the kernel returns a body that fails `invalid_solid`, so `boss` checks the join and builds again with `TOUCHING` (1 µm wider: a 0.15 mm strip shared with the wall, no sliver).
- **Boss with ribs and a Fillet**: the kernel cannot carry a round through the corners where ribs meet the post and the body, so the post's
  foot is rounded before the ribs are joined; a rib crossing that torus takes the kernel ~6 s per boss (no faster way found yet). Grill: centre
  lines usually share the boundary's sketch and would cut its regions: read them through `grill::regions_of` (those curves as construction).
- **Assembly sketches live in the tools part** (spec 3.10 T0, `gui/asm_features.rs`): Start 2D Sketch in an assembly opens the
  Assembly Features tools part in place (`asm_open_tools`) and its plane pick; `AsmUi::sketch_return` + `asm_sketch_tick` (once a
  frame) return to the assembly when no sketch or plane pick is open any more. A new way to end a sketch needs nothing more.
  Assembly work features go the same way (`asm_work`: the part's Work command in the tools part); a component's face picked by
  it waits as `PlaneRef::Context("?k")` (`LineRef` / `PointRef` for an edge / vertex, revision 68) in `AsmUi::work_contexts` (`work_geom_now` for previews) until OK adds it. The tools
  occurrence is hidden, so it is no `tree::leaves` leaf: `context::copies` adds it by hand — a new walk over "every part with
  cross-part references" must too, or the assembly's sketches and work features stop following the components.
- **Work geometry is not saved** (`PartDocument::work` is `serde(skip)`): a part of a design file opened from disk had no UCS / work
  planes until it was regenerated, so every assembly joint on them was sick and a drag moved nothing — while the solve still said
  "converged". `Project::rebuild_unmeshed_parts` rebuilds parts with work features too (`lacks_work_geometry`). An assembly whose own
  relationships are empty is still solved when it has a flexible occurrence (`flexible::has_flexible`): the subassemblies bring theirs.
- **The assembly browser never walks the assembly per row** (rule 20): rows come from `assembly::browser::rows` (cached by
  `key`: a cheap hash of names, flags, relationships' components, patterns, frames), and a row folded shut outside the
  scrolled-to part, or a relationship row there, only allocates its height (`asm_browser::offscreen`). A new per-row
  value goes into `OccRow` (and its input into `key`), never a lookup inside the row closure: `pattern_of`, `uses` and
  `tree::nested` per row were O(N²) on 625 components.
- **Edit in place levels**: `InPlace::outer` is the chain of subassemblies edited in place above the edited one,
  `InPlace::crumbs` their occurrence names (taken at entry). Return goes one level (`return_to_assembly`), Return to
  Top repeats it (`return_to_top`) so each level's Return work runs; the Return panel is added to every ribbon tab
  (`ribbon::panels`) and the browser bar is `in_place_bar`. A new way to start Edit in place must fill `crumbs`.
- **Projecting many points goes through `camera.screen(rect)`** (`ScreenMap::project`): `OrbitCamera::project` builds the
  view-projection matrix per call, and the sheet metal preview's triangles took 23–38 ms a frame that way (Flange with
  Height To, owner 2026-11-23). The preview is an `Arc` and its projected mesh is kept while camera and preview stay
  (`SheetUi::drawn`). An option that adds a selector makes it active (`sheet_metal::newly_shown`); a selection menu entry for
  sheet edges is `SelKind::SheetEdge` / `SheetCorner` (`sm_sheet_edge_of`, `sm_start_with_edges`).
- **Properties label column**: `panels::plabel` draws a drag handle on its right border; the width lives in
  egui temp data (`label_width`) and `UiSettings::props_label_width`. New property grids use
  `min_col_width(label_width(ctx))` and `plabel`. A label longer than the column wraps (`label_fitting`), and its cell
  is allocated at the wrapped height (`label_cell_height`): a Grid centres an 18 px cell in its row, so a taller label ran
  over the rows around it.

- **A floating window over the view is not the view for Select Other** (`gui::window_under_pointer`): the strip (an
  `Order::Foreground` area) is the topmost layer at the cursor, so `layer_id_at` alone kept it open over Application
  Options; any visible `Order::Middle` area under the pointer closes it and stops it opening (parts, Constrain, 3D sketch).
- **Command palettes and the mini-toolbar** (spec 0.21 P10 / V7): `gui/palette.rs` draws a command's selection helpers as
  a column docked beside its panel (drag the grip into the view, double-click to dock; Fillet's select modes),
  `gui/mini_bar.rs` OK / Next / Cancel of the open command beside its last click in the view — its buttons are the
  panel's keys (`inject_keys`), so a new panel needs nothing for it; Application Options › Display › Mini-toolbar.
- **A moving view picks nothing** (`gui/mod.rs::view_moving`, Inventor's behaviour): during a navigation drag, a View Cube
  drag / turn and 0.2 s after a wheel step the viewport's `pointer` is `None` for every hover and pick (the wheel's zoom and
  the cube keep `nav_pointer`). A new navigation gesture sets `nav_dragging`; a new hover reads `pointer`, never
  `response.hover_pos()`. The assembly's hover overlay is kept per key (8) and packs only the parts it lights
  (`add_occurrence_mesh(.., lit_only)`): a frame member's hover packed the whole frame (210 ms) on every change.
- **`egui::Context` is not re-entrant**: asking it anything (`cumulative_frame_nr`) inside `ctx.data_mut(|d| ..)` deadlocks, and a
  debug build panics after 10 s ("Failed to acquire RwLock read"). Read first, then lock.
- **Display meshes are cached** (`material::cached_mesh`, thread-local, by `body_signature` + solid): a scene rebuild runs on every hover
  and selection change; tessellating each occurrence each time cost 70 ms on 24 parts. `body_signature` therefore hashes every vertex.
  Take the signature once per scene (`cached_mesh(part, &key, id)`): per solid it was quadratic on an imported board of 612 bodies.
- **Frames of a large part** (an imported board of 612 bodies: 18-85 s a frame, rule 20): project many points through
  `OrbitCamera::screen(rect)` (`ScreenMap`: the matrix once; `project` builds it per point); find edges near the cursor with
  `EdgeSet::near_ray` (bounding spheres) and points by their distance from the ray before projecting; rays go through
  `PickCache`'s boxes of 64 triangles; a hover or selection change sets `overlay_dirty` (`build_overlay`, its own GPU buffers),
  never `scene_dirty`; the part's own scene is kept by `material::add_part_meshes` (signature + looks); `is_dirty` serializes the
  project only after `History::generation` changed (else every 30 s). A slow frame logs its spans (`gui/frame_trace.rs`,
  `CADCRAFT3D_SLOW_FRAME_MS`) and what asked for the frame (`repaint:`): add a span before guessing. In an assembly each
  occurrence's packed meshes are kept by what they show (`occurrence_scene_key`: the part's signature, place, tints) and
  an opaque occurrence's prehighlight is the overlay (`asm_hover_overlay`: that occurrence packed again, lifted along its
  normals, `SceneGeometry::lifted`) — the board as an assembly took 3.6 s a hover, now 40 ms. Nothing per browser row may
  serialize a feature (`feature_uses_context` did: an Import holds the whole STEP text, 18 ms a frame).
- **A motion link holds its driven relationship only for the solve that moves it** (`motion_link::follow` puts each lock back
  afterwards; a moved relationship that is not locked is compared by its measured value): left locked, a belt's driven pulley had
  DOF 0 and no drag could turn it (owner, 2026-12-11). `elements::turn_and_follow` is that drag GUI-free; each drive's test turns its
  driver through it and checks every member's turn (`turned_about`). Belt / gear Edit: `belt_drive::old_drive` / `replace`.
- **Mate of axes** (`relation::is_axis_mate`): `solve::gather` gives the pair as frames, its value is the turn, held only when `locked`;
  a value of Mate / Flush of planes keeps meaning an offset. `solve::turn_wrong_sides` turns a component half round where normals stand
  the wrong way: the residual `na + nb` has no slope there, so Mate ↔ Flush did nothing until 2026-11-01.
- **Touching profiles make one solid** (`sketch::merge_regions`, used by Extrude and Revolve with Output Solid): a plate
  with holes + the discs filling them were separate tools with inner walls (and a Join on them took 84 s). Regions sharing
  an edge become one; a surface keeps a wall per loop. A merged group's piece keeps the first profile's prefix.
- **Key combinations**: `gui/inventor_keys.rs::DEFAULT_KEYS` runs them through `user_key_shortcuts` (after the user's own
  keys); a `.key(..)` in `commands.rs` only *shows* a key — without a table row or a hard-coded branch it does nothing
  (Home, F5, PageUp, Shift+F3 did nothing until 2026-11-01). Plain punctuation is left to Dynamic Input while a sketch tool
  draws. Customize's Import from Inventor reads the user's own customization file (values `hex:06,00,00,00,<flags>,00,<vk>`).

## Status and next steps

See `docs/ROADMAP.md`. Done: kernel base, sketch solver, viewport, file format v1,
Inventor-like UI shell, **sketch on face/origin plane** (placement, coordinate system,
auto-projection, associativity, Redefine, Undo/Redo), **sketch tools** (all Inventor
line/circle/arc/rectangle/slot/polygon/CV-spline variants, constraint tools,
General Dimension with placement rules, driven dimensions, construction format),
**editing** (constraint glyph select/delete/edit, DOF glyphs, per-curve fully-constrained
colour, entity drag, Relax mode, context menus) and **Modify** (Trim/Extend/Split/Offset/
Move/Copy/Rotate/Mirror/Scale/Stretch), Fillet/Chamfer, sketch patterns, midpoint snap,
⊥/∥ inference, point-on-spline, **profiles/regions** (shaded in the sketch), **Extrude**
(all options, editable, named faces), **parameters** (expressions, Parameters table,
tolerances, live dimension preview, in-place edit), **Revolve** and **Booleans stage 1**
(Join/Cut/Intersect/New Solid, Surface output), **exact kernel stage A** (SolidCraft/truck
via `kernel::exact`, see `docs/SOLIDCRAFT.md`), **materials and appearances** + Physical Properties. Next: stages B–F of `docs/SOLIDCRAFT.md`
(priorities in its §6: recipe runner through `PartDocument`, Shell/Draft and Mirror/Pattern (done, waiting for a visual check),
(Join/Cut/Intersect/New Solid, Surface output), **Hole / Thread** (standards CSV, notes,
modeled threads; format revision 6), **exact kernel stage A** (SolidCraft/truck
via `kernel::exact`, see `docs/SOLIDCRAFT.md`). Next: stages B–F of `docs/SOLIDCRAFT.md`
(priorities in its §6: recipe runner through `PartDocument`, Shell/Draft, Mirror/Pattern,
Hole, Sweep/Loft, STEP, commands → control channel → MCP), Properties restyle.
