# Feature specifications

One file per feature or mechanism. Each file describes **exactly what** the feature does in Autodesk Inventor (the functional reference, Inventor 2027) and **how far we have got**. It is used as:

- a **specification** before implementing: all inputs, settings, restrictions and edge cases;
- a **checklist**: the status of every item, ✅ done · 🟡 partial · ⬜ to do · ⛔ not applicable yet (waiting for another feature);
- a **reference** whenever it is unclear how the program should behave.

**Rules:**
- Specs are written in **English**, **in our own words**. No Autodesk text, images or file names are copied. Command and option names are kept as in Inventor's interface, for easy migration.
- Source: the Inventor Help (help.autodesk.com, `Inventor-Help`) and the API object model (`Inventor-API`), which hints at which definitions the feature has. The link is recorded at the end.
- The number in the file name points to the section in [FEATURES.md](../FEATURES.md).
- The file is updated together with the code (rule 9 in `CLAUDE.md`).

**Template:**
1. Purpose
2. Inputs (profiles, geometry, selections)
3. Settings — a table: option · Inventor behaviour · restrictions · our status
4. Behaviour in the model browser and when editing
5. Edge cases and errors
6. How we implemented it (modules, topology names)
7. Sources

## Workflow for one feature

1. **Specification:** the file here, based on the Inventor Help; every option with status ⬜.
2. **Data model** in the right layer (`kernel`, `sketch`, `part`, `document`), with tests: exact number of degrees of freedom, 0 redundant constraints, volume, Euler, orientation, as the case requires.
3. **Interface** per [0-ui.md](0-ui.md):
   - a ribbon command;
   - a prompt at every step;
   - a preview;
   - settings in Properties;
   - Undo;
   - errors in the status bar.
4. **Visual check** in the running application (the scripts from `CLAUDE.md`), with screenshots.
5. **Statuses** in the spec, in `FEATURES.md` and in `ROADMAP.md` are updated **in the same change**. Status ✅ is set only after a visual check.

## Contents

| File | Topic |
|---|---|
| [0.3-view.md](0.3-view.md) | View: Orbit over the poles, ViewCube (Home, compass, dragging, transitions), axis triad |
| [0.5-parameters.md](0.5-parameters.md) | Parameters, expressions, link to dimensions and tolerances |
| [0.6-files.md](0.6-files.md) | New, Open, Save, Save As, Export, recent files, the file dialog (also on Windows) |
| [0.6a-file-types-projects.md](0.6a-file-types-projects.md) | One extension per document kind (`.ccpart`, `.ccasm`, `.ccdrw`, `.ccpres`), design projects (`.ccproj`) |
| [0.6b-multi-document-files.md](0.6b-multi-document-files.md) | Many documents in one design file (New Part / Assembly / Drawing in this file, Documents panel) and separate files (extract, embed, pack, unpack) |
| [0.6c-templates.md](0.6c-templates.md) | Templates: the templates folder (per project), Create New File, a new document from a template, Save Copy As Template |
| [0.6d-pack-and-go.md](0.6d-pack-and-go.md) | Pack and Go: a file and everything it links copied to one folder with links that work there; finding a moved link in the project |
| [0.17-home.md](0.17-home.md) | Home: the start page — active project, New / Open, recent documents, learning links |
| [0.18-themes-colours.md](0.18-themes-colours.md) | Themes and colour management: UI Theme, In-canvas Color Scheme, the Colors tab |
| [0.19-long-operations.md](0.19-long-operations.md) | Long operations: progress in the status bar, fast path for many through cuts, work off the main thread |
| [0.20-large-models.md](0.20-large-models.md) | Large models: levels of detail, instancing, Undo with shared snapshots / deltas, parallel regeneration, OK in the background, hover and pick at scale (plan, all ⬜) |
| [0.22-design-doctor.md](0.22-design-doctor.md) | Design Doctor: every problem of the active part, assembly or drawing in one window, with cause, Select / Edit / treatments, Fix All Safe and a status-bar marker |
| [0.21-ui-modernisation.md](0.21-ui-modernisation.md) | Interface modernisation: what Inventor changed in its UI and workflow 2023–2027, our state per row, the audit of our commands ranked by impact |
| [0.10-physical.md](0.10-physical.md) | Physical Properties: mass, volume, area, centre of gravity, inertia |
| [0.7-api-mcp.md](0.7-api-mcp.md) | API for agents: the MCP server over stdio, tools, batches, progress / cancel, security |
| [0.9-selection.md](0.9-selection.md) | Selection, filters, prehighlight, Select Other, context suggestions |
| [0.15-context-menus-shortcuts.md](0.15-context-menus-shortcuts.md) | Right-click by object kind and place, marking menu, keys and aliases, alias field, command search (Alt+S), mouse, accessibility; plan of the groups |
| [0.9a-selection-filters.md](0.9a-selection-filters.md) | One selection model: everything + filters, Select Priority, intersection with the command's selector, Shift + right-click menu |
| [0.14-diagnostics.md](0.14-diagnostics.md) | Diagnostics: session log, action journal and replay, autosave and Restore, crash report, Save Diagnostics |
| [0.15-context-menus-shortcuts.md](0.15-context-menus-shortcuts.md) | Right-click, keys, aliases, command search, command registry (G0) |
| [0.11-presets.md](0.11-presets.md) | Presets: ready-made sets of settings in command panels (Last Used, No Preset, built-in) |
| [4-drawings.md](4-drawings.md) | Drawings: sheets, views (HLR), annotations, tables, output — research document and stages D1–D6 |
| [4.4-parts-list.md](4.4-parts-list.md) | Assembly views in drawings, Parts List (columns from any property, overrides by part number, sort / renumber, hidden and custom rows, wrapping), Balloon, Auto Balloon |
| [4.8-sheet-metal-drawings.md](4.8-sheet-metal-drawings.md) | Sheet metal in drawings: flat pattern views (Bend Centerline / Bend Extent layers), Bend Notes; bend tables next |
| [4.9-format-text.md](4.9-format-text.md) | Format Text for notes: runs (font, size, colour, styles), justification, spacing, rotation, border / fill, symbol palette, live fields (stage D-S2) |
| [4.10-break-view.md](4.10-break-view.md) | Break view: Rectangular / Structural breaks, gap, display, symbols, true dimensions across a break (stage D-S6) |
| [4.13-drawing-resources.md](4.13-drawing-resources.md) | Drawing Resources: title blocks, borders (zones, connection points), sketched symbols, prompted entries (stage D-S5) |
| [4.14-drawing-dimensions.md](4.14-drawing-dimensions.md) | Drawing dimensions: every type of the Dimension command, pick orders, Dimension Type (stage D-S3) |
| [4.15-section-participation.md](4.15-section-participation.md) | Section participation: which components an assembly section view cuts (part, occurrence, view; standard parts) |
| [4.12-drawing-sketches.md](4.12-drawing-sketches.md) | Drawing sketches on the sheet or a view, Draft View (stage D-S5) |
| [4.11-break-out.md](4.11-break-out.md) | Break Out: a local section inside a closed view sketch profile to a depth (From Point, To Sketch, To Hole, Through Part), hatched cut face (stage D-S6) |
| [4.6-drawing-styles.md](4.6-drawing-styles.md) | Drawing styles: the Style and Standard Editor of drawings (dimension, text, leader, centre mark, hatch, view annotation styles, layers, Object Defaults) |
| [4.7-drawing-commands.md](4.7-drawing-commands.md) | The whole Inventor drawing command set (Place Views, Annotate, Manage): each command's dialog first, logic later (parts list / BOM source, balloons, dimension sets, tolerances, symbols, welding, hole tables, revisions, model reference) |
| [6.1-frame-generator.md](6.1-frame-generator.md) | Frames (Frame Generator): Insert Frame, End Cap, Change, Miter, Corner Joint, Trim/Extend, Notch, Lengthen/Shorten, Reuse, Frame Member Info, Refresh, naming, cut lists — stages F0–F5 |
| [6.4-weldments.md](6.4-weldments.md) | Weldments: Convert to Weldment, Preparation / Welds / Machining groups, Fillet, Groove and Cosmetic welds, Welding Symbol, Bead Report, drawing states — stages W0–W5 |
| [5.7-part-families.md](5.7-part-families.md) | Part families (Create Part Family), the base of the library |
| [6.2-bolted-connection.md](6.2-bolted-connection.md) | Bolted Connection (Design Accelerator): placements, Through All / Blind, fastener stack, holes as assembly features, Follow Pattern, editing, strength check |
| [6.2-design-calculators.md](6.2-design-calculators.md) | Design calculators: free sources (NASA RP-1123 / 1152 / 1105, Kimball & Barr), Shaft generator with its calculation, parallel keys, spur / helical gears |
| [6.2-calculators.md](6.2-calculators.md) | Calculators that place nothing: Butt / Fillet (plane, spatial) / Plug and Groove / Spot welds, Cylindrical Press Fit, Cone Joint, Power Screw, Limits and Fits; free sources, records in Calculations |
| [6.2-mechanical-calculators.md](6.2-mechanical-calculators.md) | Tolerance Calculator, Separated / Slotted Hub, Drum / Disc / Cone / Band Brakes, Bearing Calculator, Engineer's Handbook; free sources, records in Calculations |
| [3.5a-tolerance-analysis.md](3.5a-tolerance-analysis.md) | Tolerance Analysis: an assembly stack of parallel faces, worst case and RSS, contributions |
| [6.2-generators-vs-inventor.md](6.2-generators-vs-inventor.md) | Gap report: every Design Accelerator generator and calculator of Inventor 2027 against ours (options, standards, relationships and motion links, free or sold data), prioritised work list |
| [6.3-content-center.md](6.3-content-center.md) | Component Library: placing, defining and publishing; samples, plan CC0–CC7 |
| [5.6-sheet-metal.md](5.6-sheet-metal.md) | Sheet Metal: rules, features, flat pattern, DXF — research document and stages (nothing implemented yet) |
| [3.0-assembly-commands.md](3.0-assembly-commands.md) | The whole assembly command set (Assemble, Design, Inspect, Manage, View, Environments) with every dialog, interface first |
| [3.7a-pattern-placements.md](3.7a-pattern-placements.md) | Pattern Component at Placements: copies of components at freely picked points, hole rims and faces, associative, no relationships (our extension) |
| [3.6-bom.md](3.6-bom.md) | Bill of Materials: Model Data / Structured / Parts Only, BOM Structure, merge, Export |
| [0.16-iproperties.md](0.16-iproperties.md) | Properties: General, Summary, Project, Status and custom properties of every document |
| [0.13-ui-layout.md](0.13-ui-layout.md) | Interface layout: panel sizes, ribbon collapsing, User Interface, Clean Screen, Full Screen, floating windows, `settings.json` |
| [0-ui.md](0-ui.md) | Interface: look, colours, glyphs, command behaviour, selection, guiding the user, performance |
| [1.1-sketch.md](1.1-sketch.md) | 2D sketch: creation, editing, coordinate system, projections, settings |
| [1.2-sketch-geometry.md](1.2-sketch-geometry.md) | Drawing tools, Fillet and Chamfer, Format |
| [1.2a-splines.md](1.2a-splines.md) | Splines: Interpolation, Control Vertex, Equation, Bridge; handles, methods, curvature |
| [1.2b-ellipse.md](1.2b-ellipse.md) | Ellipse and elliptical arcs: creation, dimensions, constraints, Trim / Offset, exact faces |
| [1.3-constraints.md](1.3-constraints.md) | Geometric constraints, degrees of freedom, colours, Relax Mode, solver |
| [1.4-dimensions.md](1.4-dimensions.md) | Dimensions: General Dimension, Edit Dimension, driven, display, tolerances |
| [1.5-inference.md](1.5-inference.md) | Snapping and automatic constraints |
| [1.6-modify.md](1.6-modify.md) | Trim, Extend, Split, Offset, Move, Copy, Rotate, Scale, Stretch |
| [1.7-patterns.md](1.7-patterns.md) | Rectangular, Circular, Mirror |
| [1.8-project-geometry.md](1.8-project-geometry.md) | Project Geometry |
| [1.9-profiles.md](1.9-profiles.md) | Profiles and regions |
| [1.9a-sketch-doctor.md](1.9a-sketch-doctor.md) | Sketch Doctor: diagnose and repair a sketch (open loops, gaps, duplicates, tiny curves, self-intersections, constraints) |
| [2.0-part-commands.md](2.0-part-commands.md) | The whole Inventor part command set (3D Model, Inspect, Tools, Manage, View, Environments) with every dialog, interface first; right-click menus by object kind (rule 17) |
| [5.4-surfaces.md](5.4-surfaces.md) | Stitch, Boundary Patch, Trim, Extend, Ruled Surface, Replace Face, Sculpt as `BodyOp` variants (format revision 37) |
| [5.5-freeform.md](5.5-freeform.md) | Freeform: control-cage B-spline surfaces (Freeform Plane), Edit Form (pick and drag cage points, falloff), the steps to Cylinder / Torus and n-sided cages |
| [5.5a-direct-edit.md](5.5a-direct-edit.md) | Direct Edit: Move / Size / Scale / Rotate / Delete of faces and solids on the body as it stands (`BodyOp::DirectEdit`) |
| [5.4a-surface-workflow.md](5.4a-surface-workflow.md) | Review of surface work: highlight, visibility (Alt+V), Trim preview, Loft / Patch between surfaces, Creo-like chains; the order of work |
| [5.4b-surface-conditions.md](5.4b-surface-conditions.md) | Continuity at the edges a surface starts from: Contact / Tangent / Smooth (G0–G2), Weight, Direction, command by command |
| [2.14-delete-face.md](2.14-delete-face.md) | Delete Face: Individual Faces (Heal or open into a surface) or a whole Lump or Void; `BodyOp::DeleteFace` |
| [2.14-thicken-offset.md](2.14-thicken-offset.md) | Thicken/Offset: faces or quilts thickened (Join, Cut, Intersect, New Solid) or offset into a surface; `Feature::BodyOp` |
| [2.1-extrude.md](2.1-extrude.md) | Extrude, including consumed and shared sketches |
| [2.2-revolve.md](2.2-revolve.md) | Revolve, axis and centreline, diametric dimensions |
| [2.3-hole.md](2.3-hole.md) | Hole: Simple / Clearance / Tapped, seats, terminations, standards in CSV, drawing note |
| [2.4-fillet.md](2.4-fillet.md) | Fillet (rounding of edges) |
| [2.5-chamfer.md](2.5-chamfer.md) | Chamfer |
| [2.8-draft.md](2.8-draft.md) | Face Draft: Fixed Edge, Fixed Plane, pull direction |
| [2.6-shell.md](2.6-shell.md) | Shell: Remove Faces, Inside / Outside / Both, closed cavity |
| [2.7-rib.md](2.7-rib.md) | Rib / Web: ribs and webs from open profiles, To Next / Finite, Draft, bosses, networks |
| [5.3-coil.md](5.3-coil.md) | Coil: springs and helical grooves, three methods, Taper, closed ends, thread with Cut |
| [3.1-assemblies.md](3.1-assemblies.md) | Assemblies: placing components, constraints (Mate, Flush, Angle, Tangent, Insert, Symmetry), joints; one solver for both; what is taken from SolidCraft; plan and cost |
| [3.9-representations.md](3.9-representations.md) | View and positional representations, model states |
| [3.10-top-down.md](3.10-top-down.md) | Top-down design: Create in place, Edit in place, cross-part references and Update, adaptivity, Derive, Make Part / Make Components, layouts and skeletons, assembly features, linked parameters; order of work T0–T10 |
| [3.1a-subassemblies.md](3.1a-subassemblies.md) | Subassemblies: an assembly placed in an assembly (Rigid / Flexible), nested display and picking, relationships into nested parts, BOM levels, Interference, Demote / Promote |
| [3.1b-motion-contact.md](3.1b-motion-contact.md) | Motion links, Contact Solver and sets, motion studies, exploded views, Mate of axes | 🟡 |
| [5.1-sweep.md](5.1-sweep.md) | Sweep: profile along a path (sketch or edges), Guide Rail, Parallel, Taper, Twist |
| [5.2-loft.md](5.2-loft.md) | Loft: sections (sketches, faces, point), Closed Loop, conditions, transition |
| [2.11-patterns.md](2.11-patterns.md) | Rectangular Pattern and Circular Pattern of features and bodies |
| [2.12-mirror.md](2.12-mirror.md) | Mirror of features and bodies |
| [2.9-thread.md](2.9-thread.md) | Thread: cosmetic or modeled thread, clearance for 3D printing |
| [2.10-work-features.md](2.10-work-features.md) | Work planes, axes, points |
| [2.13-booleans.md](2.13-booleans.md) | Join / Cut / Intersect, Surface, representation of the result |
| [2.13-move-bodies.md](2.13-move-bodies.md) | Move Bodies: Free Drag, Move Along Ray, Rotate About Line, several moves; `BodyOp::MoveBodies` |
| [2.13-copy-object.md](2.13-copy-object.md) | Copy Object: faces or bodies into surfaces, a composite, a solid or solids; Delete Original; `BodyOp::CopyObject` |
| [2.13-combine-split.md](2.13-combine-split.md) | Combine (Base, Toolbodies, Keep Toolbody) and Split (Split Face, Trim Solid, Split Solid) |
| [2.15-materials.md](2.15-materials.md) | Materials, appearances, overrides, libraries, Styles Editor |
| [2.16-browser.md](2.16-browser.md) | Model browser: order, nested sketches, bodies, End of Part, reordering, Suppress, Delete, Rename |
| [1.10-3d-sketch.md](1.10-3d-sketch.md) | 3D sketch: lines and points in space, bends, Parallel / Perpendicular, a Sweep path |
| [1.11-sketch-text.md](1.11-sketch-text.md) | Sketch text: fonts, size, stretch, stored outlines, letters as profiles |
| [5.8-plastic-parts.md](5.8-plastic-parts.md) | Plastic part features: Grill, Boss, Rest, Snap Fit, Rule Fillet, Lip |
| [2.17-emboss.md](2.17-emboss.md) | Emboss / Engrave: from a face, from the plane with taper, wrapped onto a cylinder |
| [2.18-simplify.md](2.18-simplify.md) | Simplify a part: features by kind and size, bodies, envelopes, internal bodies, voids; as a model state or a linked part |
| [3.11-simplify.md](3.11-simplify.md) | Simplify an assembly into one linked part: envelopes, components left out, per-part features, styles |
| [7.1a-frame-analysis.md](7.1a-frame-analysis.md) | Frame Analysis: beams, constraints, loads, results, modal — stages FA1–FA5 |
| [1.11a-insert-dxf.md](1.11a-insert-dxf.md) | Insert AutoCAD File: a DXF drawing into a sketch (layers, units, joined ends) |
| [7.2-dynamic-simulation.md](7.2-dynamic-simulation.md) | Dynamic Simulation: joints, gravity, springs, loads, time integration (SolidCraft dynamics) |
| [7.7-export.md](7.7-export.md) | Export: STL, STEP, GLB |
| [7.7a-import.md](7.7a-import.md) | Import: STEP (AnyCAD Convert / Reference Model) |
| [7.7b-feature-recognition.md](7.7b-feature-recognition.md) | Feature recognition of imported bodies: holes and hole patterns (stage 1), fillets, pockets, the base, relationships |
| [7.7c-assembly-recognition.md](7.7c-assembly-recognition.md) | Recognize Relationships: relationships between the parts of an imported assembly |
| [7.7d-repair-bodies.md](7.7d-repair-bodies.md) | Repair Bodies: Find Errors (gaps, openings, face orientation...), Heal Errors, Stitch and the other repair tools of imported bodies |

Test matrix of the main features: [TESTING.md](TESTING.md).
