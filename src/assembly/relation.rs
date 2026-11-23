//! Assembly constraints, step A2 (`docs/spec/3.1-assemblies.md` §3.2):
//! Mate (with its Flush solution), Angle and Insert between faces and
//! edges of two occurrences, referenced by persistent names in the parts
//! (rules 2 and 8), and their geometry in assembly coordinates.

use serde::{Deserialize, Serialize};

use crate::document::{AssemblyDocument, Project};
use crate::kernel::{BRep, Curve, Point3, Real, Sense, Surface, Transform3, Vector3};
use crate::part::EdgeRef;

/// What a constraint picks on an occurrence: a face or an edge of its part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum GeomRef {
    /// A face by persistent name; `hint` (part coordinates) picks the piece
    /// when a Boolean split the name and places a plane's point.
    Face {
        /// The occurrence's id.
        occurrence: u32,
        /// Occurrence ids below `occurrence` down to the part, when it lies
        /// inside a subassembly (spec 3.1a; empty: the occurrence itself).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sub: Vec<u32>,
        /// Persistent face name (`Box1:Top`).
        name: String,
        /// A point on it when it was picked (part coordinates).
        hint: [Real; 3],
    },
    /// An edge by its two faces' names.
    Edge {
        /// The occurrence's id.
        occurrence: u32,
        /// Occurrence ids below `occurrence` down to the part, when it lies
        /// inside a subassembly (spec 3.1a; empty: the occurrence itself).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sub: Vec<u32>,
        /// The edge.
        edge: EdgeRef,
    },
    /// An origin plane, axis or the centre point of a component's part;
    /// occurrence [`ASSEMBLY`] is the assembly's own origin.
    Origin {
        /// The occurrence's id, or [`ASSEMBLY`].
        occurrence: u32,
        /// Occurrence ids below `occurrence` down to the part, when it lies
        /// inside a subassembly (spec 3.1a; empty: the occurrence itself).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sub: Vec<u32>,
        /// Which one.
        item: OriginItem,
    },
    /// A work plane, axis or point of the part, by its id (`WorkPlane1`,
    /// `UCS1:XY`).
    Work {
        /// The occurrence's id.
        occurrence: u32,
        /// Occurrence ids below `occurrence` down to the part, when it lies
        /// inside a subassembly (spec 3.1a; empty: the occurrence itself).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sub: Vec<u32>,
        /// The work feature's id.
        id: String,
    },
    /// A point snapped on a planar face — its centre, the middle or an end
    /// of one of its edges, the centre of a round edge — with the face's
    /// normal: a joint origin (Inventor's joint snaps).
    FacePoint {
        /// The occurrence's id.
        occurrence: u32,
        /// Occurrence ids below `occurrence` down to the part, when it lies
        /// inside a subassembly (spec 3.1a; empty: the occurrence itself).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sub: Vec<u32>,
        /// The face's persistent name.
        face: String,
        /// A point on the face when it was picked (part coordinates).
        hint: [Real; 3],
        /// Where on it.
        at: FaceSnap,
    },
}

/// Where a [`GeomRef::FacePoint`] lies on its face.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "snap")]
pub enum FaceSnap {
    /// The face's centre.
    Center,
    /// The middle of an edge (x along the edge).
    EdgeMiddle {
        /// The edge.
        edge: EdgeRef,
    },
    /// An end of an edge (`end`: the end vertex, else the start).
    EdgeEnd {
        /// The edge.
        edge: EdgeRef,
        /// The end vertex.
        end: bool,
    },
    /// The centre of a round edge.
    CircleCenter {
        /// The edge.
        edge: EdgeRef,
    },
}

impl FaceSnap {
    /// Short name (panel, browser).
    pub fn label(&self) -> &'static str {
        match self {
            FaceSnap::Center => "centre",
            FaceSnap::EdgeMiddle { .. } => "edge midpoint",
            FaceSnap::EdgeEnd { .. } => "vertex",
            FaceSnap::CircleCenter { .. } => "circle centre",
        }
    }
}

/// The "occurrence" of the assembly's own origin geometry (never a real
/// occurrence id: those start at 1). It never moves.
pub const ASSEMBLY: u32 = 0;

/// The origin geometry of a part or of the assembly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OriginItem {
    /// The YZ plane (normal +X).
    YzPlane,
    /// The XZ plane (normal -Y).
    XzPlane,
    /// The XY plane (normal +Z).
    XyPlane,
    /// The X axis.
    XAxis,
    /// The Y axis.
    YAxis,
    /// The Z axis.
    ZAxis,
    /// The origin point.
    Center,
}

impl OriginItem {
    /// Every item, in browser order (as Inventor's Origin folder).
    pub const ALL: [OriginItem; 7] = [
        OriginItem::YzPlane,
        OriginItem::XzPlane,
        OriginItem::XyPlane,
        OriginItem::XAxis,
        OriginItem::YAxis,
        OriginItem::ZAxis,
        OriginItem::Center,
    ];

    /// Browser label.
    pub fn label(self) -> &'static str {
        match self {
            OriginItem::YzPlane => "YZ Plane",
            OriginItem::XzPlane => "XZ Plane",
            OriginItem::XyPlane => "XY Plane",
            OriginItem::XAxis => "X Axis",
            OriginItem::YAxis => "Y Axis",
            OriginItem::ZAxis => "Z Axis",
            OriginItem::Center => "Center Point",
        }
    }

    /// Its geometry (part or assembly coordinates).
    pub fn geom(self) -> Geom {
        let o = Point3::origin();
        match self {
            OriginItem::YzPlane => Geom::Plane {
                p: o,
                n: Vector3::x(),
            },
            OriginItem::XzPlane => Geom::Plane {
                p: o,
                n: -Vector3::y(),
            },
            OriginItem::XyPlane => Geom::Plane {
                p: o,
                n: Vector3::z(),
            },
            OriginItem::XAxis => Geom::Axis {
                p: o,
                d: Vector3::x(),
            },
            OriginItem::YAxis => Geom::Axis {
                p: o,
                d: Vector3::y(),
            },
            OriginItem::ZAxis => Geom::Axis {
                p: o,
                d: Vector3::z(),
            },
            OriginItem::Center => Geom::Point { p: o },
        }
    }
}

impl GeomRef {
    /// The occurrence it belongs to.
    pub fn occurrence(&self) -> u32 {
        match self {
            GeomRef::Face { occurrence, .. }
            | GeomRef::Edge { occurrence, .. }
            | GeomRef::Origin { occurrence, .. }
            | GeomRef::Work { occurrence, .. }
            | GeomRef::FacePoint { occurrence, .. } => *occurrence,
        }
    }

    /// The path below [`Self::occurrence`] to the part it lies on (empty:
    /// that occurrence's own part).
    pub fn sub(&self) -> &[u32] {
        match self {
            GeomRef::Face { sub, .. }
            | GeomRef::Edge { sub, .. }
            | GeomRef::Origin { sub, .. }
            | GeomRef::Work { sub, .. }
            | GeomRef::FacePoint { sub, .. } => sub,
        }
    }

    /// The path below the occurrence, to set.
    pub fn sub_mut(&mut self) -> &mut Vec<u32> {
        match self {
            GeomRef::Face { sub, .. }
            | GeomRef::Edge { sub, .. }
            | GeomRef::Origin { sub, .. }
            | GeomRef::Work { sub, .. }
            | GeomRef::FacePoint { sub, .. } => sub,
        }
    }

    /// The occurrence it lies on, to change (Copy / Mirror remap their
    /// relationships to the new components).
    pub fn occurrence_mut(&mut self) -> &mut u32 {
        match self {
            GeomRef::Face { occurrence, .. }
            | GeomRef::Edge { occurrence, .. }
            | GeomRef::Origin { occurrence, .. }
            | GeomRef::Work { occurrence, .. }
            | GeomRef::FacePoint { occurrence, .. } => occurrence,
        }
    }

    /// Short text for the browser and the panel (`Box1:Top`, `Box1:Top|Box1:Front`).
    pub fn label(&self) -> String {
        match self {
            GeomRef::Face { name, .. } => name.clone(),
            GeomRef::Edge { edge, .. } => format!("{} | {}", edge.faces[0], edge.faces[1]),
            GeomRef::Origin { item, .. } => item.label().to_owned(),
            GeomRef::Work { id, .. } => id.clone(),
            GeomRef::FacePoint { face, at, .. } => format!("{face} ({})", at.label()),
        }
    }
}

/// The kinds of constraint (Inventor's Place Constraint, Assembly tab).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConstraintKind {
    /// Faces face to face (normals opposed) at an offset; axes on one line;
    /// a plane and an axis: the axis in the plane.
    Mate,
    /// Mate's Flush solution: faces side by side, normals the same way.
    Flush,
    /// The angle between two faces' normals or two edges (undirected).
    Angle,
    /// A circular edge into another: axes on one line and the circles'
    /// planes mated (Opposed) or flush (Aligned) at an offset; the turn
    /// about the axis stays free.
    Insert,
    /// A round face (cylinder, sphere) touching a plane or another round
    /// face: Outside (side by side) or Inside (one in the other, `aligned`).
    Tangent,
    /// The second selection the mirror image of the first about a plane
    /// (the third selection, `Constraint::plane`).
    Symmetry,
    /// Joint: the two origins together, nothing free (`joint`).
    Rigid,
    /// Joint: one turn about the origins' z.
    Rotational,
    /// Joint: one slide along z.
    Slider,
    /// Joint: a turn about and a slide along z.
    Cylindrical,
    /// Joint: moves in the plane of the first origin, turns about z.
    Planar,
    /// Joint: the origins' points together, every turn free.
    Ball,
}

impl ConstraintKind {
    /// English name (browser, names `Mate:1`).
    pub fn label(self) -> &'static str {
        match self {
            ConstraintKind::Mate => "Mate",
            ConstraintKind::Flush => "Flush",
            ConstraintKind::Angle => "Angle",
            ConstraintKind::Insert => "Insert",
            ConstraintKind::Tangent => "Tangent",
            ConstraintKind::Symmetry => "Symmetry",
            ConstraintKind::Rigid => "Rigid",
            ConstraintKind::Rotational => "Rotational",
            ConstraintKind::Slider => "Slider",
            ConstraintKind::Cylindrical => "Cylindrical",
            ConstraintKind::Planar => "Planar",
            ConstraintKind::Ball => "Ball",
        }
    }
}

/// One assembly constraint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Constraint {
    /// Stable id inside the assembly (never reused).
    pub id: u32,
    /// Display name (`Mate:1`).
    pub name: String,
    /// What it holds.
    pub kind: ConstraintKind,
    /// First selection (its component defines the positive offset side).
    pub a: GeomRef,
    /// Second selection.
    pub b: GeomRef,
    /// Offset (mm) or angle (radians).
    pub value: Real,
    /// The value's equation when it names parameters or units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expr: Option<String>,
    /// Insert: Aligned (planes flush) instead of Opposed (mated).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub aligned: bool,
    /// Suppressed: kept, but not solved.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suppressed: bool,
    /// Joints: the value (angle / distance) is held; otherwise it is free
    /// between the limits. Constraints always hold their value.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Joints: the smallest value the motion may reach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<Real>,
    /// Joints: the largest value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<Real>,
    /// Constraints with limits: the offset is where the component rests
    /// (it springs back there after a drag); off, it stays where it was
    /// dropped between the limits (Inventor's Use Offset As Resting
    /// Position).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resting: bool,
    /// Symmetry: the plane the two selections mirror about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<GeomRef>,
}

/// Is this a Mate / Flush of two axes (holes, shafts, circles, axes)?
pub fn is_axis_mate(kind: ConstraintKind, a: &Geom, b: &Geom) -> bool {
    matches!(kind, ConstraintKind::Mate | ConstraintKind::Flush)
        && a.is_axis_like()
        && b.is_axis_like()
}

/// What `g`, the geometry of `r`, is to a relationship of `kind`: a point snapped on
/// a face reads as a frame for joints, and as the point itself in a Mate or Flush
/// (vertex to vertex, to an edge, to a plane).
pub fn for_kind(kind: ConstraintKind, r: &GeomRef, g: Geom) -> Geom {
    match (kind, r, g) {
        (
            ConstraintKind::Mate | ConstraintKind::Flush,
            GeomRef::FacePoint { .. },
            Geom::Frame { p, .. },
        ) => Geom::Point { p },
        (_, _, g) => g,
    }
}

/// Where the solver cannot start: normals that a relationship wants opposed
/// point the same way (or the other way round). The residual is at its largest
/// there and has no slope, so no step turns the part. Gives a point of the
/// plane and the normal; the solver turns a component half round first.
pub fn wrong_side(c: &Constraint, a: &Geom, b: &Geom) -> Option<(Point3, Vector3)> {
    use ConstraintKind::*;
    let (pa, na, nb) = match (c.kind, a, b) {
        (Mate | Flush, Geom::Plane { p, n }, Geom::Plane { n: m, .. }) => (*p, *n, *m),
        (Insert, Geom::Circle { c: q, n, .. }, Geom::Circle { n: m, .. }) => (*q, *n, *m),
        (
            Rigid | Rotational | Slider | Cylindrical | Planar,
            Geom::Frame { p, z, .. },
            Geom::Frame { z: m, .. },
        ) => (*p, *z, *m),
        _ => return None,
    };
    let opposed = match c.kind {
        Flush => false,
        Mate => true,
        _ => !c.aligned,
    };
    let s = if opposed { 1.0 } else { -1.0 };
    ((na + nb * s).norm() > 1.9).then_some((pa, na))
}

impl Constraint {
    /// Whether its value is held now: always without limits; with limits
    /// only when the solver locked it at a limit (or at rest).
    pub fn holds_value(&self) -> bool {
        self.locked || (!self.kind.is_joint() && self.min.is_none() && self.max.is_none())
    }
}

impl Constraint {
    /// A relationship of `kind` between `a` and `b` at value 0 (no limits,
    /// not suppressed; the assembly gives it its id and name).
    pub fn new(kind: ConstraintKind, a: GeomRef, b: GeomRef) -> Self {
        Self {
            id: 0,
            name: String::new(),
            kind,
            a,
            b,
            value: 0.0,
            expr: None,
            aligned: false,
            suppressed: false,
            locked: false,
            min: None,
            max: None,
            resting: false,
            plane: None,
        }
    }

    /// Whether it uses occurrence `id`.
    pub fn uses(&self, id: u32) -> bool {
        self.a.occurrence() == id
            || self.b.occurrence() == id
            || self.plane.as_ref().is_some_and(|p| p.occurrence() == id)
    }
}

impl AssemblyDocument {
    /// The next free constraint name `Kind:k`.
    pub fn next_constraint_name(&self, kind: ConstraintKind) -> String {
        let base = kind.label();
        let k = self
            .constraints
            .iter()
            .filter_map(|c| {
                c.name
                    .strip_prefix(base)?
                    .strip_prefix(':')?
                    .parse::<u32>()
                    .ok()
            })
            .max()
            .unwrap_or(0);
        format!("{base}:{}", k + 1)
    }

    /// Adds `c` with a new id and name; returns the id.
    pub fn add_constraint(&mut self, mut c: Constraint) -> u32 {
        c.id = self.constraints.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        c.name = self.next_constraint_name(c.kind);
        let id = c.id;
        self.constraints.push(c);
        id
    }

    /// The constraint with id `id`.
    pub fn constraint(&self, id: u32) -> Option<&Constraint> {
        self.constraints.iter().find(|c| c.id == id)
    }

    /// The constraint with id `id`, to change.
    pub fn constraint_mut(&mut self, id: u32) -> Option<&mut Constraint> {
        self.constraints.iter_mut().find(|c| c.id == id)
    }
}

/// Picked geometry in part (or, moved, assembly) coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Geom {
    /// A plane: a point and the outward normal (away from the material).
    Plane {
        /// A point on it (the pick's point projected).
        p: Point3,
        /// Unit outward normal.
        n: Vector3,
    },
    /// A line or an axis (straight edge, cylinder or cone axis).
    Axis {
        /// A point on it.
        p: Point3,
        /// Unit direction.
        d: Vector3,
    },
    /// A circle: centre, the normal of the face it bounds (outward) and the
    /// radius. Its axis is the line through `c` along `n`.
    Circle {
        /// Centre.
        c: Point3,
        /// Unit normal (outward of its planar face when it has one).
        n: Vector3,
        /// Radius.
        r: Real,
    },
    /// A point (an origin's centre, a work point).
    Point {
        /// Where.
        p: Point3,
    },
    /// A cylinder: its axis and radius.
    Cylinder {
        /// A point on the axis.
        p: Point3,
        /// Unit axis.
        d: Vector3,
        /// Radius.
        r: Real,
    },
    /// A sphere.
    Sphere {
        /// Centre.
        c: Point3,
        /// Radius.
        r: Real,
    },
    /// A joint origin (`joint::frame_of`).
    Frame {
        /// Origin.
        p: Point3,
        /// Unit z.
        z: Vector3,
        /// Unit x.
        x: Vector3,
    },
}

impl Geom {
    /// Moved by `t` (part → assembly coordinates).
    pub fn moved(self, t: &Transform3) -> Geom {
        match self {
            Geom::Plane { p, n } => Geom::Plane { p: t * p, n: t * n },
            Geom::Axis { p, d } => Geom::Axis { p: t * p, d: t * d },
            Geom::Circle { c, n, r } => Geom::Circle {
                c: t * c,
                n: t * n,
                r,
            },
            Geom::Point { p } => Geom::Point { p: t * p },
            Geom::Cylinder { p, d, r } => Geom::Cylinder {
                p: t * p,
                d: t * d,
                r,
            },
            Geom::Sphere { c, r } => Geom::Sphere { c: t * c, r },
            Geom::Frame { p, z, x } => Geom::Frame {
                p: t * p,
                z: t * z,
                x: t * x,
            },
        }
    }

    /// As a joint origin (in the same coordinates).
    pub fn as_frame(&self) -> Geom {
        let f = super::joint::frame_of(self);
        Geom::Frame {
            p: f.p,
            z: f.z,
            x: f.x,
        }
    }

    /// The direction for an angle: a plane's normal, an axis, a circle's
    /// normal.
    pub fn direction(&self) -> Vector3 {
        match *self {
            Geom::Plane { n, .. } | Geom::Circle { n, .. } => n,
            Geom::Axis { d, .. } => d,
            Geom::Point { .. } | Geom::Sphere { .. } => Vector3::zeros(),
            Geom::Cylinder { d, .. } => d,
            Geom::Frame { z, .. } => z,
        }
    }

    /// The line of an axis or a circle (point, direction).
    pub fn line(&self) -> Option<(Point3, Vector3)> {
        match *self {
            Geom::Axis { p, d } => Some((p, d)),
            Geom::Circle { c, n, .. } => Some((c, n)),
            Geom::Frame { p, z, .. } => Some((p, z)),
            Geom::Cylinder { p, d, .. } => Some((p, d)),
            Geom::Plane { .. } | Geom::Point { .. } | Geom::Sphere { .. } => None,
        }
    }

    /// An axis of something round or straight: a Mate of two of these leaves a
    /// turn about them, so its value is an angle, never a distance.
    pub fn is_axis_like(&self) -> bool {
        matches!(
            self,
            Geom::Axis { .. } | Geom::Circle { .. } | Geom::Cylinder { .. } | Geom::Frame { .. }
        )
    }

    /// The point of a point, or a circle's centre.
    pub fn point(&self) -> Option<Point3> {
        match *self {
            Geom::Point { p } => Some(p),
            Geom::Circle { c, .. } | Geom::Sphere { c, .. } => Some(c),
            _ => None,
        }
    }
}

/// The outward normal of a planar face.
fn face_normal(body: &BRep, f: crate::kernel::FaceId) -> Option<(Point3, Vector3)> {
    let face = body.face(f)?;
    let Some(Surface::Plane(pl)) = body.surface(face.surface) else {
        return None;
    };
    let n = pl.normal.into_inner();
    Some((
        pl.origin,
        match face.sense {
            Sense::Same => n,
            Sense::Reversed => -n,
        },
    ))
}

/// A joint origin on a planar face: the snapped point, the face's outward
/// normal, x along the snapped edge (else square to the normal).
fn face_point(
    body: &BRep,
    occurrence: u32,
    face: &str,
    hint: [Real; 3],
    at: &FaceSnap,
) -> Result<Geom, String> {
    let plane = resolve_local(
        body,
        &GeomRef::Face {
            sub: Vec::new(),
            occurrence,
            name: face.to_owned(),
            hint,
        },
    )?;
    let Geom::Plane { p: centre, n } = plane else {
        return Err(format!("the face {face} is not planar"));
    };
    let edge_pts = |e: &EdgeRef| -> Result<Vec<Point3>, String> {
        let id = crate::part::draft::edge_of(body, e).ok_or_else(|| {
            format!(
                "the edge between {} and {} no longer exists",
                e.faces[0], e.faces[1]
            )
        })?;
        body.sample_edge(id, &crate::kernel::TessellationOptions::default())
            .map_err(|x| x.to_string())
    };
    let along = |pts: &[Point3]| -> Option<Vector3> {
        let (a, b) = (pts.first()?, pts.last()?);
        let d = b - a;
        let d = d - n * n.dot(&d);
        d.try_normalize(1e-9)
    };
    let (p, x) = match at {
        FaceSnap::Center => (centre, None),
        FaceSnap::EdgeMiddle { edge } => {
            let pts = edge_pts(edge)?;
            let mid = crate::part::select::polyline_middle(&pts).unwrap_or(centre);
            (mid, along(&pts))
        }
        FaceSnap::EdgeEnd { edge, end } => {
            let pts = edge_pts(edge)?;
            let v = if *end { pts.last() } else { pts.first() };
            (v.copied().unwrap_or(centre), along(&pts))
        }
        FaceSnap::CircleCenter { edge } => match resolve_local(
            body,
            &GeomRef::Edge {
                sub: Vec::new(),
                occurrence,
                edge: edge.clone(),
            },
        )? {
            Geom::Circle { c, .. } => (c, None),
            _ => return Err("the edge is not round".into()),
        },
    };
    let x = x.unwrap_or_else(|| super::joint::frame_of(&Geom::Plane { p, n }).x);
    Ok(Geom::Frame { p, z: n, x })
}

/// The area-weighted centre of face `f`'s triangles.
fn face_centre(body: &BRep, f: crate::kernel::FaceId) -> Option<Point3> {
    let mesh = body
        .face_mesh(f, &crate::kernel::TessellationOptions::default())
        .ok()?;
    let (mut sum, mut area) = (Vector3::zeros(), 0.0);
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
        let w = (b - a).cross(&(c - a)).norm() / 2.0;
        sum += (a.coords + b.coords + c.coords) / 3.0 * w;
        area += w;
    }
    (area > 1e-12).then(|| Point3::from(sum / area))
}

/// The geometry `r` names in `part` (part coordinates): its faces and
/// edges, origin and work features.
pub fn resolve_in(part: &crate::part::PartDocument, r: &GeomRef) -> Result<Geom, String> {
    match r {
        GeomRef::Origin { item, .. } => Ok(item.geom()),
        GeomRef::Work { id, .. } => {
            let w = &part.work;
            if let Some(pl) = w.planes.get(id) {
                Ok(Geom::Plane {
                    p: pl.origin,
                    n: pl.normal.into_inner(),
                })
            } else if let Some((p, d)) = w.axes.get(id) {
                Ok(Geom::Axis { p: *p, d: *d })
            } else if let Some(p) = w.points.get(id) {
                Ok(Geom::Point { p: *p })
            } else {
                Err(format!("the work feature {id} no longer exists"))
            }
        }
        _ => resolve_local(&part.body, r),
    }
}

/// The points of edge `r` of `part` from its start to its end (part
/// coordinates), for a pattern along a path; other references are refused.
pub fn path_in(part: &crate::part::PartDocument, r: &GeomRef) -> Result<Vec<Point3>, String> {
    let GeomRef::Edge { edge, .. } = r else {
        return Err("the path must be an edge".into());
    };
    let body = &part.body;
    let e = crate::part::draft::edge_of(body, edge).ok_or_else(|| {
        format!(
            "the edge between {} and {} no longer exists",
            edge.faces[0], edge.faces[1]
        )
    })?;
    body.sample_edge(e, &crate::kernel::TessellationOptions::default())
        .map_err(|e| e.to_string())
}

/// The geometry `r` names in `body` (part coordinates; faces and edges).
pub fn resolve_local(body: &BRep, r: &GeomRef) -> Result<Geom, String> {
    match r {
        GeomRef::Origin { item, .. } => Ok(item.geom()),
        GeomRef::Work { id, .. } => Err(format!("the work feature {id} needs its part")),
        GeomRef::FacePoint {
            sub: _,
            occurrence,
            face,
            hint,
            at,
        } => face_point(body, *occurrence, face, *hint, at),
        GeomRef::Face { name, hint, .. } => {
            let hint = Point3::from(*hint);
            // The piece of that name nearest the pick.
            let f = body
                .faces()
                .filter(|(_, f)| f.name.as_deref() == Some(name.as_str()))
                .map(|(id, f)| {
                    let d = f.mesh.as_ref().map_or(0.0, |m| {
                        m.positions
                            .iter()
                            .map(|p| (p - hint).norm())
                            .fold(Real::INFINITY, Real::min)
                    });
                    (id, d)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(id, _)| id)
                .ok_or_else(|| format!("the face {name} no longer exists"))?;
            let face = body.face(f).ok_or("the face no longer exists")?;
            let exact = face.facet_of.unwrap_or(face.surface);
            match body.surface(exact) {
                Some(Surface::Plane(_)) => {
                    let (o, n) = face_normal(body, f).ok_or("the face is not planar")?;
                    // The piece's centre (a joint origin snaps there; any
                    // point of the plane does for the constraints).
                    let at = face_centre(body, f).unwrap_or(hint);
                    let p = at - n * (at - o).dot(&n);
                    Ok(Geom::Plane { p, n })
                }
                Some(Surface::Cylinder(c)) => Ok(Geom::Cylinder {
                    p: c.origin,
                    d: c.axis.into_inner(),
                    r: c.radius,
                }),
                Some(Surface::Sphere(s)) => Ok(Geom::Sphere {
                    c: s.center,
                    r: s.radius,
                }),
                Some(Surface::Cone(c)) => Ok(Geom::Axis {
                    p: c.origin,
                    d: c.axis.into_inner(),
                }),
                _ => Err(format!("the face {name} is neither planar nor round")),
            }
        }
        GeomRef::Edge { edge, .. } => {
            let e = crate::part::draft::edge_of(body, edge).ok_or_else(|| {
                format!(
                    "the edge between {} and {} no longer exists",
                    edge.faces[0], edge.faces[1]
                )
            })?;
            let x = body.edge(e).ok_or("the edge no longer exists")?;
            match body.curve(x.curve) {
                Some(Curve::Line(l)) => Ok(Geom::Axis {
                    p: l.origin,
                    d: l.direction.into_inner(),
                }),
                Some(Curve::Circle(c)) => {
                    // The normal of the planar face it bounds, outwards
                    // (a hole's rim: out of the hole).
                    let n = body
                        .edge_faces(e)
                        .iter()
                        .find_map(|&f| face_normal(body, f))
                        .map_or(c.normal.into_inner(), |(_, n)| n);
                    Ok(Geom::Circle {
                        c: c.center,
                        n,
                        r: c.radius,
                    })
                }
                _ => Err("the edge is neither straight nor circular".into()),
            }
        }
    }
}

/// The local geometry of `r` in the assembly `asm` of `project`, in its
/// place there; parts of the same project only: [`resolve_with`] reaches
/// linked files).
pub fn resolve(project: &Project, asm: &AssemblyDocument, r: &GeomRef) -> Result<Geom, String> {
    resolve_with(project, &super::tree::Linked::new(), asm, r)
}

/// [`resolve`] with the projects of linked files (their parts and
/// subassemblies).
pub fn resolve_with(
    project: &Project,
    linked: &super::tree::Linked,
    asm: &AssemblyDocument,
    r: &GeomRef,
) -> Result<Geom, String> {
    let n = super::tree::nested(project, linked, asm, r.occurrence(), r.sub())?;
    let part = super::tree::part_of(project, linked, n.component)
        .ok_or_else(|| format!("{} shows no part", n.name))?;
    let g = resolve_in(part, r).map_err(|e| format!("{}: {e}", n.name))?;
    Ok(if r.sub().is_empty() {
        g
    } else {
        g.moved(&n.at)
    })
}

/// The residuals of constraint `c` for its two world geometries: zero when
/// it holds (some are dependent: `nA + nB` has rank 2).
pub fn residuals(c: &Constraint, a: &Geom, b: &Geom, out: &mut Vec<Real>) -> Result<(), String> {
    use ConstraintKind::*;
    if c.kind.is_joint() {
        let fa = super::joint::frame_of(a);
        let fb = super::joint::frame_of(b);
        super::joint::residuals(c, &fa, &fb, out);
        return Ok(());
    }
    let d = c.value;
    // With limits the value is free between them (the solver holds it at a
    // limit it passes).
    let hold = c.holds_value();
    let vec3 = |out: &mut Vec<Real>, v: Vector3| out.extend([v.x, v.y, v.z]);
    // The offset of point `q` from the line (p, u), as a vector.
    let off_line = |p: Point3, u: Vector3, q: Point3| {
        let w = q - p;
        w - u * u.dot(&w)
    };
    match (c.kind, a, b) {
        (Mate | Flush, Geom::Plane { p: pa, n: na }, Geom::Plane { p: pb, n: nb }) => {
            let s = if c.kind == Mate { 1.0 } else { -1.0 };
            vec3(out, na + nb * s);
            if hold {
                out.push(na.dot(&(pb - pa)) - d);
            }
        }
        (Mate | Flush, Geom::Plane { p, n }, other)
        | (Mate | Flush, other, Geom::Plane { p, n }) => {
            match *other {
                // A circle's centre or a point on the plane (at the offset).
                Geom::Circle { c: q, .. } | Geom::Point { p: q } => {
                    if hold {
                        out.push(n.dot(&(q - p)) - d)
                    }
                }
                // The axis in the plane (at the offset).
                Geom::Axis { p: q, d: u } => {
                    out.push(n.dot(&u));
                    if hold {
                        out.push(n.dot(&(q - p)) - d);
                    }
                }
                // A cylinder's axis in the plane, a sphere's centre on it.
                Geom::Cylinder { p: q, d: u, .. } => {
                    out.push(n.dot(&u));
                    if hold {
                        out.push(n.dot(&(q - p)) - d);
                    }
                }
                Geom::Sphere { c: q, .. } => {
                    if hold {
                        out.push(n.dot(&(q - p)) - d)
                    }
                }
                Geom::Plane { .. } => return Err("two planes".into()),
                Geom::Frame { .. } => return Err("a joint origin".into()),
            }
        }
        (Mate | Flush, Geom::Point { p: q }, other)
        | (Mate | Flush, other, Geom::Point { p: q }) => {
            match other {
                // Two points together.
                Geom::Point { p: r } => vec3(out, q - r),
                // A point on an axis (a circle's axis).
                _ => {
                    let (pa, ua) = other.line().ok_or("not an axis")?;
                    vec3(out, off_line(pa, ua, *q));
                }
            }
        }
        (Mate | Flush, x, y) => {
            // Two axes (or circles' axes) on one line.
            let (pa, ua) = x.line().ok_or("not an axis")?;
            let (pb, ub) = y.line().ok_or("not an axis")?;
            vec3(out, ua.cross(&ub));
            vec3(out, off_line(pa, ua, pb));
            // Lock Rotation: the turn about the axis held at the value.
            if c.locked
                && let (Geom::Frame { z, x: xa, .. }, Geom::Frame { x: xb, .. }) = (x, y)
            {
                let ya = z.cross(xa);
                out.push(xb.dot(xa) - d.cos());
                out.push(xb.dot(&ya) - d.sin());
            }
        }
        (Angle, x, y) => {
            if hold {
                let (ua, ub) = (x.direction(), y.direction());
                if d.sin().abs() < 1e-12 {
                    // 0 or 180 degrees: the directions equal / opposed, in
                    // first-order form (`cos θ − cos d` has a double root
                    // there and the solver stalled ~1e-4 rad short).
                    vec3(out, ua - ub * d.cos().signum());
                } else {
                    // The angle itself: its slope stays 1 near the ends,
                    // where the cosine's flattens.
                    out.push(ua.cross(&ub).norm().atan2(ua.dot(&ub)) - d);
                }
            }
        }
        (Insert, Geom::Circle { c: ca, n: na, .. }, Geom::Circle { c: cb, n: nb, .. }) => {
            let s = if c.aligned { -1.0 } else { 1.0 };
            vec3(out, na + nb * s);
            if hold {
                vec3(out, (cb - ca) - na * d);
            } else {
                vec3(out, off_line(*ca, *na, *cb));
            }
        }
        (Insert, _, _) => return Err("Insert needs two circular edges".into()),
        (Tangent, x, y) => tangent(c, x, y, hold, out)?,
        // Needs the plane: `residuals_sym`.
        (Symmetry, _, _) => return Err("Symmetry needs its plane".into()),
        // Joints returned above.
        (Rigid | Rotational | Slider | Cylindrical | Planar | Ball, _, _) => {}
    }
    Ok(())
}

/// The value a constraint or joint has as the components stand (world
/// geometry): an offset, an angle, a joint's turn or slide; `None` where
/// it has none.
pub fn measure(c: &Constraint, a: &Geom, b: &Geom) -> Option<Real> {
    use ConstraintKind::*;
    if c.kind.is_joint() {
        let fa = super::joint::frame_of(a);
        let fb = super::joint::frame_of(b);
        return super::joint::measure(c, &fa, &fb);
    }
    match (c.kind, a, b) {
        (Mate | Flush, Geom::Plane { p: pa, n: na }, Geom::Plane { p: pb, .. }) => {
            Some(na.dot(&(pb - pa)))
        }
        // Axes on one line: the turn about them.
        (Mate | Flush, Geom::Frame { z, x: xa, .. }, Geom::Frame { x: xb, .. }) => {
            let ya = z.cross(xa);
            Some(xb.dot(&ya).atan2(xb.dot(xa)))
        }
        (
            Mate | Flush,
            Geom::Plane { p, n },
            Geom::Circle { c: q, .. } | Geom::Axis { p: q, .. } | Geom::Point { p: q },
        )
        | (
            Mate | Flush,
            Geom::Circle { c: q, .. } | Geom::Axis { p: q, .. } | Geom::Point { p: q },
            Geom::Plane { p, n },
        ) => Some(n.dot(&(q - p))),
        (Angle, x, y) => Some(x.direction().dot(&y.direction()).clamp(-1.0, 1.0).acos()),
        (Insert, Geom::Circle { c: ca, n: na, .. }, Geom::Circle { c: cb, .. }) => {
            Some(na.dot(&(cb - ca)))
        }
        (Tangent, _, _) => {
            // The offset is the residual's gap with the value 0.
            let mut probe = c.clone();
            probe.value = 0.0;
            probe.locked = true;
            let mut r = Vec::new();
            tangent(&probe, a, b, true, &mut r).ok()?;
            r.last().copied()
        }
        _ => None,
    }
}

/// What the current positions say for a new constraint between `a` and `b`
/// (Predict Offset and Orientation): Mate or Flush from the normals, and
/// the offset or angle as it is now.
pub fn predict(kind: ConstraintKind, a: &Geom, b: &Geom) -> (ConstraintKind, Real) {
    use ConstraintKind::*;
    match (kind, a, b) {
        (Mate | Flush, Geom::Plane { p: pa, n: na }, Geom::Plane { p: pb, n: nb }) => {
            let kind = if na.dot(nb) > 0.0 { Flush } else { Mate };
            (kind, na.dot(&(pb - pa)))
        }
        (
            Mate | Flush,
            Geom::Plane { p, n },
            Geom::Circle { c: q, .. } | Geom::Axis { p: q, .. } | Geom::Point { p: q },
        )
        | (
            Mate | Flush,
            Geom::Circle { c: q, .. } | Geom::Axis { p: q, .. } | Geom::Point { p: q },
            Geom::Plane { p, n },
        ) => (Mate, n.dot(&(q - p))),
        (Angle, x, y) => (
            Angle,
            x.direction().dot(&y.direction()).clamp(-1.0, 1.0).acos(),
        ),
        (Insert, Geom::Circle { c: ca, n: na, .. }, Geom::Circle { c: cb, .. }) => {
            (Insert, na.dot(&(cb - ca)))
        }
        (k, _, _) => (k, 0.0),
    }
}

/// What Assemble makes of a first selection (Inventor lists only the types that
/// fit): a circular edge is an Insert, anything else a Mate.
pub fn assemble_kind(first: &Geom) -> ConstraintKind {
    match first {
        Geom::Circle { .. } => ConstraintKind::Insert,
        _ => ConstraintKind::Mate,
    }
}

/// Which geometry each kind takes, for the panel's message.
pub fn accepts(kind: ConstraintKind, g: &Geom) -> bool {
    match kind {
        ConstraintKind::Mate | ConstraintKind::Flush => true,
        ConstraintKind::Angle => !matches!(g, Geom::Circle { .. } | Geom::Point { .. }),
        ConstraintKind::Insert => matches!(g, Geom::Circle { .. }),
        ConstraintKind::Tangent => matches!(
            g,
            Geom::Plane { .. } | Geom::Cylinder { .. } | Geom::Sphere { .. }
        ),
        _ => true,
    }
}

/// Tangent: a round face touching a plane or another round face, at the
/// offset; Outside (side by side) unless `aligned` (Inside).
fn tangent(
    c: &Constraint,
    a: &Geom,
    b: &Geom,
    hold: bool,
    out: &mut Vec<Real>,
) -> Result<(), String> {
    let inside = c.aligned;
    let gap = |x: Real| if hold { out_push(x - c.value) } else { None };
    let vec3 = |out: &mut Vec<Real>, v: Vector3| out.extend([v.x, v.y, v.z]);
    let off_line = |p: Point3, u: Vector3, q: Point3| {
        let w = q - p;
        w - u * u.dot(&w)
    };
    match (a, b) {
        (Geom::Plane { p, n }, round) | (round, Geom::Plane { p, n }) => {
            let s = if inside { -1.0 } else { 1.0 };
            match *round {
                Geom::Cylinder { p: q, d, r } => {
                    out.push(n.dot(&d));
                    if let Some(x) = gap(n.dot(&(q - p)) - s * r) {
                        out.push(x);
                    }
                }
                Geom::Sphere { c: q, r } => {
                    if let Some(x) = gap(n.dot(&(q - p)) - s * r) {
                        out.push(x);
                    }
                }
                _ => return Err("Tangent needs a cylinder or a sphere with the plane".into()),
            }
        }
        (
            Geom::Cylinder {
                p: pa,
                d: da,
                r: ra,
            },
            Geom::Cylinder {
                p: pb,
                d: db,
                r: rb,
            },
        ) => {
            vec3(out, da.cross(db));
            let want = if inside { (ra - rb).abs() } else { ra + rb };
            if let Some(x) = gap(off_line(*pa, *da, *pb).norm() - want) {
                out.push(x);
            }
        }
        (Geom::Sphere { c: ca, r: ra }, Geom::Sphere { c: cb, r: rb }) => {
            let want = if inside { (ra - rb).abs() } else { ra + rb };
            if let Some(x) = gap((cb - ca).norm() - want) {
                out.push(x);
            }
        }
        (Geom::Cylinder { p, d, r: ra }, Geom::Sphere { c, r: rb })
        | (Geom::Sphere { c, r: rb }, Geom::Cylinder { p, d, r: ra }) => {
            let want = if inside { (ra - rb).abs() } else { ra + rb };
            if let Some(x) = gap(off_line(*p, *d, *c).norm() - want) {
                out.push(x);
            }
        }
        _ => return Err("Tangent needs round faces (cylinders, spheres) or a plane".into()),
    }
    Ok(())
}

fn out_push(x: Real) -> Option<Real> {
    Some(x)
}

/// Symmetry: `b` the mirror image of `a` about the plane `s` (world
/// geometry).
pub fn residuals_sym(
    c: &Constraint,
    a: &Geom,
    b: &Geom,
    s: &Geom,
    out: &mut Vec<Real>,
) -> Result<(), String> {
    if c.kind != ConstraintKind::Symmetry {
        return residuals(c, a, b, out);
    }
    let Geom::Plane { p: ps, n: ns } = *s else {
        return Err("the symmetry plane must be a plane".into());
    };
    let mp = |q: Point3| q - ns * (2.0 * ns.dot(&(q - ps)));
    let mv = |v: Vector3| v - ns * (2.0 * ns.dot(&v));
    let vec3 = |out: &mut Vec<Real>, v: Vector3| out.extend([v.x, v.y, v.z]);
    let off_line = |p: Point3, u: Vector3, q: Point3| {
        let w = q - p;
        w - u * u.dot(&w)
    };
    match (a, b) {
        (Geom::Plane { p: pa, n: na }, Geom::Plane { p: pb, n: nb }) => {
            let (m, n) = (mp(*pa), mv(*na));
            vec3(out, nb - n);
            out.push(n.dot(&(pb - m)));
        }
        (x, y) if x.line().is_some() && y.line().is_some() => {
            let (pa, da) = x.line().ok_or("not an axis")?;
            let (pb, db) = y.line().ok_or("not an axis")?;
            let (m, u) = (mp(pa), mv(da));
            vec3(out, db.cross(&u));
            vec3(out, off_line(m, u, pb));
        }
        (x, y) if x.point().is_some() && y.point().is_some() => {
            let (pa, pb) = (x.point().ok_or("no point")?, y.point().ok_or("no point")?);
            vec3(out, pb - mp(pa));
        }
        _ => return Err("Symmetry needs two planes, two axes or two points".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::{HoleCenter, HoleFeature, HoleSpec, PartDocument, Termination};

    /// A real part: the box's top is a plane facing up at z = 20; the rim of
    /// a through hole on it is a circle whose normal points out of the hole.
    #[test]
    fn faces_and_rims_of_a_part() {
        let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
        let (k, ids) = p
            .create_hole_sketch("Box1:Top", &[Point3::new(20.0, 15.0, 20.0)])
            .unwrap();
        let mut s = HoleSpec::simple(6.0, 10.0);
        s.termination = Termination::ThroughAll;
        let mut def = HoleFeature::new(s);
        def.sketch = p.sketches[k].id.clone();
        def.centers = ids.into_iter().map(HoleCenter::Point).collect();
        p.add_hole(def).unwrap();
        let top = GeomRef::Face {
            sub: Vec::new(),
            occurrence: 1,
            name: "Box1:Top".into(),
            hint: [5.0, 5.0, 20.0],
        };
        let Geom::Plane { p: q, n } = resolve_local(&p.body, &top).unwrap() else {
            panic!("not a plane");
        };
        assert!((n - Vector3::z()).norm() < 1e-9 && (q.z - 20.0).abs() < 1e-9);
        let bottom = GeomRef::Face {
            sub: Vec::new(),
            occurrence: 1,
            name: "Box1:Bottom".into(),
            hint: [5.0, 5.0, 0.0],
        };
        let Geom::Plane { n, .. } = resolve_local(&p.body, &bottom).unwrap() else {
            panic!("not a plane");
        };
        assert!((n + Vector3::z()).norm() < 1e-9, "outward: {n}");
        // The rim: the edge between the top and the bore.
        let e = p
            .body
            .edges()
            .find_map(|(e, _)| {
                let r = crate::part::blend::edge_ref(&p.body, e)?;
                let both = r.faces.contains(&"Box1:Top".to_owned())
                    && r.faces.iter().any(|f| f.starts_with("Hole1:Bore"));
                both.then_some(r)
            })
            .expect("a rim edge");
        let rim = GeomRef::Edge {
            sub: Vec::new(),
            occurrence: 1,
            edge: e.clone(),
        };
        let Geom::Circle { c, n, r } = resolve_local(&p.body, &rim).unwrap() else {
            panic!("not a circle");
        };
        assert!((c - Point3::new(20.0, 15.0, 20.0)).norm() < 1e-6, "{c}");
        assert!((n - Vector3::z()).norm() < 1e-9 && (r - 3.0).abs() < 1e-6);
        let bore = GeomRef::Face {
            sub: Vec::new(),
            occurrence: 1,
            name: "Hole1:Bore:1".into(),
            hint: [23.0, 15.0, 10.0],
        };
        let Geom::Cylinder { p: a, d, r } = resolve_local(&p.body, &bore).unwrap() else {
            panic!("not a cylinder");
        };
        assert!(d.cross(&Vector3::z()).norm() < 1e-9 && (r - 3.0).abs() < 1e-6);
        assert!(((a - Point3::new(20.0, 15.0, 0.0)).xy()).norm() < 1e-6);
        // Joint origins on the top face: the middle of its front edge (x
        // along the edge), a vertex, the hole's centre.
        let front = p
            .body
            .edges()
            .find_map(|(e, _)| {
                let r = crate::part::blend::edge_ref(&p.body, e)?;
                let mut f = r.faces.clone();
                f.sort();
                (f == ["Box1:Front".to_owned(), "Box1:Top".to_owned()]).then_some(r)
            })
            .expect("the front top edge");
        let at = |snap| GeomRef::FacePoint {
            sub: Vec::new(),
            occurrence: 1,
            face: "Box1:Top".into(),
            hint: [5.0, 5.0, 20.0],
            at: snap,
        };
        let Geom::Frame { p: m, z, x } = resolve_local(
            &p.body,
            &at(FaceSnap::EdgeMiddle {
                edge: front.clone(),
            }),
        )
        .unwrap() else {
            panic!("not a frame");
        };
        assert!((m - Point3::new(20.0, 0.0, 20.0)).norm() < 1e-6, "{m}");
        assert!((z - Vector3::z()).norm() < 1e-9 && x.cross(&Vector3::x()).norm() < 1e-9);
        let Geom::Frame { p: v, .. } = resolve_local(
            &p.body,
            &at(FaceSnap::EdgeEnd {
                edge: front,
                end: true,
            }),
        )
        .unwrap() else {
            panic!("not a frame");
        };
        assert!(
            (v.y).abs() < 1e-6
                && (v.z - 20.0).abs() < 1e-6
                && (v.x.abs() < 1e-6 || (v.x - 40.0).abs() < 1e-6)
        );
        let Geom::Frame { p: c, .. } =
            resolve_local(&p.body, &at(FaceSnap::CircleCenter { edge: e.clone() })).unwrap()
        else {
            panic!("not a frame");
        };
        assert!((c - Point3::new(20.0, 15.0, 20.0)).norm() < 1e-6, "{c}");
        let gone = GeomRef::Face {
            sub: Vec::new(),
            occurrence: 1,
            name: "Box1:Nowhere".into(),
            hint: [0.0; 3],
        };
        assert!(
            resolve_local(&p.body, &gone)
                .unwrap_err()
                .contains("no longer exists")
        );
    }
}
