# User interface and migration from Inventor

> **The full reference** (every mouse action, key, menu, field and setting, as they are in the code) is
> **[REFERENCE.md](REFERENCE.md)**. This file describes the idea, the layout and the migration from
> Inventor; where they differ, REFERENCE.md wins (it follows `src/gui/*.rs`). Checked against the code on
> 2026-10-19. ⬜ marks what is planned but not done yet.

Goal: a designer who works with Autodesk Inventor sits down in front of 3DCadCraft and **knows where everything is**. They find the same screen layout, the same concepts, the same mouse and keys, and the same order of work (sketch → constraints → feature).

What is copied is the **organisation and the workflow**, not the graphics: the icons, the name and the look are 3DCadCraft's own. The arrangement "ribbon with tabs + model browser + properties panel + ViewCube" is common practice in modern CAD systems.

## 1. Screen layout

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ [File] Open Save │ Undo Redo Rebuild │ Select ▾ │ Material ▾ Appearance ▾ │ Part1 * │ ← Quick Access
├──────────────────────────────────────────────────────────────────────────────┤
│  3D Model │ Sketch │ Inspect │ Tools │ Manage │ View                           │ ← ribbon tabs
│ ┌────────┐┌──────────────────────────┐┌─────────────────┐┌──────────┐        │
│ │ Start  ││ Extrude Revolve Hole ... ││ Fillet Chamfer  ││ Plane    │        │ ← command panels
│ │ Sketch ││         Create           ││     Modify      ││  Work    │        │
│ └────────┘└──────────────────────────┘└─────────────────┘└──────────┘        │
├──────────────┬──────────────────────────────────────────┬────────────────────┤
│ Model        │                                    ┌───┐ │ Properties         │
│ ▾ Bracket    │                                    │TOP│ │ ─────────────      │
│   ▾ Plate    │            3D view                 └───┘ │ Sketch1            │
│     ▸ Origin │                                 ViewCube │ DOF: 0             │
│     ▾ Sketch1│                                          │ Distance 30 mm     │
│       H, V … │                                    X/Y/Z │ …                  │
│     Body1    │                                   triad  │                    │
├──────────────┴──────────────────────────────────────────┴────────────────────┤
│ Sketch1: Fully constrained · prompt │ message │ mm ISO │ ms │ DOF Slice Align Relax │ БГ │ Mouse │
└──────────────────────────────────────────────────────────────────────────────┘
```

| Area | In Inventor | In 3DCadCraft | Status |
|---|---|---|---|
| File button + Quick Access | File menu, Quick Access Toolbar | **File** menu (New, Open, Open Recent, Save, Save As, Save as Folder, Export); buttons **Open**, **Save**, **Undo**, **Redo**, **Rebuild** (Rebuild All); **View** (User Interface: check boxes for the panels, Clean Screen, Full Screen, side of the browser and Properties, Reset UI Layout — [spec/0.13-ui-layout.md](spec/0.13-ui-layout.md)); **Select: …**; **Material** and **Appearance** lists (with `*` when faces/features/bodies have their own look); the document name (`*` = unsaved changes). There is no New button — New is in File and Ctrl+N | 🟡 |
| Ribbon with tabs | Ribbon (3D Model, Sketch, Assemble, Annotate, Inspect, Tools, Manage, View, Environments) | always the same 6 tabs: **3D Model, Sketch, Inspect, Tools, Manage, View**; Sketch is visible outside a sketch too (its commands are grey). Collapses to the tabs (`^`/`v` button or double click on the active tab; a click on a tab shows the panels temporarily). Tabs per document type (assembly, drawing) ⬜ | 🟡 shell; unfinished commands are grey with the tooltip "Planned — docs/FEATURES.md, section X" |
| Model browser | Model Browser | **Model**: project → documents → Origin, sketches, constraints, bodies; the width can be dragged and is remembered, on the left or on the right (View ▸) | 🟡 |
| Properties panel | Property Panel (replaces modal dialogs in newer versions) | **Properties**: the parameters of the selected item, editable in place; the command dialogs; the width can be dragged and is remembered, on the right or on the left (View ▸) | 🟡 |
| ViewCube | ViewCube | ViewCube in the top right corner: click on a face/edge/corner = view (smooth transition), dragging the cube = Orbit, compass below it (drag = rotation about Z, click on N/E/S/W = view from that side), house = Home, right click = menu; semi-transparent when the mouse is far away ([spec/0.3-view.md](spec/0.3-view.md)) | 🟡 |
| 3D indicator | axis triad (bottom left in Inventor) | X/Y/Z triad **bottom right** in the view | 🟡 |
| Status bar | Status Bar | sketch state + prompt for the step; message about the last operation; `mm`, `ISO`; frame time; in a sketch: drop-down for the dimension labels (Value / Name / Expression / Tolerance), buttons **DOF**, **Slice**, **Align**, **Relax**; **БГ** (prompts in Bulgarian); `Mouse: …` (the profile) | ✅ |
| Navigation Bar | Navigation Bar | Pan / Zoom / Orbit / Look At buttons | ⬜ |
| Marking menu | radial right-click menu | ordinary context menu. In the view: **Repeat <command>**, **Appearance ▸** (with objects selected), **Projection ▸**, **New Sketch**; in a sketch also **Done**, **Cancel (Esc)**, **Finish 2D Sketch**, menus for curves and dimensions. In the browser: Edit Feature, Edit Sketch / Finish 2D Sketch, a sketch's commands as in its menu in the view (Sketch Doctor, Extrude, Revolve, Sweep, Coil, Rib, Hole, Slot, Emboss, Grill, Boss, Rest, Snap Fit, Sketch Driven Pattern — the sketch is their input), Share Sketch / Unshare, Redefine, Look At, Hide/Show, Material ▸ / Appearance ▸, New Sketch, Delete (see [REFERENCE.md §2](REFERENCE.md#2-context-menus-right-click)). Radial menu ⬜ | 🟡 |
| Mini-toolbar | floating toolbar during a feature | **suggestion bar** next to a selected face/edge (New Sketch, Extrude/Press-Pull, Edit Feature, Edit Sketch, Look At; Fillet / Chamfer). Values in place in the view (e.g. the distance in Extrude) ⬜ — for now there are manipulators and fields in Properties | 🟡 |

**The ribbon (the same for every document today):**
- **3D Model, Inspect, Tools, Manage, View** and **Sketch**. Tools has a **Material and Appearance** panel (Material, Appearance, Adjust, Clear); Manage — **Documents** (the design file's documents: New Part / Assembly / Drawing in this file, Duplicate, Rename, Delete, the Documents window), **Storage** (Save to Separate File, Embed, Embed All, Separate All) and **Styles and Standards** (Styles Editor, Update, Purge); Inspect → **Physical Properties**.
- **Sketch tab:** panels Create (with the **Project Geometry** split button: Project Geometry — points and curves from earlier sketches, model vertices, edges and faces, work features, and while a part is edited in place the edges and faces of the other components; Shift = construction; Ctrl = the whole loop of the edge under the cursor (on the face parallel to the sketch); Esc / right click → Done stops it —, **Project Cut Edges** (PCE) and **Project Flat Pattern** (PFP)), Modify, Pattern, Constrain, Format, Exit, and outside a sketch **Start 2D Sketch** first (there is no Insert panel; Image etc. ⬜). Demo sketches are in Help → Demo Sketches.
- 🟡 **Assembly:** Assemble, Design (calculators), Inspect, Tools, Manage, View, Environments (2026-10-27: every command on the ribbon, spec 3.0).
- ⬜ **Drawing:** Place Views, Annotate, Sketch, Tools, View.

As in Inventor, entering a sketch opens the Sketch tab, and "Finish Sketch" returns to 3D Model and updates the model (the features that use the sketch follow it; while the sketch is open, the body stays the old one).

## 2. Mouse

There are selectable **mouse profiles** (**Tools → Application Options → Navigation**), so the hand does not have to relearn:

| Action | **Inventor** profile (default) | **Classic (left = orbit)** profile |
|---|---|---|
| Rotate (orbit) | **Shift + middle button**, or held **F4** + left | left drag anywhere, unless it starts on a sketch point, a manipulator or a pattern grip |
| Move (pan) | **middle button**, or held **F2** + left | right or middle button |
| Zoom | wheel, or held **F3** + left (up/down) | wheel |
| Select / drag a point | left button | left button (dragging only from a point) |
| Dragging a curve, a dimension's text, selection rectangle | left button | **do not work** (left drag rotates) |
| Fit (fits everything without changing the direction) | double click with the middle button | double click (any button) |
| Home view + Fit | **F6** or the ViewCube's house | the same |

- The wheel zooms **towards the cursor** (*Zoom to cursor*, on by default; off: about the centre of the view); the direction is reversed with *Reverse zoom direction* (also settings in Inventor).
- **Orbit pivot:** an orbit that starts over a face turns about that point (a small centre mark shows it, the point stays under the cursor); over empty space it turns about the centre of the view (*Orbit about the model point under the cursor*).
- **Default Orbit Type:** *Free* (default, Inventor's): relative to the screen — from a top view a horizontal drag tilts the model, it does not spin it about Z; *Constrained*: a horizontal drag turns about the model's Z.
- **Zoom out to new geometry:** when the edited sketch grows out of the view (typed sizes, dimensions) or a placed component does not fit, the view zooms out to everything by itself (*Zoom out when new geometry leaves the view*).
- F2/F3/F4 work only in the Inventor profile.
- The **Home** key (Zoom All in Inventor) is not bound ⬜.
- The profile, the wheel direction and the navigation options above are remembered in `settings.json`.

**Orbit over the pole:** vertical dragging does not stop at the top/bottom — the model rolls over and the view stays upside down; horizontal dragging then reverses its direction to follow the mouse. A click on the ViewCube (or F6) brings back an upright view. A drag started on the ViewCube or the compass rotates the view and selects nothing in the model; a drag or the wheel stops the running smooth transition.

**Snapping in a sketch:** the cursor snaps to a point within 12 px and to a curve within 8 px. The point has priority. A new line started or ended next to an existing point shares that point. A dragged point dropped onto another point gets **Coincident**. Dropped onto a curve, it gets **Coincident (on line/circle)**. The relation can be deleted from the Constraints list.

⬜ **SolidWorks** and **Fusion** profiles are planned too: they differ mainly in which button rotates.

## 3. Keyboard shortcuts

By default they are **as in Inventor**. Your own keys: **Tools → Customize → Keyboard** (every command with its aliases and shortcut; click a shortcut and press the keys, type aliases separated by commas; Reset / Reset All; Copy to Clipboard / Import as JSON), or **right-click any ribbon button** → *Assign Shortcut…*, *Change Alias…*, *Remove Shortcut*, *Remove Alias*, *Reset to Default* (as in Blender). They are kept in `settings.json` → `options.keymap` (only what you changed) and win over the built-in keys. The full table (with the contexts) is in [REFERENCE.md §5](REFERENCE.md#5-keyboard-shortcuts). Each key has its status in 3DCadCraft:

| Key | Action | Status |
|---|---|---|
| **F1** | the specification of the current command (`docs/spec/`) | ✅ |
| **F2** (held) + left | Pan (Inventor profile) | ✅ |
| **F2** (mouse over the browser) | Rename the selected row (feature or sketch); a slow second click does it too | 🟡 |
| dragging in the browser | feature → reorder; *End of Part* → roll back (Esc aborts) | 🟡 |
| **F3** (held) + left | Zoom (Inventor profile) | ✅ |
| **F4** (held) + left | Orbit (Inventor profile) | ✅ |
| **F5** | previous view | ⬜ |
| **F6** | Home view + Fit | ✅ |
| **F7** | Slice graphics (cuts the view through the sketch plane; in a sketch) | ✅ |
| **F8 / F9** | show / hide all constraint glyphs | ✅ |
| **F11** | Relax Mode (in a sketch) | ✅ |
| **F11** | Full Screen (outside a sketch; kept for the next start) | 🟡 |
| **Ctrl+0** | Clean Screen: only the view and Quick Access; a second press brings everything back | 🟡 |
| **Esc** over a floating window | closes it (Parameters, Options, Physical Properties, Styles Editor, the browsers…), the command is not aborted | 🟡 |
| **Esc** on an open menu or drop-down | closes only the menu (a command's Next / Back / Done / Cancel menu too); the open command stays, a second Esc ends it | ✅ |
| **Home** | Zoom All | ⬜ |
| **Align** button (status bar, in a sketch) | turns alignment to points (dashed lines) on/off | ✅ |
| **Enter** / **Space** (with no command open and no curves selected) | repeats the last command; right click → Repeat (hidden while a command is open) | 🟡 |
| **Enter** / **Ctrl+Enter** in a feature panel | Enter = OK when OK is enabled (Revolve without an axis: Continue to the axis); Ctrl+Enter = OK, also while typing in a field | 🟡 |
| letters (S, E, R, H, L, C, D, X, O) | only alone or with Shift; with Ctrl or Alt they start nothing (Alt+S is the command search) | 🟡 |
| **Ctrl+Tab / Ctrl+Shift+Tab** | next / previous document tab | 🟡 |
| **Alt+S** | the "Search commands" field in the Quick Access (↑/↓/Tab, Enter starts, Esc clears / leaves) | 🟡 |
| *Select Loop / Select Tangent Chain / Select Face Boundary / Select From-To* | Right-click menu of a surface command whose selector takes edges: the boundary loop through the edge under the cursor, the edges going on smoothly from it, the outer loop of the face there, or the edges along the boundary from the last picked edge to the one under the cursor (the shorter way); a box from empty space adds what the selector takes | 🟡 |
| *Edit Form* (Edit Feature / double-click of a Freeform) | The cage over the view: click a point to pick it, Shift adds, Ctrl removes, a click on empty space clears; drag a point to move the picked ones in the view plane (Falloff in Properties spreads it to the neighbours); Esc or Done ends; each drag is one Undo step | 🟡 |
| **Alt+V** | Visibility of the selected bodies / surfaces (of the bodies of selected faces): hides them, or shows them when hidden (a hidden body picked in the browser comes back); also *Visibility (Alt+V)* in their right-click menu, and *Show All Bodies* in the view's menu while some are hidden | 🟡 |
| letters with *Show command alias input dialog* off | multi-letter aliases gather in the status bar (`Command: SM_  (Flange)`); an alias no longer one starts with runs at once (`SMF`, `E`), one with longer ones after 0.6 s or Enter / Space (`S`); Backspace, Esc clears; red when nothing matches | 🟡 |
| right-click a ribbon tab | **Show Tabs** (turn tabs on / off, Show All), **Minimize Ribbon** | 🟡 |
| letters with *Show command alias input dialog* on (default) | the list opens next to the cursor with every match, other environments' commands greyed with the reason. One command left: it starts at once (E, RCT). Two letters or more that are a whole alias (RC beside RCT): it starts after 0.6 s unless you are choosing. A single letter with longer ones (R, S, C): it waits. Arrows or Tab choose, Space or Enter or a click starts, Esc closes |
| **S** (outside a sketch) | new 2D sketch (Start 2D Sketch); in an assembly a sketch of the assembly (Assemble › Sketch) | ✅ |
| **S3** | Start 3D Sketch: the **3D Sketch tab** (Draw: Line L, Spline SPL, Three Point Arc A, Helical Curve HC, Bend B, Point PT, Equation Curve EC, Auto-Bend AB (toggle); Constrain: Dimension D, Angle AN, Coincident CO, Parallel PA, Perpendicular PE, Parallel to Axis PX, Equal EQ, Fix FX; Modify: 3D Move M (the triad also shows on any selection: arrows, plane squares, rotation rings), Mirror MI; Insert: Include Geometry IG, Project to Surface PS, Intersection Curve IC, Silhouette Curve SC; Exit: Finish 3D Sketch FS); the panel holds the tool's options (Precise Input, radius, pitch…), the selection and the constraints list; Esc closes the triad / box, stops the tool, then finishes; Del deletes the selected constraint glyph; while Line / Point / Arc / Spline / Helical Curve run, a click in empty space lands on the drawing plane through the last point, **Shift+Space** cycles it XY → XZ → YZ (Align to Plane in the panel takes a face or work plane), **Ctrl+R** Ortho; resting ~1 s over several things the tool takes opens Select Other (←/→, Shift+wheel, click) | 🟡 |
| **]** **/** **.** **UCS** (in an assembly) | Plane / Axis / Point / UCS of the assembly (Assemble › Work Features): the part's work feature commands in the assembly's tools part, components' faces as inputs | 🟡 2026-11-07 |
| **E** (everywhere; in a sketch it first leaves the sketch) | Extrude | ✅ |
| **R** | outside a sketch: Revolve; in a sketch: Two Point Rectangle | ✅ |
| **H** (outside a sketch) | Hole | ✅ |
| **SLT** | Slot: the Hole panel with a Slot section (Fillets / Sharp Corners, Horizontal / Vertical / an edge, rotation); a hole's browser menu has Convert to Slot | 🟡 |
| **L / C** (in a sketch) | Line / Center Point Circle | ✅ |
| **D** (in a sketch) | dimension (General Dimension) | ✅ |
| **X / O** (in a sketch) | Trim / Offset | ✅ |
| **Shift** (during Trim/Extend) | toggles Trim ↔ Extend | ✅ |
| **Enter** (in a sketch) | ends the chain / spline; Geometry → next step in transformations; pattern: next selector / OK; applies Edit Dimension | ✅ |
| **Delete** | deletes the selected curves and constraints — **only in a sketch**; in the 3D view it deletes nothing (features are deleted from the browser or Properties). Delete in 3D ⬜ | 🟡 |
| **Ctrl+A** | idle view: everything of the selection mode; in a sketch: all curves | ✅ |
| **double click** on a dimension | Edit Dimension | ✅ |
| **double click** on a curve (sketch) | selects the connected chain | ✅ |
| **double click** on a work feature (browser) | Redefine: the Plane/Axis/Point/UCS command opens with the current values | 🟡 |
| **E** | Extrude | ✅ |
| **R / H** | Revolve / Hole (in 3D Model) | 🟡 R ✅; H waiting for a visual check |
| **Ctrl+Enter / +** | in the Hole / Thread panel: OK / creates the feature and starts a new one with the same settings | 🟡 waiting for a visual check |
| (no key) | Coil / Rib (3D Model → Create): Coil — Profiles → Axis (automatic with a single centerline; a list for origin and work axes); Rib — Profile (the sketch curves) → Boss Centers; a click on a row in the panel makes it active, `x` clears it; Esc cancels | 🟡 waiting for a visual check |
| (no key) | Sweep / Loft (3D Model → Create): the selectors in the panel are activated by a click; Optimize for Single Selection moves on to the next one by itself; Esc cancels | 🟡 waiting for a visual check |
| Enter / Ctrl+Enter / right button | Loft: tabs Curves / Conditions / Transition; selectors Sections → Rails or Center Line → Map Point; Enter = Continue while a required input is missing, then OK; Ctrl+Enter = OK; in the menu Continue / Back / OK and Rails / Center Line / Area Loft | 🟡 waiting for a visual check |
| **P / C** | Place / Constrain (in an assembly; C starts Constrain at once: no longer alias of the assembly starts with C (2026-11-23 they moved: Change Size SZ, Create NC, Copy DPC, Create Derived Substitutes DSU, Assembly Family AFC, Contact Solver SOC, Contact Sets STC, Clevis Pin PCV, Cylindrical Cam YCM, Compression Spring SPC, Cable & Harness HRN, Customize TCS, Center of Gravity GRV); the sketch keeps C = Circle) | 🟡 waiting for the owner's check |
| **Ctrl+Z / Ctrl+Y** (and Ctrl+Shift+Z) | Undo / Redo | ✅ |
| **Ctrl+S / Ctrl+Shift+S** | Save / Save As | ✅ |
| **Ctrl+Shift+N**, **F2** (file dialog) | New Folder; rename the selected file or folder (also on a row's right-click menu) | 🟡 |
| **Del** (file dialog) | moves the selected file or folder to the Recycle Bin after a confirmation (also the row's menu *Delete*); never a permanent delete. Row menu of a folder: *Pin to Places* (a place of its own, *Unpin from Places* on its menu); *Files of type* narrows the list; the path bar's folder buttons (with a `›` menu of subfolders) take a click, a click beside them types a path (spec 0.21 F7, F9, F10, F12) | ✅ |
| **Ctrl+Down** (in a value field) | opens the field's `>` menu (List Parameters, Recently Used, If..., Measure, Show Dimensions) (spec 0.21 P5) | ✅ |
| **Ctrl+F** (part browser) | the browser's search field (also in a part); rows whose name or id hold the text stay, a feature also by its sketches; Esc in the field clears it (spec 0.21 B1) | ✅ |
| **RTA** | View › Rotate at Angle in a part or an assembly (also the view's right-click menu): Horizontal / Vertical / Normal screen axis, increment, − / + (spec 0.21 V3) | ✅ |
| **Alt** (held, dragging a drawing view) | moves only that view: its aligned children stay, its own alignment is left; a drag without Alt aligns it again (spec 0.21 W1) | ✅ |
| right button (drawing commands) | Projected / Section / Detail / Auxiliary View, General Dimension, Centerline, Hole and Thread Note, Leader Text, Balloon: **Next**, **Back**, then Done (or Restart) and Cancel; the right click no longer ends them at once (rule 21, spec 0.21 A12) | ✅ |
| Mini-toolbar | while a command is open: OK, Next, Cancel in a small bar beside the last click in the view (else bottom middle); drag its grip, double-click puts it back; Application Options › Display › Mini-toolbar turns it off (spec 0.21 V7) | 🟡 |
| Tool palette | Fillet's Edge / Loop / Feature / Solid and Measure's Measure / Loop and filter (Any / Faces / Edges / Points) in a palette beside the panel; drag its grip into the view, double-click docks it (spec 0.21 P10, M2) | ✅ |
| Parameters › name menu | *Move to Group* (a group or New Group...), *Remove from Group*; a group row folds, its menu has Rename Group... / Dissolve Group (spec 0.21 R2) | ✅ |
| Tab menu | a document tab's right-click menu: Close, Close Other, Close Tabs to the Right, Close All (each changed file asks to be saved; Cancel stops), Open File Location, Copy Full Path (spec 0.21 D1) | ✅ |
| Ribbon button menu | *Add to Quick Access Toolbar* / *Remove from Quick Access Toolbar*: the user's commands follow Rebuild All on the toolbar, kept in `settings.json` (spec 0.21 V6) | ✅ |
| **Ctrl+O / Ctrl+N** | Open / New (empty part; both ask about unsaved changes) | ✅ |
| **Esc** | ends the current input (command, dialog, Select Other, Edit Feature); clears the selection (→ Previous Selection); in a sketch a second Esc returns to Select | ✅ |
| **Ctrl** (held, while drawing) | no H/V/∥/⊥ inference, no tangent snap and no point alignment; snapping to points, midpoints and curves (and the constraints from it) **stays** | ✅ |
| **Alt** (held, in a sketch) | nothing snaps or is inferred while drawing (the bare cursor position); Dimension and the constraint tools still pick the sketch's own geometry but project nothing of the model (without Alt a model vertex / edge under the cursor lights up and a click projects it) | 🟡 2026-11-06 |
| **Ctrl** (held, while dragging a manipulator) | finer step: 0.1 mm / 1° | ✅ |

**Further aliases** (2026-10-26; type them over the view, the tooltips show them; the command search
finds every command by its alias too):

- 3D Model: CO Coil, RI Rib, CMB Combine, SPL Split, UCS UCS, BX Box, CY Cylinder, SPE Sphere, TOR Torus.
- Sketch, Insert: IAF Insert AutoCAD File (a DXF drawing into the open sketch: layers, unit, joined ends).
- Sketch, Constrain: SD Sketch Doctor (diagnose and repair the open sketch: gaps, open loops, dangling and duplicate curves, tiny curves, self-intersections, missing coincident and redundant constraints; Fix All Safe). Also in the sketch's browser menu and the view's right-click menu while sketching; open ends are marked with small squares (Application Options › Sketch) and the status bar says "No closed profile" (click: Sketch Doctor).
- Sketch, Format: CPT Center Point converts the selected points (Shift + click, or a box takes points on no curve too).
- Sketch: TC Tangent Circle, AC Center Point Arc, RC / RCT Two / Three Point Center Rectangle, SL / SLO / SLC
  Center to Center / Overall / Center Point Slot, SLA / SLR Three Point / Center Point Arc Slot, SPV Control
  Vertex Spline, CHA Chamfer, CO Copy, RO Rotate, SPS Split, SC Scale, STR Stretch, PTH Pattern along Path,
  PPT Pattern at Points, CN Coincident, CL Collinear, CC Concentric, GND Fix, PA Parallel, PE Perpendicular,
  TA Tangent, SY Symmetric, ECS Edit Coordinate System, CT Construction, CE Centerline, NO Normal, CPT Center
  Point, CSE Constraint Settings, ESK Finish Sketch, QDR / QDS / QDT / QDL / QDV the demos.
- Inspect / Tools / Manage: PPR Physical Properties, IVS Validate Solid, AO Application Options, TDS Document Settings, MAT Material,
  APP Appearance, ADJ Adjust, APC Clear, PRM Parameters, RBA Rebuild All, DD Design Doctor, STE Styles Editor, UST Update
  Styles, PUR Purge Styles, AIC AI Connector (Tools › Automation; also the status bar's `AI`).
- Manage › Documents / Storage (spec 0.6b; part, assembly and drawing, not in a sketch): DM Documents,
  NP / NA / ND / NPN New Part / Assembly / Drawing / Presentation in This File (a part takes sheet metal
  features at any time: one part type),
  IDF Insert Document, LF Link File, DUP Duplicate, RND Rename, DDC Delete Document, XF Save to Separate
  File, MKI Embed, PK Embed All, UPK Separate All.
- View: NFR / NTP / NRT Front / Top / Right, NOR / NPE / NPO Orthographic / Perspective / Perspective with
  Ortho Faces, NVO / NVP / NVA / NVT / NVU visibility of origin planes / work planes / axes / points / UCS,
  UIB / UIP / UIR / UIS / UIV / UIT Browser / Properties / Ribbon / Status Bar / ViewCube / Axis Triad,
  UIL Reset UI Layout, UIM Minimize Ribbon.
- Assembly: FIX Grounded, UPD Update, BOM Bill of Materials.
- File / Help: NDW New Drawing, NAS New Assembly, SVF Save as Folder, SAT Save Copy As Template, PG Pack and Go, PJ Projects, FXF Export Face As, STL / STP / SGL / IGS / 3MF Export STL / STEP /
  GLB / IGES / 3MF, SDG Save Diagnostics, SLG Open Logs Folder.

E and H (3D Model) and L, D, O, X (sketch) have no longer alias starting with them, so they start at
once (a test keeps it so).

> Inventor's letter shortcuts can differ by language and version. The table will be checked against a real installation.

### Dynamic input (fields next to the cursor)

Works for Line, Center Point Circle, Two Point / Two Point Center Rectangle, Point, Move, Copy (Delta X/Y) and Rotate (Angle); details in [REFERENCE.md §4.3](REFERENCE.md#43-dynamic-input-fields-next-to-the-cursor).

| Key | Action |
|---|---|
| digits, `.`, `,` (becomes `.`), `-`, Backspace | types into the active field next to the cursor |
| Tab / Shift+Tab | next / previous field (locks what was typed) |
| Enter | places the point; the locked values become dimensions |
| Esc | clears what was typed (a second Esc ends the command) |
| ↑ | the last value typed into this field |

### Selection in 3D

| Key / action | Action |
|---|---|
| cursor over an edge/face | highlights it (green), next to the cursor: name, feature, body / length |
| click | selects (blue) and shows the suggestion bar |
| Shift+click / Ctrl+click | adds to the selection / toggles (no bar). In a sketch Shift toggles, Ctrl+click is not used |
| dragging from empty space (Inventor profile only) | rectangle: left to right — fully inside, right to left — the crossed ones too (Shift adds, Ctrl toggles) |
| double click on a face/edge | **Select Tangencies** — all tangent faces/edges |
| Ctrl+A | everything that passes the filter |
| **Select: …** (the top bar, next to Undo/Redo; also in a command) | priority: Faces and Edges / Features / Bodies / Sketch Features; **Filters ▸** (Faces, Edges, Vertices, Features, Solid/Surface Bodies, Sketches, Sketch Entities, Work Planes/Axes/Points, Origin; Select All Filters); Window/Crossing by Direction / Always Window / Always Crossing; Enable Prehighlight; Select Loop, Select Tangencies, Select Invert, Select All, Previous Selection, Clear Selection. `*` in the title = a filter is off |
| **Shift + right click** in the view | **Selection** menu next to the cursor (by context: part / command / sketch; [spec/0.9a](spec/0.9a-selection-filters.md)); does not start Pan |
| Esc | clears the selection (Previous Selection brings it back); closes Select Other |
| **Digit, `.` or `-`** over the view while a command is open | opens the value next to the cursor with that character; Enter applies, Esc drops it, Tab goes to the next value (spec 0-ui §4.2) |
| **Ctrl + right click** in a sketch | the Dimension and the constraints in a column at the cursor, or in a ring (Application Options › Sketch; spec 0.9a §6a) |
| **Right click → Next / Back** in a command | the next / previous input, then its values next to the cursor (rule 21) |
| Extrude/Revolve: dragging from empty space | picking profiles with a rectangle |
| **Rebuild** (the top bar) / Tools → Update → Rebuild All | all features again, without the cache |
| Tools → Update → **Design Doctor** (`DD`), or the red `n problems` in the status bar | the window of every problem of the active document: click a row = its cause and treatments, Select lights it, double-click opens it (Edit), Fix All Safe (spec 0.22) |
| File → **Export** → STL / STEP / GLB | file dialog with the suggested name `<name>.stl` / `.step` / `.glb` |
| **Export Face As...** (right-click menu of selected planar faces, File menu, `FXF`) | the faces' outline as `.dxf` or `.svg` (by the extension typed), suggested name `<name>-face.dxf` |
| Fillet/Chamfer: **Select** Edge / Loop / Feature / Solid | Loop and Feature: click on a face; Solid: All Edges / All Fillets / All Rounds |
| Fillet: Type Constant / Variable / Chord / Full Round; **Add set** | edge sets with different radii; Full Round: click on the middle face |
| Line: cursor on a circle/arc near the tangent point | tangent snap ("tangent" glyph): end on the curve + Tangent |
| resting ~1 s over several objects, or **→ / ↓** at once | **Select Other** (parts, and Constrain in an assembly: the faces behind the nearest one along the ray, then the edges near the cursor): `<` `>`, ←/↑ / →/↓ or Shift+wheel cycle, a click on the name or in the view takes the current one, Esc closes. It does not come up again under the cursor that just picked, nor over an open menu |
| Enter or Space (no active command) | repeats the last command (in Face Draft / Shell, Enter is Continue / OK) |
| БГ (bottom right) | prompts in Bulgarian |

### In an open command (Face Draft, Shell, Combine, Split)

As in Inventor's panels ([spec/0-ui.md §4.1](spec/0-ui.md)):

| Key / action | Action |
|---|---|
| a selector row in the panel | makes it active (underlined); its dot has the highlight colour in the view; `x` clears it |
| click in the view | goes to the active selector; only what it accepts is highlighted; a direction/plane moves on to the next empty selector by itself |
| click in the browser (Split) | Origin → XY / XZ / YZ, a work plane row, a sketch or Surface Bodies → surface go into the Split Tool selector; a row in Solid Bodies — into Solid |
| Split Tool active | the origin planes are shown temporarily, the one pointed at is highlighted |
| cursor in the view | label next to the mouse: what the active selector is waiting for |
| **right click** | the command's menu: **Next**, **Back**, **OK**, **Apply**, **Cancel**, **Repeat …** + the options (Draft: type, One Way / Symmetric / Asymmetric, Flip pull direction; Shell: Inside / Outside / Center, Sharp / Rounded Corners) |
| **Enter** | Continue to an empty required selector, otherwise OK (does not repeat the last command while the command is open) |
| **Ctrl+Enter** | OK |
| **Esc** | Cancel |
| Shell: the arrow in the view | dragging changes the thickness (Ctrl — finer step) |
| Shell: the name at the top (`Part > Shell1`) | a click marks it, a second click — rename |

### In an assembly (Assemble tab, [spec/3.1-assemblies.md](spec/3.1-assemblies.md))

**File → New… (Ctrl+N)** opens Create New File: tiles Part, Assembly, Drawing (sheet metal is made in a part); Assembly opens a new assembly file in a tab of its own (as Inventor's `.iam`). **P** = Place:
the assembly is saved first if it is new, then a browser like Explorer lists folders and `.3dcadcraft` files
with a shaded preview of the selected part (drag it to turn it); **Place** (or a double-click) *links* the part
file — it stays its own file, saving it updates the assembly — and occurrences are named after the file
(`bracket:1`). The part is shown see-through on the cursor; click in the view for each occurrence;
right-click → OK / Place Grounded at Origin / Rotate 90° about X, Y, Z; Esc ends. Click selects a component
(Ctrl adds), a drag moves one that is not grounded, **Free Move** moves grounded ones too, **Free Rotate**:
drag inside the green circle = free turn, on its rim = turn in the screen plane. **Delete** deletes the
selected occurrences, **Esc** ends the command or clears the selection, double-click (view or browser) opens
the component's part file in its own tab. Right-click a component: Grounded,
Visibility, Open, Properties, Copy / Paste, Delete. **V** = Free Move, **G** = Free Rotate, **J** = Joint (Type, the two origins — a face's centre, a circle's
centre, an edge's midpoint or end (white dots; **hold Shift** to keep the face under the cursor), an axis or
Origin / work geometry from the browser, shown as a red-green-blue triad — Flip, Lock
the angle / distance, Minimum / Maximum limits). **Ctrl+C / Ctrl+V**
copies components: one pasted component hangs on the cursor with the same orientation, several are pasted
beside the originals. **Assemble › Update** reads the linked part files again and solves. Every browser node
folds open and shut: *Relationships*, the assembly's *Origin*, and each component with its *Origin* (planes,
axes, centre point), its part's work features and its constraints; with Constrain open a click on such a
row is a selection (it lights up in the view under the cursor). **Use the current distance** (Constrain
panel, remembered): on, the offset is the distance the components have now; off, they snap together at 0.
**The whole assembly command set** ([spec/3.0](spec/3.0-assembly-commands.md), interface only — OK disabled): tabs
Assemble (Component: Place from Library **PFL**, Change Size **SZ**, Place Imported CAD Files **PIF**, Create **NC**, Replace
**RC** / **RA**; Relationships: Assemble **ASM** (pick on the component to move, then where it goes), Recognize Relationships **RR** (an imported assembly's Insert / Mate / Flush where its components touch, as a list with check boxes; the hovered row lit in the view; OK = one Undo step, [spec 7.7c](spec/7.7c-assembly-recognition.md)), Show **SHR** (glyphs: click selects, double click edits, right click for its commands), Show Sick **SSR**, Hide All **HAR**, Show Constraints **SHC** and Show Joints **SHJ** (on / off, also View › Visibility: every constraint's / joint's glyph and a `Fr` glyph per frame member; a selected glyph's value is typed next to it, a joint's glyph is dragged along its motion; right click: Edit, Lock, Limits, Drive, Flip, Suppress, Delete); Pattern **PCO**,
Mirror **MIC**, Copy **DPC**; Productivity: Make Layout **MKL**, Create Derived Substitutes **DSU**; Simplify
**SIM**), **Design** (Bolted Connection **BC**, Clevis / Secure / Radial Pin **PCV SCP RDP**, Insert Frame **IFR**,
Insert End Cap **FEC**, Change **FCH**, Frame Member Info **FMN**, Miter **FMI**, Notch **FNO**, Corner Joint **FCJ**,
Trim/Extend **FTE**, Lengthen/Shorten **FLS**, Reuse / Change Reuse **FRU FCR**, Remove End Treatments **FRE**, Refresh
**FRF**, Edit Frame **FED** (Insert Frame's picked lines are a list: hover lights a line, a click chooses its row for an own placement, the pencil picks it again, x removes it; Remove Overlapping Members; a member's right-click *Position ›* Anchor / Rotate 90° / Mirror / Flip / Reset; a component's *Variants* folder in the browser: double-click a variant to place it), Beam and Column Calculator **BCC**,
Shaft **SHF**, Spur / Worm / Bevel Gear **SPG WGR BVG**, Bearing **BRG**, Key **KEY**, V-Belts **VBT**, Synchronous
Belts **SBT**, Roller Chains **RCH**, Disc / Linear / Cylindrical Cam **DCM LCM YCM**, Involute / Parallel Splines
**ISP PSP**, O-Ring **ORG**, Compression / Extension / Torsion / Belleville Spring **SPC ESP TSP BSP**, the calculators Butt Weld **BTW**, Fillet Weld (Plane / Spatial) **FWP FWS**, Plug and Groove Weld **PGW**, Spot Weld **SPW** (Fasten › Welds), Cylindrical Press Fit **PFT**, Cone Joint **TCJ**, Power Screw **PSC**, Limits and Fits **LFT**, Tolerance Calculator **TOL**, Separated / Slotted Hub **SHB SLH**, Drum / Disc / Cone / Band Brake **DRB DSB TCB BNB**, Bearing Calculator **BRC**, Engineer's Handbook **EHB** (Power Transmission › Calculators; OK keeps the calculation, nothing is placed), Tolerance Analysis **TAN** (Inspect › Tolerance Analysis); every calculating generator shows a **?** beside its fields — hover for the explanation, click to put it in the **Explanations** pane — and a hover on a result gives its formula with the numbers; a generated gear, key or spring has *Edit Spur Gears... / Edit Key... / Edit Compression Spring... / Edit Extension Spring... / Edit Torsion Spring... / Edit Belleville Spring...* in its component menu), Inspect ›
Analyze Interference **INT**, Manage › Create Assembly Family **AFC**, View › Degrees of Freedom **DOF**, Environments
(Tube & Pipe **TAP**, Cable & Harness **HRN**, Dynamic Simulation **DSI**, Frame Analysis **FAN**, Stress Analysis **STA**, Studio **STU**,
Presentation **PRS**), Frame Analysis tab (Create Simulation **FCS**, Simulate **FSI**, Beam Properties **FBP**, Beam Materials **FBM**, Custom Node **FCN**, Frame Analysis Settings **FST**, Diagram **FDG**, Color Bar **FCB**, Report **FRT**, Fixed / Pinned / Floating Pinned / Custom **FFX FPN FFL FCC**, Force **FFO**, Continuous Load **FCL**, Moment / Axial / Bending **FMO FAM FBE**, Gravity **FGR**, Release **FRL**, Rigid Link **FRK**, Beam Detail **FBD**, Animate **FAT**, Finish **FFN**). Each opens its panel in Properties: selectors take a component (click it) or a face / edge of
one; the selected components fill the first selector; Enter / right-click Continue / Esc as in the other
commands. A component's right-click menu offers Replace, Pattern, Mirror, Copy and Analyze Interference with it.

The label column of Properties is wider or narrower by dragging its border. **Assemble › BOM**: the Bill of
Materials (tabs Model Data / Structured / Parts Only, Part Number Row Merge, click a header to sort, Columns for
custom Properties, **Renumber Items...** (the rows checked, or all, from a start by an increment), a typed item number or quantity (Static, **Calculate** takes it back), edit Part Number / Stock Number / Description / BOM Structure of the file's own components,
*Ref* per occurrence in Model Data, Export… to CSV). **C** = Constrain: the Place Constraint panel (Mate with Mate / Flush, Angle, Tangent with Inside / Outside,
Insert with Opposed / Aligned, Symmetry with a third selection — the plane), click selection 1 then 2 in the view (an edge within a few pixels wins over its face;
blue / violet / green under the cursor), Offset or Angle field, Show Preview, Predict Offset and Orientation;
OK (Enter) / Apply / Cancel (Esc), the same in the view's right-click menu. A constraint that conflicts is
refused. The browser's *Relationships* folder lists them (red = sick: its face or edge is gone); double-click
edits, right-click Suppress / Delete. Dragging a constrained component moves it only along its free degrees
of freedom (the grabbed point follows the cursor as far as the constraints allow; a component free to turn
turns). Constraints can have Minimum / Maximum limits (and Use Offset As Resting Position); right-click a
constraint or joint → **Drive...** animates its value (Start, End, Steps, Pause, Repetitions,
Start/End/Start; |< < || > >|), closing puts everything back. The ViewCube and the axis triad are in the
assembly view too. 🟡 waiting for a visual check.

### Sheet metal (Sheet Metal tab, [spec/5.6-sheet-metal.md](spec/5.6-sheet-metal.md))

Every sheet metal command opens a property panel like Inventor's (2026-10-26): the name (click to rename),
**Input Geometry** selector rows (the active row takes the clicks in the view: hover lights green, chosen items
blue; a single pick moves on; `x` clears a row), the command's sections, **OK / Apply / Cancel**. The result is
shown see-through orange while values change (computed in the background). Arrows drag the Flange height and
width offsets, the Hem length and the Contour Flange distance. Right-click: OK, Apply, Continue, Back, Flip,
Cancel; Enter = Continue / OK, Esc = Cancel. Double-click a sheet metal feature in the browser to edit it in
the same panel. Edges (Flange, Hem): a second click on a chosen edge switches it to the same edge on the other
face of the sheet (the flange turns to that side), Ctrl+click takes it out. Flange's **Corner** section: corner
relief shape and size and the miter gap of this flange, and **Corner Overrides** for each corner (numbered dots in
the view). **Corner Seam** (Modify): every corner is a numbered dot — click one (or its row in the panel), choose
Symmetric Gap / Overlap / Reverse Overlap, gap, percent overlap. **Cut**: Extents Thickness / Distance (a pocket)
/ Through All, or Cut Across Bend. The ribbon stays on the tab you chose (Finish Sketch returns to the tab the
sketch was opened from).

Every part has the Sheet Metal tab (after 3D Model; no separate sheet metal part type): **Face** or 3D Model › Convert › **Convert to Sheet Metal** starts one. The tab also has Start 2D Sketch, Hole, the patterns (Rectangular, Circular, Mirror) and the work features (Plane, Axis, Point, UCS). **Defaults**: **Material** (filter) and
**Rule** from the rule table (it fills the values and, on OK, the part's material), **Edit Rules File...** (opens the
table in Excel: one rule per row; save it, then **Reload**); thickness,
K-factor, bend radius and reliefs (unticked values follow the thickness). **Face**: choose the sketch with the
closed profile, Flip. **Flange**: click sheet edges (green under the cursor, blue dots when taken; again
removes), Height, Angle, Bend Radius, Bend Position, Flip. **Width Extents** of a Flange: Edge, Width (centred, or an Offset from the edge's start or from a picked
**Offset From** reference: vertex, face or work plane), Offset (Offset 1 / Offset 2) or Between (From / To);
the arrows at the flange's ends edit those values (Edge: dragging an end makes it Offset; Width: the offset and
the width), the orange lines are the preview. Choosing Height Extents **To**, Between or Cut To makes its
selector active at once. A sheet edge's right-click menu has **Flange** and **Hem** (a corner's: **Corner
Seam**), started with the selected edges. **Convert to Sheet
Metal** (Setup, or 3D Model › Convert) on a solid: click the base face (orange dot), then the edges that
become bends (blue dots; again removes), OK. Defaults has the **Corner Relief Shape** (Round, Square, Tear,
Trim to Bend). **Hem**: click sheet edges, Length, Gap, Flip. **Fold**: choose the sketch and its line (on
a face of the sheet), Angle, Bend Radius, Fold Location, Flip Side / Flip Direction. **Contour Flange**: a
sketch with an open chain of lines, Distance (width), Flip. **Cut**: a sketch with closed profiles on a face of
the sheet or on a work plane; Extents Thickness / Distance / Through All / To (click the face or work plane it
ends at) / To Next, Direction Default / Flip / Both. **Unfold** / **Refold**: the whole sheet flat and back (a Cut between them crosses bends).
**Export** (Flat Pattern panel): the flat pattern as DXF (layers OUTER, BEND_UP, BEND_DOWN; lines, arcs and circles as LINE / ARC / CIRCLE). **Flat Pattern**: the view shows the part unfolded with its bend lines (dashed centre lines: up green, down red, each with a note `k UP 90° R2`; bend zones grey) and Flat Pattern Extents Length / Width / Area in Properties (also BOM columns),
Properties its extents and bends; again goes back. **Rip** (Create): click the face, then the rip point
(an edge midpoint or vertex on one of its edges) or the start and end; Face Extents takes a bend's round face.
A converted closed shape (a tube) unfolds only after a rip. **Contour Roll** (Create): click a line of the
open profile, then the axis (a line of the same sketch); Rolled Angle, Side, Direction, Unroll Method.
**Lofted Flange** (Create): click a curve of
each profile's sketch; Die Form or Press Brake with its Facet Control. **Punch Tool** opens its whole panel (selectors take picks, every
option works in the panel) with OK disabled: the interface comes first, the geometry after the owner's check.
**Corner Round** and **Corner Chamfer** (Modify) round or cut the sheet's outside corners through the thickness, in
the folded part and the flat pattern: click corner edges, or drag a box from empty space (left to right: window,
right to left: crossing; Ctrl+box takes them out); Corner Round's *Feature* takes every corner of the clicked
face's feature; sets of corners with their own radius (Add Corner Edge Set); Corner Chamfer: One Distance,
Distance and Angle (click the edge the angle is measured from), Two Distances (one corner, Flip). **Contour
Flange**: Direction Default / Flip / Sym / Asym (Distance 2), Position Default / Flipped / Center.

Aliases (type in the view, no command open): SCV Convert, SMD Defaults, SFA Face, SCF Contour Flange, SMF Flange,
SHM Hem, SFO Fold, SBD Bend, SCR Contour Roll, SLF Lofted Flange, SRP Rip, SCT Cut, SCS Corner Seam, SRD Corner
Round, SCH Corner Chamfer, SPT Punch Tool, SUF Unfold, SRF Refold, SFP Flat Pattern, SFX Export Flat Pattern.
🟡 waiting for a visual check.

### Visual Style and Section View ([spec/0.3-view.md](spec/0.3-view.md) §3.4–3.5)

View › Appearance › **Visual Style**: Shaded (VSS), Shaded with Edges (VSE), Shaded with Hidden Edges (VSH),
Wireframe (VSW), Wireframe with Hidden Edges (VWH), Wireframe with Visible Edges Only (VWV), Monochrome (VSM).
**Section View**: Quarter (QSV), Half (SVH), Three Quarter (TQS), End (NSV) — click a planar face, a work plane or
an origin plane (a face selected before is taken), Offset, Flip Section, OK; the section stays until End Section
View. 🟡 waiting for the owner's check.

### Decisions in fields and Suppress if ([spec/0.5-parameters.md](spec/0.5-parameters.md))

`>` → **If...** in any value field, or the **if** button beside an equation in Parameters: build
`if(condition, value, other)` from lists (parameter · comparison · value, `+ and` / `+ or`, *Type the condition*),
see the result now, Insert. Typing `if(` in a field shows which argument you are in and whether the condition
holds now. Browser → feature → **Suppress if...**: the same condition rows, *Now: true — the feature is
suppressed*, OK / Cancel / Remove; the browser tooltip tells the state now. 🟡 waiting for the owner's check.

### Part commands with their panel only ([spec/2.0-part-commands.md](spec/2.0-part-commands.md))

Every Inventor part command without logic yet opens its whole panel in Properties (tabs, selectors that take
picks in the view, every option with its default); OK and Apply stay disabled. Selectors, Enter, the right-click
menu (Continue / Back / Cancel), the cursor hint and the status prompt work as in Face Draft or Combine. What is
selected before and fits the first selector fills it (rule 17). When the window is too narrow, the rarely used
ribbon panels (Surface, Plastic Part, Freeform, Primitives, Convert, Format…) collapse first into one
button each that drops the panel down, then the others from the right (Inventor's behaviour).

Sketch **Text** (**T**): click its place, then the panel (font, size, stretch, rotation); double-click a text or use Edit Text in the view's menu; its letters are profiles for Extrude, Emboss and the others.

Aliases: Emboss **RLF**, Derive **DER**, Import **IMP** (File → Open of a STEP / STL / OBJ asks Import Options first: Reference / Convert, Solids / Surfaces, Assembly / Multi-body part, a mesh's units; Enter = OK, Esc = Cancel), Simplify **SIM** (3D Model › Simplification), Recognize Features **RG** (3D Model › Create, next to Import; also the Import feature's and a body's right-click menu: the holes of an imported body as Hole / Pattern features, spec 7.7b), Repair Bodies **RB** and Find Errors **FER** (3D Model › Surface; also a body's and the Import's right-click menu: the repair environment's commands as tabs, errors listed and lit in the view, spec 7.7d), Decal **DCL**, Mark **MK**, Unwrap **UNW**,
Thicken/Offset **TO**, Delete Face **DF**, Direct **DE**, Copy Object **CPO**, Move Bodies **MB**, Bend Part **BP**,
Sketch Driven Pattern **SDP**, Stitch **STI**, Sculpt **SCU**, Patch **PAT**, Trim **TRS**, Extend **XS**, Ruled
Surface **RUS**, Replace Face **RF**, Fit Mesh Face **FMF**, Grill **GRL**, Boss **BOS**, Rest
**RST**, Snap Fit **SNF**, Rule Fillet **RUF**, Lip **LIP**, Freeform Box / Plane / Cylinder / Sphere / Torus /
Quadball / Face / Convert **FFB FFP FFY FFS FFT FFQ FFF FFC**, Zebra **ZEB**, Draft Analysis **DFA**, Curvature
**CUR**, Surface Analysis **SAN**, Section Analysis **SEA**, Extract Feature Template **XFT**, Create Part Family **CPF**, Connection **CNN**, Insert Feature Template **IFT**, Insert Object **INO**, Make Part **MKP**, Make Components **MKC**, Assembly Features **AF**, Author Frame Profile **AFP**, Customize **TCS**, Studio
**STU**, Stress Analysis **STA**, Shape Generator **SHG**, 3D Print **3DP**, BIM Content **BIM**, Center of Gravity
**GRV**, Analysis Visibility **ANV**, Shadows **SHD**, Reflections **RFL**, Ground Plane **GRP**, Ray Tracing **RTR**.
Emboss, Extend and Extract Feature Template do not start with E (E must start Extrude at once).
🟡 waiting for the owner's check.

### Drawings (Place Views / Annotate tabs, [spec/4-drawings.md](spec/4-drawings.md))

**File → New… → Drawing** (or File → New Drawing) adds a drawing to the open project and opens it: an A3
ISO sheet with a border and a title block. **BV** = Base View: the Drawing View dialog (Component, Model,
Display Options, Recovery Options); choose the part (or **Browse...** to link a part file), the style and the scale;
the preview sits on the sheet: drag it (or click where it should go), turn it with the ViewCube at its upper
right corner (faces, edges, corners, arrows, roll, drag to orbit; its arrow or a right-click opens the menu with
**Custom View Orientation**: drag anywhere to orbit, Rotate at Angle, Finish Custom View), drag a corner to
scale it (standard scales, **Ctrl** any), click the triangles on its border to add projected views (x removes);
**OK** places it (Edit View has the same cube and corners), then each click beside it places
a projected view (**PV** later; diagonal = isometric); **Esc** or right-click ends. Drag a view to move it
(projected views stay aligned), double-click to edit it, **Delete** removes it with the views projected from
it. Middle button pans, the wheel zooms at the cursor, the sheet's right-click menu has **Zoom All**, Edit
Sheet (**ES**), New Sheet (**NS**). The browser lists the sheets (click activates one) and the views under
their parents. **Annotate**: **D** = Dimension (click an edge, a circle or two points, then where the
dimension goes; above / below the points gives horizontal, beside vertical, a corner aligned), **CM** =
Center Mark, **CL** = Centerline (two circles), **T** = Text (click, type, OK / Ctrl+Enter). Esc or right-click
ends a tool (in a dimension it first drops the picks). Drag a dimension or a note to move its text, Delete
removes the selected one, double-click edits a note. A red **?** marks an annotation whose edge is gone.
**SV** = Section View (the parent; its sketch opens with the Line tool — **L** Line, **D** Dimension, Esc ends the chain / the tool / the sketch, **Enter** or right-click › Finish Sketch; then the side; a section line's right-click › Edit Section Line or a double-click on it opens its sketch again; the toolbar over the sheet has the sketch tools, Project Geometry and Delete — right-click › Floating Toolbar or Application Options › Display turns it off, then the right-click menu and the ribbon's Sketch tab (shown while the sketch is open, opened by itself without the toolbar) have the tools; **Delete** removes the selected curves; drag a point with Select), **DV** = Detail View (the
parent, centre, size — a corner for a rectangular fence —, place; Fence Shape / Cutout Shape / boundary / connection line in the options over the sheet and in Properties; drag the fence's centre grip on the parent to move it, its edge grip to size it), **AV** = Auxiliary View (a straight edge, then the place); **HN** = Hole and
Thread note (a hole's circle, then the place), **LE** = Leader Text (the arrow's tip, the text's place).
**File › Export › PDF...** (or **PDF** in the command search): the PDF Drawing Options, then the file.
**Manage › Styles Editor** in a drawing: the Style and Standard Editor of the drawing (left: Standard and the
style types, bold = in use; right: the style's settings, dimension styles on Inventor's tabs); New / Rename /
Delete at the top; every change redraws the sheet and is one Undo step.
`cargo run --example drawing_demo -- plate.3dcadcraft` builds a plate with holes and its drawing (all view
kinds and annotations) and writes `plate.pdf`.
The other drawing commands open their Inventor dialog with OK disabled (interface first,
[spec/4.7-drawing-commands.md](spec/4.7-drawing-commands.md)); a click on the sheet fills the active selector.
**BO** = Break Out (the selected view or a click on one; its sketch opens with the rectangle tool, Enter / Finish Sketch opens the dialog; click a point of another view for From Point, set Depth, OK; Depth To Hole: click any edge of a hole in any view; To Sketch: click another view, sketch one line there, Finish Sketch; right-click the view over it › Edit Break Out / Edit Break Out Sketch / Delete Break Out). Breaks and break outs are listed under their view in the browser (double-click = Edit; right-click › Suppress / Delete). **BRK** = Break (the selected view or a click on one, then the two break lines; the options float over the sheet; drag a break line or its gap to change it; right-click it › Edit Break / Delete Break). **DS** = New Sketch (the selected view's sketch, else click a view or the sheet; Enter / Finish Sketch keeps it, Cancel drops it; browser row: double-click = Edit Sketch, right-click › Visibility / Delete; right-click a view or the sheet › New Sketch / Edit Sketch<n>). **DFV** = Draft View (identifier, scale, label in its window, click on the sheet: its sketch opens). Aliases: Overlay **OV**, Draft View **DFV**, Break **BRK**, Break Out **BO**, Slice **SL**, Crop **CR**, Align
**ALH / ALV / ALP / ALB**, New Sketch **DS**, Baseline / Ordinate / Chain **BD / OD / CD** (sets **BDS / ODS /
CDS**), Arrange **AD**, Retrieve **RMA**, Chamfer / Punch / Bend Note **CN / PN / BN**, Symbols **SY**, Surface
Texture **ST**, Welding **WS**, Caterpillar **CAT**, End Fill **EF**, FCF **FCF**, Datum / Feature Identifier
**DI / FI**, Datum Targets **DTL / DTC / DTN / DTP / DTR**, Edge Symbol **EGS**, Transition **TS**, Bisector
**CB**, Centered Pattern **CP**, Automated Centerlines **ACL**, Parts List **PL**, Balloon **B**, Auto Balloon
**AB**, Table **TB**, Hole Tables **HT / HTS / HTF**, Revision Tag / Table / Cloud **RTG / RT / RC**, Edit
Layers **EL**, Update All Sheets **UAS**, Replace Model Reference **RMR**, Define Border / Title Block / Symbol
**DBR / DTB / DSS**. A sheet's Default Border row: double-click / Edit Instance... = Edit Drawing Border Parameters (spec 4.13). In a drawing sketch, Text (toolbar **A**, Sketch tab) places a single-line text with fields (`<Designer>`, `<Model: Part Number>`, `<Sheet Number>`, `<?Prompt>` through Insert Field / Prompted Entry); Select + double-click edits it, Delete removes it. Define Title Block **DTB** (or Drawing Resources › Title Blocks › Define New Title Block) opens a sheet sketch; Finish Sketch asks the name; double-click the block under Title Blocks puts it on the active sheet (prompted entries first); the sheet's block row: Edit Definition..., Edit Field Text..., Delete. Right-click on a placed dimension: Edit..., Dimension Type, Options (Arrowheads Inside, 1st / 2nd Arrowhead Inside, Hide 1st / 2nd Extension Line, Show All Extension Lines; diameter and radius: Single Dimension Line, Leader from Center), Delete. Dimension **D** (spec 4.14): after a first pick the dots show midpoints and a circle's quadrants; a click on a circle's curve means its tangency; three points an angle; right click: Dimension Type (Arc Length, Angular, Chord Length; Linear Diametric on two parallel lines), Intersection (a line is picked), Restart, Done. The sheet's Properties: Properties From (the view whose model fills the title block, border and symbols), Model Properties... . The sheet's border and title block rows: Edit Definition... (a built-in one becomes an editable copy), Replace. Insert Field also lists the model's custom properties, parameters and physical properties. A definition's menu in Drawing Resources: Copy, Rename. Insert over another border or title block asks first. Edit Property Fields: Property Type, Properties... . Define Sketched Symbol **DSS** opens a sheet sketch (select one point › right-click › Insertion Point = what the symbol is held by, Connection Point = where a leader ends); Finish Sketch asks the name. Double-click it under Sketched Symbols (or Symbols **SY**): Scale, Rotate, Leader, then a click per symbol (with Leader the arrow's tip first; right click ends). On the sheet: drag moves it, double-click or right-click › Edit Symbol... = this one, right-click › Edit Definition... = all of them, Delete removes it. Define Border **DBR** (or Borders › Define New Border / Define New Zone Border) opens a sheet sketch: select points (Point tool, then Select) › right-click › Connection Point marks where the title block attaches; Finish Sketch asks the name (Zone Border check); double-click it under Borders puts it on the active sheet (a zone border asks its parameters first). Double-click a dimension: Edit Dimension (Text, Precision and Tolerance, Inspection). Parts List **PL** /
Balloon **B** / Auto Balloon **AB** work (spec 4.4); Drawing View › Sheet Metal View › Flat Pattern and Bend Notes
**BN** work (spec 4.8); Table **TB** makes an empty table or one from a CSV file, Revision Table **RT**, Revision Tag
**RTG** and Revision Cloud **RC** work (spec 4.7 §3.5; double-click edits each); Table **TB** on a flat pattern view makes the bend table (Column Chooser, numeric / alpha
IDs, prefix, title, tags on the bend lines; double-click: the same plus Reverse Direction); double-click a parts list opens its editor (columns, cell
overrides in colour, sort / renumber, hidden and custom rows), a balloon its shape / text; drag moves either.
🟡 waiting for a visual check.

### Help, log and recovery

The **Help** menu (on the right in Quick Access): **Help** (F1), **Save Diagnostics…** (a zip for a problem report, through the program's file dialog), **Open Logs Folder** (`%APPDATA%\3dcadcraft\logs`). The program writes a log and an action journal for every session, autosaves into `%APPDATA%\3dcadcraft\recovery` (every 5 minutes and after OK, never over the user's file) and, on a crash, `crash-….txt`. If the previous session did not close cleanly, **Restore** appears at start-up: "Restore the autosaved version of …?" — **Restore** / **Open Original** / **Discard** 🟡 ([spec/0.14-diagnostics.md](spec/0.14-diagnostics.md)).

### What is remembered between launches

`settings.json` (`%APPDATA%\3dcadcraft\settings.json` on Windows, `~/.config/3dcadcraft/settings.json` on Linux) keeps the **prompt language** (`hints_bulgarian`), the **recent files** (`recent_files`, up to 10), the **layout** (`ui`: visible panels, widths, collapsed ribbon, sides, place and size of the floating windows, size of the main window) and the **Application Options** (`options`: mouse profile, wheel direction, the sketch and inference options, the labels, the thread texture, the Home view, the preview picture saved with a project — Tools → Application Options → Save: *Save preview picture*, isometric or active view, shown in the Open dialog's preview pane with the file's properties). **Cosmetic threads** (Tapped hole, Thread) are shown as a texture of light and dark helical stripes on the face, only along the thread length; Tools → Application Options → Display → *Thread texture* turns it off (🟡 waiting for a visual check). Saving is debounced (0.5 s) and atomic; a corrupt file gives a warning and default values ([spec/0.13-ui-layout.md](spec/0.13-ui-layout.md)). Keys cannot be remapped yet ⬜ (ROADMAP U2).

## 4. Glossary for migrating users

| Inventor | 3DCadCraft | Note |
|---|---|---|
| Part (`.ipt`) | **Part** document in a project | many parts in one `.3dcadcraft` |
| Assembly (`.iam`) | **Assembly** document | components are `DocRef` by UUID, not by path |
| Drawing (`.idw`/`.dwg`) | **Drawing** document (planned) | |
| Presentation (`.ipn`) | **Presentation** (planned) | |
| Project file (`.ipj`) | the **project** itself + the linked **libraries** | no separate file with search paths |
| iFeature | **Feature Template** | |
| iMate | **Connection** | |
| AutoDrop | **Smart Drop** | |
| Inventor Studio | **Render Studio** | |
| Shape Generator | **Shape Optimization** | |
| ViewCube | **View Cube** | |
| Pack and Go | **Pack** | embeds the libraries; the project becomes self-contained |
| Content Center | **Component Library** (planned, spec 6.3): folders of family files | ordinary files, can live in git |
| Vault | git with an unpacked folder + locking and revisions (planned) | |
| iProperties | the document's **Properties** | the Physical tab = Inspect → **Physical Properties** |
| Material / Appearance Browser | **Material Browser**, **Appearance Browser** (Tools → Material and Appearance) | the libraries are CSV files; the user's is in `%APPDATA%\3dcadcraft\materials` |
| Adjust / Clear (appearance) | **Adjust**, **Clear** | precedence Face > Feature > Body > Part > Material |
| Parameters (fx) | **Parameters** | expressions with units |
| iPart / iAssembly | **Part Family** / **Assembly Family** (table of variants) | |
| Model States | **configurations** | shared mechanism with part families |
| iLogic | **rules** (scripts in pure Rust, e.g. Rhai) | every action can be undone |
| Autodesk Assistant | **AI assistant through MCP** | any MCP agent can drive the program |
| Sketch constraint colors | the same meanings | green = fully constrained, blue = under-constrained |
| Derive | **Derive** / **Append** | Append = independent copy from another project |
| End of Part | **End of Part** marker | |
| Adaptivity | **adaptivity** (planned) | |

## 5. Moving existing data

1. **Models:** export **STEP AP242** from Inventor (File → Export → CAD Format) and open it in 3DCadCraft (level 7.7, planned). The geometry comes in exact but *without history*. Changes are made by direct editing (5.5) or by remodelling from the sketches.
2. **Drawings:** DXF for reference. New drawings are created associatively from the model.
3. **Standard parts:** a company library is a folder of family files (planned, see FEATURES 6.3).
4. **Templates:** title blocks and styles are recreated in Styles & Standards (4.1).
5. **Habits:** the "Inventor" mouse profile and the keys above are on by default.

## 6. Interface language

The ribbon commands are in **English, with Inventor's names** (Extrude, Revolve, Fillet), because designers know them that way and search for them that way in the documentation.

Today **only the status-bar prompts** are translated (a built-in table in `gui/i18n.rs`): the *Hints in Bulgarian* check box in Tools → Application Options → Language or the **БГ** button in the status bar; the choice is kept in `settings.json`. Menus, dialogs and error messages stay in English. A full translation of the interface through translation files (Bulgarian and others) ⬜.

## Edit Feature

A double click on a feature in the browser (or **Edit Feature** in its context menu in the browser, in Properties, or in the **suggestion bar** after a left click on a face/edge in the view) opens its dialog with its inputs; the model rolls back to it. The right click in the view has no Edit Feature. **OK** replaces the feature in place, **Cancel** / **Esc** rolls the model forward again. The preview is computed on a background thread ("Computing the preview...").

## The Extrude and Revolve panels (after Inventor 2027)

- At the top is the **breadcrumb** `Sketch1 > Extrusion1`: a click on the sketch opens it for editing (the command waits; **Finish Sketch** brings the panel back), a click on the feature returns to it, a second click (or a double click) renames it (**Enter** accepts, **Esc** cancels).
- The **...** menu on the right is Advanced Settings: **Predict Boolean Operation** (the command itself suggests Join/Cut from the profile and the direction until you choose an operation) and **Keep sketch visible on (+)**.
- Below OK and Cancel there is **+**: it creates the feature and starts a new one (the sketch stays visible). **Ctrl+Enter** = OK.
- While the panel is open, a double click on a sketch dimension edits it in place; the preview updates.
- Right click in the view: **Continue** (Revolve: to picking the axis), **OK**, **Cancel**.
- The base feature (the first body) has no operation choice; with several bodies the preview waits for the choice of Solids or New Solid.
- **3D Model → Primitives:** Box, Cylinder, Sphere, Torus — pick a plane, then click the centre and the size (for Torus: centre, centre of the section, diameter of the section); then the Extrude or Revolve panel opens.

## Presets (ready-made sets in the panels)

Below the title of the **Extrude, Revolve, Fillet, Chamfer, Shell** and **Face Draft** panels there is a **Preset** row:

- drop-down list: **No Preset** (the default values), **Last Used** (the last OK / Apply), your own sets, after a separator — the built-in ones (read-only);
- **+** saves the current values as a new set (suggests the name `<Command> 1`; **Enter** saves, **Esc** cancels);
- **...** — Save Current, Rename Current, Delete Current, **New <Command> Default** (Last Used / Use Current Preset / No Preset), **Sort** (Recently Used / Date created / Alpha-Numeric / Last modified), Show built-in presets.

An asterisk (`*Name`) means a value was changed after the set was chosen. Sets keep only the settings, never the profiles, edges or faces. They are saved for the user (`%APPDATA%\3dcadcraft\presets\<Command>.json`, on Linux `~/.config/3dcadcraft/presets`), not in the project; the feature remembers only the set's name and Edit Feature shows it again.

## Inventor's keys (`gui/inventor_keys.rs`)

Home Zoom All, End Zoom Selected, PageUp Look At, F5 / Shift+F5 Previous / Next View, Shift+F3 Zoom Window, Alt+\` Parameters,
Alt+B Rebuild All, Ctrl+F7 Validate Solid, `]` `/` `.` Work Plane / Axis / Point, Ctrl+] origin planes, Alt+] Alt+/ Alt+. work
feature visibility, `-` `=` Horizontal / Equal (not while a sketch tool takes values), Ctrl+Shift+C Circle, Ctrl+Shift+K Chamfer,
Ctrl+Shift+F Fillet, Ctrl+Shift+L Loft, Ctrl+Shift+O / R / M Circular Pattern / Rectangular Pattern / Mirror, Ctrl+Shift+E DOF,
Ctrl+H Replace, Ctrl+Alt+A Assemble, Ctrl+Shift+T Leader Text, Ctrl+Shift+N New Sheet. Tools › Customize › Import from Inventor
takes the installed Inventor's keys and aliases.

Files tab of the browser: point at or click a row for its picture, the arrows walk the rows, a double-click opens it, a drag into an assembly's view places it (a file is linked).
In a sketch: Ctrl + right click = the constraints in a column at the cursor (Shift + right click: the same column above Selection). Shift + click with Horizontal / Vertical = the other one.

Part › Manage › Variants: VAR New Variant, VTB Variants Table.

Assembly › Representations: DVR New View Representation, PRP New Positional Representation, VAR New Variant, VTB Variants Table, VPR Verify Positions.

Assembly › Motion: SOC Contact Solver, STC Contact Sets, MLK Motion, MST Motion Study, EXV Exploded View. Tab Demote, Shift+Tab Promote, Ctrl+B
Find in Browser, Ctrl+F browser search, Ctrl+= / `RU` Return (one level up) and Ctrl+- / `RTT` Return to Top while editing in place (also the Return panel at the end of every ribbon tab, the bar above the browser with the path `Top › Sub › Part` whose levels are links, and the view's right-click menu; Esc returns one level when no command, sketch or selection is left to end). Browser drag and drop: a component onto another row goes before it, onto a folder into it, onto the assembly's row to the end; a part inside a subassembly onto the assembly's row is promoted.
