# Performance

Every new feature gets a case in `tests/perf.rs` with a **budget** (median of several
runs, test profile: our crate at opt-level 1, dependencies at 3). A case over budget is
not "fixed" by raising the number: look for a faster solution (first how other systems do
it, see `CLAUDE.md`). The idea of a performance log comes from SolidCraft (`docs/perf.md`).

Target times for interactive work:

| What | Target |
|---|---|
| idle frame (hover, highlighting) | < 33 ms |
| command preview | < 300 ms (computed on a background thread; above that the UI shows "Computing the preview...") |
| OK / regeneration of a typical part | < 1 s |

## Budgets (`tests/perf.rs`)

| Case | Budget | Measured (2026-10-14) |
|---|---|---|
| regeneration of the test part (box, 8 fillets, chamfer along the chain) | 400 ms | 135 ms |
| hollow box (box, sketch on a face, Cut) | 50 ms | 3.5 ms |
| fillet r2 of the 20 edges below the pocket edge | 600 ms | 187 ms |
| chamfer 2 of the same edges (wedges) | 1200 ms | 371 ms |
| Face Draft 3° of the sides and the vertical fillets of a box (`add_draft`) | 200 ms | 55 ms (2026-10-19) |
| Thicken 3 mm of the rounded box's top face, Join (`add_body_op`) | 400 ms | 207 ms (2026-10-27, machine 49 % busy) |
| Copy Object of every face of the rounded box into one solid (`add_body_op`) | 800 ms | 299 ms (2026-10-29, machine 54 % busy) |
| Copy Object of every face of the rounded box into surfaces (contiguous sets, `add_body_op`) | 800 ms | 559 ms (2026-10-29, machine 32 % busy; one copy's shared edges give the sets) |
| Loft between edges: the owner's two trimmed surfaces bridged (`add_loft`, earlier steps cached) | 500 ms | 308 ms (2026-10-29, machine 24 % busy) |
| Loft between two whole surfaces, Output Solid (4 bridges + sewing, `add_loft`) | 5000 ms | 3352 ms (2026-10-29, machine 67 % busy, others 55 %) |
| Delete Face with Heal of the 36 hole walls of a plate (`add_body_op`, the step alone) | 300 ms | 39 ms (2026-10-27; 9 s before `faces_named_many` made the mesh once for all references) |
| Project Cut Edges of a plate with 36 holes (outline + 36 circles) | 60 ms | 1.2 ms (2026-10-27; 7 s through the kernel's split and `to_brep` before the section came from the face triangles + exact surfaces) |
| 3D sketch Project to Surface onto a revolved spline wall (a circle and a line, carried onto the exact surface and refined to 1e-5 × size) | 600 ms | 288 ms (2026-12-04; the 3 wall faces meet at the spline's knots: one face per Newton search from the same point, `FaceSurfaces` keeps where that point lay) |
| Project Geometry of a face with 36 holes (every loop, linked) | 60 ms | 6.5 ms (2026-10-27) |
| Frames: a SHS 40×40×3 member on each of the 12 edges of a box skeleton (12 member parts) + a solve | 400 ms | 217 ms (2026-10-29, machine 96 % busy, others 84 %); 98 ms (machine 44 % busy) |
| Library flange DN 600 and tee NPS 24 built directly (`library_flange_and_tee_build_directly`, through the Boolean 5 s and 39 s) | 150 ms | 65-86 ms, 40 ms |
| Library T-slot profiles, every size (`library_t_slot_profiles_build_within_budget`; Bosch Rexroth 90x180 the largest, 336 sides) | 200 ms | 90x180 181 ms, 80x120L 151 ms, 80x80L 109 ms, one cell 48-53 ms (2026-11-11, machine ~40 % busy with other builds; alone in a probe 143, 115, 84, 33-36 ms); before: 1.0 s and 0.5 s (eight cavities a cell), 456 ms and 222 ms with the new outline while SMLib checked the straight sweep (two thirds of the time) |
| Library fasteners built directly: smallest and largest of each family, every level (`library_fasteners_build_directly`) | 50 ms | worst 33.7 ms, DIN 1587 M16; ISO 4017 M8 x 30 4.2 ms, chamfered 7.0 ms (2026-11-02, machine 1 % busy); before: 234 ms and 1465 ms (97 % the Boolean) |
| A chamfer wider than the rounds of a box's top (a ring cut, `blend_routes_with_times`, 100 x 60 box) | 400 ms | 89 ms (2026-11-03, machine 4-13 % busy, edges found without meshing the faces: `vendor/README.md`); before: 111 ms with the search grids kept, 311 ms before them, 1006 ms before the curves written from their surfaces |
| The same on the 40 x 30 box with 8 rounds, the rounds rebuilt too (`tests/perf.rs`) | 300 ms | 205 ms (2026-11-02, machine 9 % busy) |
| A Cut by a turned tool at a plate's corner; a hexagon joined to a turned shank (`blend_routes_with_times`) | no budget | 134 ms, 50 ms (2026-11-02); before: 582 ms, 100 ms (each no-hint search evaluated a 101 x 101 grid) |
| Frames: Miter of the 4 SHS 40×40×3 members of a rectangle (8 end cuts, parts rebuilt in parallel) | 300 ms | 60 ms (2026-10-31: each mitred member one `BodyOp::Prism`, ~15 ms alone); before: | 1215 ms (2026-10-29, 7.8 cores busy, 9.4 s CPU; each Trim Solid of the rounded tube is ~0.4 s in the kernel — a direct exact prism between two planes is the faster way) |
| Frames: a box frame from the solid (12 edges, Inside, 16 Corner Joints at the corners of three) | 400 ms | 138 ms (2026-10-31); 170 ms (2026-10-30, machine 78 % busy); 7.7 s while every square cut was a Trim Solid (now the extrusion's ends) |
| Frames: Notch of the 4 SHS 40×40×3 uprights of a box frame by its top members (4 extruded cuts, in parallel) | 3000 ms | 1207 ms (2026-10-30, machine 50 % busy); 20.2 s before the outline was widened 0.1 mm across the notched member (equal tubes: walls in one plane, corner rounds on crossing axes) |
| Offset of the same face into a surface (`add_body_op`) | 400 ms | 133 ms (2026-10-27) |
| Face Draft 3° Symmetric about z = 10 (split, draft of both halves, merge) | 700 ms | 350 ms (2026-10-19, under load) |
| Shell 2 Outside with Rounded Corners on a box without its top face | 400 ms | 190 ms (2026-10-19, under load) |
| Combine: Cut of a cylindrical body from a box (`add_combine`, the whole regeneration) | 300 ms | 28 ms (2026-10-20) |
| Split Solid of a box with 4 vertical fillets by an inclined plane (`add_split`) | 1500 ms | 0.87 s (2026-10-20; `split_body` itself is ~0.8 s; classifying the pieces by volume added 1.4 s — replaced with a point from an edge) |
| Split Face, All Faces of the same box with the plane z = 10 | 500 ms | 110–130 ms (2026-10-20) |
| Split Solid of a 60×40×20 box with a surface from an extruded arc | 500 ms | 18.5 ms (2026-10-20; a cylinder through the kernel's fast tool — `SplitTool::Face` of a rotated cylinder was 10 s) |
| Split Solid of the same box with an open spline (a prism on the front side) | 500 ms | 284 ms (2026-10-20) |
| Shell 1.5 of the test part, top face removed (`add_shell`, the whole regeneration) | 600 ms | 370 ms (2026-10-19) |
| Rectangular Pattern 6×6 of a hole in a plate (`add_pattern`, the whole regeneration) | 2500 ms | 77–81 ms (2026-10-20; before 373 ms) |
| Rectangular Pattern 10×10 of a boss (Join, SolidCraft #2076) | 3000 ms | 1.3–1.4 s (2026-10-20; before 2.2 s) |
| Rectangular Pattern 32×32 = 1024 holes + the preview edges | 3000 ms | 1.46–1.49 s (2026-10-20) |
| Rectangular Pattern 71×71 = 5041 holes + the preview edges | 15000 ms | 7.7–7.9 s (2026-10-20; before 24 min and an error) |
| Rim teeth: 24 as deep as a revolved rim's chamfer, one on the revolve's seam (Cut + Circular Pattern), regenerate | 1500 ms | 974 ms (2026-11-12, busy machine) |
| Mirror of the body with the 36 holes, Join through the right face (the mirror only) | 1500 ms | 260 ms (2026-10-19) |
| Physical Properties of the filleted hollow box (Low) | 100 ms | 0.5 ms (2026-10-19) |
| the appearance of all faces of the same box (`Resolver::face_looks`) | 20 ms | < 0.1 ms (2026-10-19) |
| STEP export with colours: `exact::face_point` only for split names (otherwise 2.5 s) | 200 ms | within budget (2026-10-19) |
| Presets: 100 frames of the Preset row (list with the built-in ones + asterisk check, 20 presets) | 30 ms | 2.5 ms (2026-10-19) |
| Hole: 36 holes Ø5.5 with a counterbore in one feature (`add_hole`) | 2500 ms | 1620 ms (2026-10-19) |
| Hole: M8 with a modeled thread 10 mm (`add_hole`, the whole regeneration) | 12000 ms | 5100 ms (2026-10-19); 4.7 s in slabs on a loaded machine (2026-10-20) |
| Hole: M8 10 deep through a 283 × 136 × 10 plate, 118° point (the owner's session, regeneration) | 500 ms | 6–9 ms (2026-10-20; before 6.1 s in release) |
| Hole: the same M8 made modeled (`replace_feature`, the zone in slabs) | 8000 ms | 2.0 s alone, 4.6 s on a loaded machine; release 1.6 s (2026-10-20; before a refusal after 150 s in release) |
| Journal: 1000 actions (checkpoint line + part delta + volume) on the filleted box | 1000 ms | 425 ms (2026-10-19) |
| Reorder: feature 30 of 30 to the top + regeneration (15 blocks, 14 holes; 28 steps are rebuilt) | 4000 ms | 2.0 s on a loaded machine (2026-10-19) |
| End of Part: to 15 of 30 and back to the end (warm cache) | 300 ms | 1–3 ms (2026-10-19) |
| Regeneration of a box with 30 work features (10 planes, 10 axes, 10 points, a chain) | 20 ms | 2.7 ms (2026-10-19) |
| Sweep: circle along a quarter arc (exact sweep) | 150 ms | 46 ms (2026-10-19) |
| Sweep: square 40 with a 90° twist (3 loft pieces + Join) | 400 ms | 113 ms (2026-10-19) |
| Sweep: circle R17.7 along an interpolation spline (the owner's session; by points, smooth B-spline faces) | 300 ms | 104 ms release, 114 ms test profile (2026-10-20) |
| Loft square → circle (2 sections) | 60 ms | 10 ms (2026-10-19) |
| Loft through 4 sections (smooth) | 100 ms | 20 ms (2026-10-19) |
| Loft with 2 arc rails (bottle Ø20, 21 stations) | 120 ms | 26 ms (2026-10-20) |
| Loft along a quarter-arc centerline (Ø10) | 120 ms | 23 ms (2026-10-20) |
| Area Loft, squares 20 → 40 over 100 mm | 60 ms | 9 ms (2026-10-20) |
| Loft with a Direction 60° condition | 120 ms | 27 ms (2026-10-20) |
| Closed Loop of 6 circles (ring) | 250 ms | 62 ms (2026-10-20) |
| Coil: spring Ø2, 5 turns (exact `sweep_helix`) | 1000 ms | 630 ms on a loaded machine (2026-10-20) |
| Coil: spring Ø2, 5 turns, closed ends (smooth loft through 49 stations) | 1000 ms | 790 ms on a loaded machine (2026-10-20, `sweep_path` on truck); 92 s on solidcore, 0.17 s with the loft alone (2026-12-12) |
| Coil: Cut thread, 6 turns in Ø20 (faceted zone in slabs, one thread per slab; it was 12 s in one zone; the budget is the same as for the M8 modeled thread) | 12000 ms | ~5 s alone, 6.5–12 s on a loaded machine (2026-10-20) |
| Rib: a network of 3 ribs in an open box | 1500 ms | 340 ms (2026-10-20) |
| Rib: a rib with 2 bosses in an open box | 1500 ms | 850 ms (2026-10-20) |
| Project Geometry: regeneration of 200 circles projected from another sketch | 10 ms | 0.1 ms (2026-10-20) |
| Sweep of a circle along a spline between projected centres (the owner's scenario) | 400 ms | 67 ms (2026-10-20) |
| Selection: filter + priority + order of 10 000 candidates under the cursor, ×10 (`command::selection::filter_candidates`) | 20 ms | 3.8 ms (2026-10-20, under load) |
| Command search: one keystroke over 300 commands (`command_search_per_keystroke`, a separate test) | 1 ms | 0.23 ms (2026-10-20) |
| Assembly Update of cross-part references: 20 parts, each a cylinder sketched on a moved base (`assembly::context::update`, spec 3.10 T3) | 300 ms | 92 ms (2026-10-29, under load) |
| Assembly Update of cross-part edges: a gasket projecting a 200 mm flange's outline and 16 hole rims, the flange moved (`assembly::context::update`, revision 47) | 300 ms | 107 ms release (2026-10-29, under load) |
| Derive Part: a 100 mm plate with 36 holes derived into a new part (exact bodies → STEP text → read back, `PartDocument::add_derive`) | 300 ms | 48.7 ms release (2026-10-31, under load) |
| Derive Update: the derived 36-hole plate after its source grew 100 → 120 (text again, faces matched by geometry, `update_derive`) | 400 ms | 59.4 ms release (2026-10-31, under load) |
| Make Components: a 36-hole plate master made a placed component (`assembly::make::make_components`) | 300 ms | 69.8 ms release (2026-10-31, under load) |
| Make Components update: the component follows the master that grew (`assembly::make::update_derived`) | 400 ms | 60.8 ms release (2026-10-31, under load) |
| Representations: the per-frame sync with 2000 occurrences (`assembly::reps::Representations::sync`) | 4 ms | 2.04 ms test profile (2026-11-03, quiet) |
| A solve with the free motions of 200 components (`assembly::solve`) | 200 ms | 1.35 ms |
| Assembly features: a cabinet side cut by 32 shelf-pin tools, one occurrence's shown body (`assembly::features::cut`; tools apart joined by `join_apart` — 32 Booleans took 531 ms) | 300 ms | 226.6 ms release (2026-10-31, under load); 96 ms in the test profile on the kernel at d4eeedb (2026-11-03, the tools' boxes on every core; 335 ms before) |
| Variants of a part: the sync with 200 parameters, four times a second (`PartDocument::variants_sync`) | 20 ms | 0.22 ms test profile (2026-11-03, quiet) |
| Assembly features: a cabinet side cut by 32 shelf-pin tools, one occurrence's shown body (`assembly::features::cut`; tools apart joined by `join_apart` — 32 Booleans took 531 ms) | 300 ms | 226.6 ms release (2026-10-31, under load) |
| Adaptive part during a drag: one drag step of a wall pulling a 100 mm plate 20 mm longer (`assembly::adapt::adapt_dragged`) | 30 ms | 2.6 ms release (2026-10-30) |
| Project Geometry of another component's whole face: a 200 mm flange's top with 16 holes, every edge of its 17 loops (`assembly::context::face_outline` + `project_context_edges`) | 100 ms | 3.3 ms release (2026-10-30, under load) |
| Adaptivity: a plate free in length mated to two walls 100 mm apart, size and place solved together (`assembly::adapt`, spec 3.10 T4) | 50 ms | 1.8 ms release (2026-10-29, under load) |

## Resource log

Every budget case also records what its median run used and what the machine had (owner's request,
2026-10-26): `cpu` (CPU time of the test process, all threads), `cores` (cpu / wall: how many cores it kept
busy), `peak MB` (highest resident memory during the run, sampled every 5 ms), `machine` (the whole machine's CPU
load over the run) and `others` (the part other programs caused). The table prints them; every run also writes
`target/perf-log/perf-<unix time>.jsonl` — its first line is the machine (CPU model, logical / physical cores,
RAM total / free, OS), then one line per case. A missed budget while other programs used more than 25 % of the
machine says so in the failure message: rerun on a quiet machine before looking for a slowdown.

The process's CPU time includes every test of the `perf` binary running at the same time; for exact per-case
numbers run `cargo test --no-default-features --test perf -- --test-threads=1 --nocapture`.

## Log

- 2026-12-12 — **Overruns of the 2026-12-11 perf run, bisected** (release without LTO, `tests/` probes of each case at
  main commits with different solidcore pins; another session compiling, so ±15 %).
  - *Coil, closed ends*: 92 s, of which `sk::sweep_path` along the centre's 361 points 92 s, then refused: on
    solidcore a path of points is a mitred polyline (722 faces), never the smooth wall `smooth_only` wants, so the
    smooth loft through 49 stations (87 ms) built the coil every time. 36–45 s at pins `5cc433f` / `8d3797f`, 167 s at
    `77e44ca`. The sweep is gone (`kernel::exact::coil`): **0.17 s**, same body and names.
  - *Shaft: 12 sections*: one full-turn revolve of an 85-segment meridian. 230–270 ms at pins `5cc433f` / `8d3797f`
    (already over its 100 ms), 1.5 s from kernel update 4 (`77e44ca`), 1.2 s at `0825da8`. Of the 1.13 s in
    `smlib_sweeps::revolve`, 1.08 s is solidcore's `Stitch::finish_joins` inside `stitch_and_orient` of the full-turn
    rotational sweep: `edgeuse::p3::cover_joined_faces` (#18166, new in update 4) proves each joined profile circle's
    distance to its other face, 48 of the 83 circles at ~22 ms each. A fix belongs in solidcore (the faces of a
    revolution share their profile curves exactly), not in our code.
  - *Face Draft 3° of a box's sides and vertical rounds*: 142 / 318 ms (symmetric) at pin `5cc433f`, 1.47 / 3.27 s
    at `8d3797f` and later (1.42 / 2.85 s at `0825da8`): the offset's `keeps_old_edge` / certified reach of the drafted
    cylinders (solidcore #3005, #16443; `vendor/README.md`, the 2026-11-23 note). The matrix's *fillet r5 then draft 5°*
    is the same operation.
  - *Library ISO 4017 M3 x 6 Full* (56–61 ms) and *EN 1092-1 DN600* (240–260 ms before update 4, 165–175 ms now) are
    not regressions: both were over their budgets at every pin measured.
- 2026-11-19 — **Holes through a Box took the general Boolean** (ROADMAP K13). The fast path for Cuts straight through
  a prism (spec 0.19 §3.2) needs the target's section, and a Box feature (`exact::box_named`) had none: every pattern
  of holes through a Box went through SMLib's general Boolean (*1024 holes* 9.6–10.3 s, the 2 500-hole plate of
  `perf_drawing` never finished, so its run died). A Box now carries its `through_cut::Prism` (the bottom rectangle,
  walls Front / Right / Back / Left), and the through-cut extrusion runs under `Validation::Off` like `prism_between`
  (its loops are checked apart and inside the outline first). `examples/pattern_probe hole` (debug, other agents
  building): 100 holes 0.62 → 0.20 s, 1024 holes 9.6 → 1.91 s (budget 3 s), 2 500 holes 6.2 s, 5 041 holes 17.5 s
  (budget 15 s: still over on that busy machine, to measure on the evening run). Same volume, faces and names as the
  general path (`tests/through_cut.rs`).
- 2026-11-20 — **Hover while the view moves** (owner: orbiting with the cursor over a profile of his frame stutters;
  spec 0.20 §3.6). Measured in the app (debug build, busy machine, `CADCRAFT3D_SLOW_FRAME_MS=0`, a scripted drag of
  40 steps; CPU work of a frame). *The owner's frame* (TerasaIvan, 6 members + skeleton), orbit with the cursor over a
  member: 5 frames of 210-220 ms each (the hover overlay packed all 11 parts of the frame on every change between
  member and skeleton) → max 28 ms, median 2 ms; a hover sweep across the members: 5 frames ≥ 50 ms (223 ms) → none
  (max 34 ms). *Plate with 1024 holes*: orbit over the plate median 9 / p90 23 ms → 2 / 5 ms (over empty space 2 ms
  before and after), a wheel zoom over it 22 ms every frame → median 2 ms. Changes: nothing is picked or
  prehighlighted while a navigation drag, a View Cube drag / turn or a wheel step (0.2 s) moves the view
  (`gui/mod.rs::view_moving`, as Inventor); the last 8 assembly hover overlays are kept and an overlay packs only the
  parts it lights; `PickMesh::hit` tests the ray against the part's box first (`assembly::ray_meets_box`; new case
  `tests/perf.rs::assembly_hover_on_625_parts_within_budget`, budget 1 ms a pick); a lit / selected model polyline
  keeps which of its runs are hidden while the camera and the body stay (`draw_visible_polyline`: 17-25 ms a frame on
  the plate). Models: `examples/frame_grid.rs`, `examples/pattern_probe.rs` with `CADCRAFT3D_PROBE_SAVE`.
- 2026-11-19 — **Hover on a board of 625 parts** (`gui::pick_tests::hover_on_a_board_of_625_parts_within_budget`, run
  alone in `xtask heavy` through `TIMED_GUI_UNIT`; spec 0.20 §6.1): 250 000 triangles, 5 000 edges; the pick data
  built from them under 300 ms, one hover (face ray, edges near the ray, their segments on screen) under 3 ms. With a
  still pointer, camera and body, `edge_under` now returns its last answer (`HoverKey`), and Select Other no longer
  asks for a repaint every frame.
- 2026-11-12 — **Rim teeth through a chamfer** (owner: OK froze the app). A revolved disc R30 × 10, Chamfer 2 on the
  top rim, one tooth 4 mm wide and exactly 2 mm deep on the revolve's seam: the kernel's Cut came out invalid, so the
  part was rebuilt faceted at every regeneration — debug 3.3 s for the tooth (chamfer) / 10 s (fillet), and its
  Circular Pattern of 24 was then refused after 13.2 s / 40.8 s. Now the Cut is retried with the profile 1 µm smaller
  (`exact::nudged_cut`) and stays exact: one tooth + pattern of 6 in 0.4–2.0 s for every one of the 96 variants of
  `tests/rim_teeth.rs` (debug, busy machine). New budget *Rim teeth: 24 as deep as the chamfer, one on the seam,
  regenerate* 1500 ms (`RIM_TEETH_BUDGET`; 974 ms on the busy machine, the 40-tooth gear beside it 1018 / 1500). A part with blends, holes, patterns… is no longer rebuilt faceted when the kernel
  fails (the feature is sick instead).
- 2026-11-12 — **Matrix: variable radius 2..5 on a box edge** (budget 300 ms) measured 160 s and 615 s in debug: the
  kernel's `fillet_variable_points` alone takes 160 s (debug, deps at opt-level 3) and 661 s (release, busy machine),
  `to_brep` 3–6 ms. Inside it, SMLib's operation 160 s and its check of the result 7 s; our resolve / chain / decode
  under 1 ms; a cubic radius law in place of the linear one: the same 160 s. The case is in the matrix's `KNOWN_SLOW`
  (built once, reported) until solidcore is faster (ROADMAP K12). The matrix's *36 holes chamfered / rounded* and the
  grilles were within budget run alone (3.1 / 3.6 s of 5 s; 0.95 s of 1.5 s): their overruns were the machine's load.
- 2026-11-12 — **Library members** (debug, busy machine; part / regenerate / of which the display B-rep): Compression
  Spring De 9 d 1 679 / 677 / 251 ms (one `Coil1`), EN 1092-1 Type 11 DN600 254 / 256 / 31 ms (one `Axial1`), Series
  222 22208 Full 527 / 509 / 324 ms (three `Axial`), ISO 4017 M3 x 6 Standard 47 / 46 / 4 ms. Over their budgets still;
  the B-rep's share (the kernel's display mesh and our orientation checks) is the place to look next for the bearing.
- 2026-11-12 — **Patterns of many holes regressed** (ROADMAP K13): *rectangular pattern 32×32 = 1024 holes + preview
  edges* 9.6 s in release (budget 3 s in the test profile); the 2 500-hole plate of `perf_drawing` did not finish in
  40 min (debug).

- 2026-10-28 — **Flange › Further Bends.** *Flange with 3 further bends on 4 edges (16 bends) + flat pattern*:
  each bend level built and its solid made took 1.2–4.2 s (four `named_solid` calls); the levels now only change
  the sheet model (`ksm::flanges_model`) and the solid is made once (`ksm::sheet_solid`): 0.57–0.65 s (budget
  1000 ms; the solid ~0.19 s, the flat pattern ~0.3 s). Both grow faster than the face count (4 flanges: 61 ms
  in all) — see Open.
- 2026-10-26 — **Laser-ready sheet metal corners.** Round / Square reliefs are now flat cut-outs checked by a flat
  trial (`reliefs_fit`): *Flange on 4 edges of a 200 x 120 Face + flat pattern* 120 ms (budget 200); the other
  sheet cases unchanged. In the same run (another session compiling) *shell 1.5*, *split by an open spline*
  (the open two-mode item below), *36 countersunk holes* and *primitives* were over budget; none of them touches
  sheet metal code.

- 2026-10-29: **Break Out** (`tests/perf_drawing.rs`): the 2 500-hole plate from the top with a round 48-sided profile
  1.1 s (budget 3 s; 6.4 s before boxes skipped what lies away from the profile).
- 2026-10-29: **Break views** (`tests/perf_drawing.rs`): three breaks over a view of 2 000 polylines (100 000 points)
  and 500 cut-face loops clip in 4.4 ms (release, budget 50 ms); the GUI caches the result per view.
- 2026-10-27: **Chamfer notes** (`tests/perf_drawing.rs`): 1 000 notes on a view of 4 000 straight edges resolve in
  14.7 ms (budget 50 ms; each note finds its two edges by name). In the same run the *assembly view 20 000* cases
  were over budget (21.4 / 18.3 s) while other sessions compiled — the known noisy case, untouched by this change.

- 2026-10-27: **Hole tables and Arrange** (`tests/perf_drawing.rs`): a table of 2 500 holes with its tags takes 4.3 ms
  (budget 50 ms; 22 ms before the holes were indexed by key instead of searched), Arrange of 1 000 dimensions 0.4 ms.

- 2026-10-27: **Dimension labels** (`tests/perf_drawing.rs`): 2 000 dimensions with H7 fits shown as deviations
  in brackets, laid out and placed, take 2.7 ms (budget 50 ms, debug profile).

- 2026-10-26: **Drawing views of large assemblies** (`tests/perf_drawing.rs`, `examples/big_assembly.rs`). 5 000
  components went from 15.7 s to 3.9 s, 20 000 from 114 s to 14.2 s, and the 2 500-hole plate from 3.1 s to 0.84 s
  (front + iso, debug profile). The causes and fixes:
  - The occlusion grid's cells came from the long side only. An assembly seen from the front had about 256 thin
    cells of thousands of triangles each. Cells are now square at about two triangles each, sorted nearest first,
    and a lookup stops at the first triangle behind the point.
  - Silhouette candidates (smooth mesh edges) were welded for every view and every occurrence. They are now
    computed once per component (`ViewModel::smooth`) and only transformed.
  - Duplicate-line cells were 4 × the piece step. They are now about the 0.025 mm tolerance, and an isometric
    crowd went from 8 s to 1 s.
  - Pieces are classified on every core.

  With *Hide small parts* below 30 mm (`Simplify::min_part`), 100 000 components take 2.6 s. Phase times are
  printed with `CADCRAFT3D_HLR_TIMES=1`.

- 2026-10-26 — **Open: two-mode timings.** *shell 1.5 of the rounded box* and *split solid by an open spline* run
  ~400 / ~300 ms in some `perf` runs and ~720 / ~620 ms in others (budgets 600 / 500), with the same code and a
  quiet machine (others < 5 % in the resource log: perf-1793010700 vs perf-1793019755). Alone in a scratch test
  they take 359 / 273 ms. Not yet explained (CPU power state? allocator state after earlier cases?) — to
  investigate before raising anything. New case: *flat extents + bend lines of the tray* 0.5 ms (budget 2).


- 2026-10-26 — **Assembly update, 1000 stacked cubes: 190 → 41 ms** (perf table 91 ms with the sampler). Symmetry
  (`f9fdede`) made `Con::ends()` return a `Vec`, and `passes` scanned every constraint for every component: 1000 ×
  3000 allocations per pass. `ends()` is a fixed array again and the passes look constraints up by component.

- **2026-10-23** — Measure (0.10): the closest pair of the 36-hole plate body against its top face
  took 1027 ms brute force (every sampled point × every triangle), 3.1 ms with box pruning (a
  triangle whose box is farther than the best pair is skipped; touching ends the search). Budget
  300 ms (`tests/perf.rs`).
- **2026-10-20** — the owner's session (`tests/data/m8_modeled_blind_journal.jsonl`): M8, 10
  deep = the thickness of a 283 × 136 × 10 plate, 118° point. (1) The hole itself: 6.1 s in the
  kernel's Cut (a cap exactly on the bottom face, the cone in the air; in a 150 mm plate an
  invalid result). The tool now passes through the body as with Through All: 6–9 ms. (2) The
  modeled thread: a refusal after 150 s (release) — the groove stopped with its corners exactly
  on the bottom face; now it runs out. The zone in one piece is cut in 13.6 s (release), in
  slabs of 2 turns in parallel (`kernel::exact::slab_threads`) — 1.6 s. Slabs cut from a very
  large body (M3 in a 300 mm plate) come out inaccurate and are cut again from the body in a
  box around the zone (`near_zone`, otherwise a refusal after 80–370 s). Tests:
  `tests/hole_threads.rs`.

- **2026-10-20** — patterns with thousands of copies (Rectangular/Circular Pattern of a hole,
  Join of bosses). Probe: `cargo run --release --no-default-features --example pattern_probe -- hole 10 20 32 50 71 100`
  (also `boss`, `circ`); tests `tests/pattern_scale.rs` (the larger ones with `--ignored`).
  Release, plate 5n×5n×3 with a hole r1, n×n at 5 mm (`add_pattern` + the view edges):

  | Holes | Before | After |
  |---|---|---|
  | 100 | 0.43 s | 0.06 s |
  | 400 | 2.1 s | 0.21 s |
  | 1024 | ~9 s | 0.8–1.5 s |
  | 2500 | 31 s | 2.2–3.3 s |
  | 5041 | 24 min, then an error | 6.1–7.7 s |
  | 10000 | — | 14–20 s |
  | Circular 1000 (r0.4, at 1.2 mm) | > 10 min (one Boolean per copy) | 0.5 s |
  | Circular 5000 | — | 9.3 s |
  | Join 400 bosses | 13 s | 1.9–4.9 s |
  | Join 1024 bosses | 35–39 s | 9.8 s |

  Where the time went at 2500 (31 s): a mesh of the compound tool for the sign of the volume in
  `join_apart` (6.5 s), the volumes of the tool and the result for the Boolean check (6.5 + 1.3 s),
  `meets` (2.5 s), lost history → `provenance::trace` (9 s, quadratic), a mesh of the result
  during "healing" (1.3 s), `to_brep` (3.6 s). Fixed on our side: no `meets` for copies, "did it
  cut anything" by the face count, the copies' boxes as oriented boxes with an exact tolerance
  (otherwise Circular = one Boolean per copy), `to_brep` without quadratic spots. Fixed in the
  kernel (`vendor/solidcraft-kernel`, `vendor/README.md`): budgets that grow with the operands,
  no meshes just for the direction, exact volumes of the prisms, the quadratic spots.
  At 5041 now: Boolean ~4 s (2D prismatic path), `to_brep` ~4 s (of which 3 s is surface
  recognition — `surf_of` ~2.4 ms per face, in parallel), the edge preview 0.05 s.

- **2026-10-19** — reordering in the browser: the dependency check (the strings of 30
  features) takes < 1 ms; the cost is the regeneration from the moved place on. A plate with 29
  holes in one body: each Cut ~0.8 s (grows with the face count), a move to the top = 16–27 s
  (as long as Rebuild All) — that is why the case in `perf.rs` uses separate blocks. Improvement
  for later: independent neighbouring features (swapped without shared faces) could use the cache.

- **2026-10-14** — the exact kernel (SolidCraft/truck): the test part from seconds and ~20 000
  faces (faceted kernel) to 135 ms and 26 faces.
- **2026-10-14** — Fillet/Chamfer that the exact kernel refuses no longer build the whole part
  with the faceted kernel (13–19 s per preview, freezing, a possible crash), but give an error in
  < 1 s. The Extrude/Revolve/Fillet/Chamfer preview runs on a background thread.

- **2026-10-14** — many profiles in one Cut (grids, holes): the tools are gathered with
  SolidCraft's `union_apart` (no intersection) and the body is cut once: 36 round holes
  30 s → 1.2 s, a 12×12 checkerboard grid 2.3 s → 0.2 s.
- **2026-10-14** — a cache of the regeneration steps (`part::BuildCache`): key = the previous
  step + the feature + its sketch (geometry and plane); for a new or changed feature only it and
  those after it are built. Edit Feature in the matrix 141 → 93 ms; 36 holes with a chamfer
  5.4 → 4.2 s.

- **2026-10-14** — `to_brep`: surface recognition (`surface_of`) for each face is independent
  and heavy with fillets (torus); it is done in parallel (`std::thread::scope`):
  36 filleted holes 469 → ~80 ms, the whole conversion 0.9 → 0.5 s. A point for each circle
  instead of each half: the same result, no speed-up (the kernel merges the halves itself).

- **2026-10-14** — sketch solving: the Jacobian is a **sparse matrix** (every equation is
  differentiated only over the unknowns it reads); the rank — Gaussian elimination with partial
  pivoting instead of SVD; the degrees-of-freedom analysis — a check "is this motion in the row
  space" instead of an eigendecomposition of JᵀJ; above 150 unknowns the step is solved with a
  sparse LDLᵀ factorization (minimum-degree ordering). A 10×10 pattern of rectangles (808
  unknowns): solve 438 → 2 ms, DOF analysis 730 → 4 ms, a drag step 416 → 12 ms. Tried:
  conjugate gradients (Jacobi and SSOR) — ~500 iterations, 40–50 ms (the matrix of an
  under-constrained sketch is nearly singular). In the tests the fast rank and analysis are
  compared with the slow ones (SVD/eigen).
- **2026-10-14** — the speed tests measured the regeneration cache (0 ms): the clone now gets
  an empty cache (`p.build_cache = Default::default()`).

- **2026-10-19** — Shell: on the test part (26 faces, fillets and a chamfer) the kernel itself
  takes ~230 ms. The body is not convex, so `sk::shell` takes the general path: triangulation
  plus a Boolean cut of the cavity. Our steps (points on the faces, names) ~6 ms,
  `to_brep` ~27 ms. The preview runs on a background thread.
- **2026-10-19** — Shell refused by the kernel with "the rim would have no thickness" (a fillet
  at the removed face ≥ the thickness): the fallback path is no longer run after the refusal,
  which is geometrically proven. The refusal 6.9 s → 78 ms.
- **2026-10-19** — patterns and mirror: the copies of one feature are made with
  `sk::transform_matrix` (under 3 ms for 100 copies) and gathered with `union_apart` into one
  tool, the body is cut/joined once. 100 bosses (SolidCraft #2076, there 225 pins
  in 527 s): `union_apart` ~0.3 s, the union with the plate ~1.0 s, `to_brep` ~70 ms.
  The times swing with the machine's load (parallel compilations).

- **2026-10-19** — Hole: one stepped tool per hole (counterbore + hole in one profile) made 36
  counterbored holes in 43 s (the time grew as n^1.4). Like SolidCraft: first all seats (one
  Boolean), then all holes through their floors (a second Boolean) — 1.6 s.
- **2026-10-19** — modeled thread: a Boolean of the exact kernel with the smooth helical surface
  of `sweep_helix` (B-spline) — 2.5 s for half a turn through a hole, over 60 s once it crosses a
  plane, 8 turns did not finish in 15 min. Instead only the zone around the thread (a ring around
  the hole) is cut faceted (`faceted_boolean` with a mesh of the groove, 36 sections per turn),
  and the rest of the body stays exact: M8 × 10 mm in ~5 s (the zones of different holes are cut
  in parallel). Threads are cut after all features (cached).

## Open

- G2 fillet of a cylinder's rim (2026-12-08, kernel update 5; rule 20): a Ø20 × 50 shaft's top rim, r 2, Smooth (G2)
  — the owner's case took 9.7 s in the debug app. Measured in the test profile (dependencies at opt-level 3, so the
  kernel runs optimised; the machine busy with another build for the first minutes): the circular (G1) round 64 ms
  on a revolved shaft, 104 ms on one healed by Delete Face (ring groove); the G2 round 60 s and 72 s for the whole
  `add_blend`, of which the kernel's `fillet_g2` call alone (SMLib's G2 blend + its closed-solid check) was 26 s and
  38 s and our `blend_result` 0.1 ms. The rest (~34 s) lies after the step, most likely the display mesh / B-rep
  conversion of the G2 face (not yet confirmed: the probe build was stopped by the night run's lock). The G2 rounds
  of straight edges stay fast (4 box edges within the 1500 ms row). Not fixed: the time is in SMLib's G2 blend of a
  circular edge (vendor `blend_smlib::fillet_g2`), to profile there next (the timing patch is kept outside the repo).

- Sheet metal solids (2026-10-28): `named_solid` and the flat pattern grow faster than the number of panels —
  4 flanges 61 ms in all, 16 (a Flange with 3 further bends on 4 edges) ~0.19 s for the solid and ~0.3 s for
  the flat. Not measured inside the vendored `solidcraft-doc` yet.

- Assembly solver: v1 (dense, 2026-10-23) took 185 ms for 30 components. v2 (2026-10-24): passes along
  the constraint graph, per-constraint Jacobians — 30 cubes 1.2 ms, 200 / 500 / 1000 cubes with the first
  Mate changed 7 / 20 / 45 ms (budgets 40 / 100 / 200 ms). Loops still solve densely over their
  components: a 1000-part loop would be slow (sparse LDLᵀ as in the sketch solver if it ever matters).

- Countersinks (ROADMAP K4, 2026-10-23): a cone tool through truck's general Boolean, ~0.33 s per
  hole and superlinear in one feature (36 holes ~40 s). `exact::cone_tool` (a tapered disc, as
  SolidCraft builds countersinks) instead of a tool of revolution: 0.87 → 0.33 s for one hole.
  Rejected: cropping truck's interference meshes, bores first.
  **90° countersinks on a face square to the hole** (start and far side) are now the kernel's
  equal chamfer of each bore rim after the bores (`exact::chamfer_circles`): 6 holes chamfered at
  both ends 3.0 s → 0.34 s (budget 1 s), 36 countersunk holes ~40 s → 2.3 s (budget 5 s). Other
  angles, tilted or curved faces and a failed chamfer still cut the cone tools.

- Patterns: recognizing the cylindrical faces in `to_brep` (`sk::face_surfaces`, ~2.4 ms per
  face) is half of the time above 5000 copies; Join of bosses (SolidCraft's general path with
  meshes of both operands, `sew_touching_with_sources`) — 1024 in 9.8 s. See
  `docs/SOLIDCRAFT_ISSUES.md`.

- Modeled thread: in slabs ~0.2–0.7 s per slab of 2 turns (the faceted Boolean), in parallel; a
  refused slab (depending on the position of its plane) is cut again — one more round. A faster
  way: the groove built directly as faces of the zone, without a Boolean.

- Chamfer of 72 semicircular edges (36 holes): ~3 s in the kernel itself (SolidCraft builds a
  tool for each edge and unites them one by one). **Tried and rejected (2026-10-14):** a revolved
  tool for each circle, gathered with `union_apart`, one cut — 100 s (cutting with a compound
  tool of 36 bodies is much more expensive for truck than 36 small ones). Next: in groups of
  nearby holes, or in parallel over independent regions.
- Booleans with a sphere or a torus in `tests/boolean_identity.rs`: up to ~50 s per pair
  (cylinder/sphere, torus/cylinder). Investigate how SolidCraft speeds them up (and whether the
  time is in the operation itself or in the measuring/triangulation) before giving them to the
  user.
- Shell 2 of a disc r20 × 5 with a filleted top edge r1 (bottom removed): ~850 ms in `sk::shell`
  (the rounded face is offset and degenerates into a sharp corner). In the matrix it has a
  budget of 1500 ms.
- Primitives (2026-10-19): a box, a cylinder with a Cut to an inclined work plane (extrusion
  beyond + intersection with a half-space) and a sphere with Join — ~2.9 s in total in the test
  profile (alone, without other compilations), budget 4000 ms. The most expensive are truck's
  Booleans with the sphere; speed-up: one Boolean instead of two for the cut-off (the half-space
  directly as a Cut).

2026-11-03, Component Library, Full level: `library_full_details_within_budget`, every row with a detail and every tapered or spherical roller bearing as a new member, worst 319 ms (Series 222 22210) against the 500 ms of spec 6.3 §6.6. A carriage bolt's neck as a Join took up to 16 s, as one stepped body 66 ms; a slot through a dome 4-5 s, through a cone and a flat 0.4 s.
