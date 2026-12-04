//! What the kernel's move to solidcore changed, in one place: where the plain types live now,
//! methods the old `Body` had, and our own operations rebuilt on solidcore (`vendor/README.md`,
//! "solidcore probe").

/// `solidcraft_geom` plus the plain data that moved to `solidcore_record`.
pub mod sg {
    pub use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2, Vec3};
    pub use solidcraft_geom::*;
}

/// `solidcraft_kernel` plus what is not (or not yet) in it.
pub mod sk {
    use super::sg::{Loop2, Plane, Region2, Seg2, Vec2, Vec3};
    pub use solidcraft_kernel::*;

    /// All faces' surfaces.
    pub fn face_surfaces(b: &Body) -> Vec<Option<FaceSurface>> {
        (0..b.face_count()).map(|f| face_surface(b, f)).collect()
    }

    /// `extrude_tapered` with the kernel's default corners.
    pub fn extrude_tapered(
        p: &Plane,
        r: &Region2,
        len: f64,
        sign: f64,
        taper: f64,
    ) -> Result<Body> {
        solidcraft_kernel::extrude_tapered(p, r, len, sign, taper, DraftCorner::default())
    }

    /// `fillet_each` with mitred rounds.
    pub fn fillet_each(b: &Body, edges: &[Vec3], radii: &[f64]) -> Result<Body> {
        solidcraft_kernel::fillet_each(b, edges, radii, FilletTurn::default())
    }

    /// A B-rep of planar triangles sewn into a closed solid.
    pub fn polyhedron_body(positions: &[Vec3], triangles: &[[u32; 3]]) -> Result<Body> {
        let at = |i: u32| {
            positions.get(i as usize).copied().ok_or_else(|| {
                KernelError::Invalid("polyhedron triangle index out of range".into())
            })
        };
        let mut faces = Vec::with_capacity(triangles.len());
        for t in triangles {
            let (p, q, r) = (at(t[0])?, at(t[1])?, at(t[2])?);
            let side = |a, b| EdgeSpec::Line { a, b };
            faces.push(FaceSpec {
                loops: vec![vec![side(p, q), side(q, r), side(r, p)]],
                surface: SurfSpec::Plane,
                probe: None,
            });
        }
        sew(&faces)
    }

    /// The patch of a closed loop, tangent to the faces round it with `tangent`'s weight (a fuller
    /// middle above 1, a flatter one below); `smooth`: curvature-continuous (G2) with them too.
    pub fn patch_edges_tangent(
        b: &Body,
        at: &[Vec3],
        tangent: Option<f64>,
        smooth: bool,
    ) -> Result<Body> {
        match tangent {
            None => patch_edges(b, at),
            Some(w) => patch_edges_with(
                b,
                at,
                &PatchSpec {
                    continuity: if smooth {
                        Continuity::G2
                    } else {
                        Continuity::G1
                    },
                    crown: (w - 1.0).clamp(-0.9, 3.0),
                    ..PatchSpec::default()
                },
            ),
        }
    }

    /// A closed loop of sections: two lofts joined at their end sections, segments joined as by
    /// `loft_matched_merged` (`merge` empty: none).
    pub fn loft_matched_ring_merged(sections: &[(Plane, Loop2)], merge: &[bool]) -> Result<Body> {
        let n = sections.len();
        if n < 4 {
            return Err(KernelError::Invalid(
                "a closed loft needs four sections".into(),
            ));
        }
        let half = n / 2;
        let a = loft_matched_merged(&sections[..=half], merge)?;
        let mut rest: Vec<(Plane, Loop2)> = sections[half..].to_vec();
        rest.extend(sections.first().cloned());
        let b = loft_matched_merged(&rest, merge)?;
        boolean(&a, &b, BoolOp::Union)?
            .ok_or_else(|| KernelError::Failed("closed loft: nothing joined".into()))
    }

    /// Equal chamfers of whole loops: the kernel's chamfer takes them.
    pub fn chamfer_loops(b: &Body, edges: &[Vec3], distance: f64) -> Result<Body> {
        chamfer(b, edges, distance)
    }

    /// The shell of `b` holding face `face` taken out: a lump goes, a void fills with material.
    pub fn delete_shell(b: &Body, face: usize) -> Result<Body> {
        let record = b.record();
        let index = face as u32;
        let shell = record
            .shells
            .iter()
            .position(|s| match s {
                solidcore_record::brep::Shell::Faces { faces, .. } => {
                    faces.iter().any(|f| f.face == index)
                }
                _ => false,
            })
            .ok_or_else(|| KernelError::Invalid("Delete Face: the face is in no shell".into()))?
            as u32;
        if record
            .regions
            .iter()
            .any(|r| r.void && r.shells.first() == Some(&shell))
        {
            return b.without_void(shell);
        }
        let lumps = b.lumps()?;
        if lumps.len() < 2 {
            return Err(KernelError::Invalid(if b.shell_count() < 2 {
                "the body has one lump and no void: deleting it would leave nothing".into()
            } else {
                "the face is on the outside of a body of one lump: pick a face of the void".into()
            }));
        }
        let Some(Some(p)) = super::BodyCompat::face_corners(b).get(face).copied() else {
            return Err(KernelError::Invalid("Delete Face: no such face".into()));
        };
        let on = |l: &Body| matches!(l.classify_point(p), Ok(PointClass::OnBoundary));
        let mut rest: Vec<Body> = lumps.iter().filter(|l| !on(l)).cloned().collect();
        if rest.len() + 1 != lumps.len() {
            return Err(KernelError::Failed(
                "Delete Face: the lump of the face was not found".into(),
            ));
        }
        if rest.len() == 1 {
            return rest
                .pop()
                .ok_or_else(|| KernelError::Failed("Delete Face: nothing is left".into()));
        }
        join_apart(&rest)?.ok_or_else(|| KernelError::Failed("Delete Face: nothing is left".into()))
    }

    /// Every void of `b` filled with material (Simplify's Fill internal voids); how many were.
    pub fn fill_voids(b: &Body) -> Result<(Body, usize)> {
        let mut body = b.clone();
        let mut filled = 0;
        // Each fill renumbers the shells: look again after each one.
        while filled < 10_000 {
            let record = body.record();
            let Some(shell) = record
                .regions
                .iter()
                .find(|r| r.void)
                .and_then(|r| r.shells.first().copied())
            else {
                break;
            };
            body = body.without_void(shell)?;
            filled += 1;
        }
        Ok((body, filled))
    }

    pub fn thicken_with_tolerance(b: &Body, t: f64, sym: bool, _tolerance: f64) -> Result<Body> {
        thicken(b, t, sym)
    }

    #[derive(Clone, Copy, Debug)]
    pub struct AxialCone {
        pub radius: f64,
        pub slope: f64,
        pub number: usize,
    }
    #[derive(Clone, Debug)]
    pub enum AxialShape {
        Turned {
            segs: Vec<Seg2>,
            numbers: Vec<usize>,
        },
        Prism {
            corners: Vec<Vec2>,
            z0: f64,
            z1: f64,
            numbers: Vec<usize>,
            start_cone: Option<AxialCone>,
            end_cone: Option<AxialCone>,
        },
    }
    #[derive(Clone, Debug)]
    pub struct AxialRun {
        pub shape: AxialShape,
        pub after: Option<usize>,
    }
    #[derive(Clone, Copy, Debug)]
    pub struct AxialDrill {
        pub center: Vec2,
        pub radius: f64,
        pub z0: f64,
        pub z1: f64,
        pub number: usize,
    }
}

/// Traits the plain types' geometry moved to, and the old `Body`'s methods.
pub mod prelude {
    pub use super::BodyCompat as _;
    pub use solidcraft_geom::{Loop2Geom as _, PlaneGeom as _, Region2Geom as _, Seg2Geom as _};
    pub use solidcraft_geom::{MeshGeom as _, Vec2Geom as _, Vec3Geom as _};
}

use sk::{Body, Result};

/// Methods the old `Body` had.
pub trait BodyCompat {
    fn tessellate(&self, tol: f64) -> Result<sg::Mesh>;
    fn display_mesh(&self, tol: f64) -> Result<sg::Mesh>;
    /// Inside, the boundary not included (the kernel's own `Body::contains` counts the boundary).
    fn strictly_contains(&self, p: sg::Vec3) -> bool;
    fn face_corners(&self) -> Vec<Option<sg::Vec3>>;
}

impl BodyCompat for Body {
    fn tessellate(&self, tol: f64) -> Result<sg::Mesh> {
        self.mesh(&sk::MeshTolerance::chord(tol))
    }
    fn display_mesh(&self, tol: f64) -> Result<sg::Mesh> {
        self.mesh(&sk::MeshTolerance::display(tol))
    }
    fn strictly_contains(&self, p: sg::Vec3) -> bool {
        matches!(self.classify_point(p), Ok(sk::PointClass::Inside))
    }
    fn face_corners(&self) -> Vec<Option<sg::Vec3>> {
        let r = self.record();
        r.faces
            .iter()
            .map(|f| {
                let v = match f.loops.first()? {
                    solidcore_record::brep::Loop::Edges { edges } => {
                        let u = edges.first()?;
                        let e = r.edges.get(u.edge as usize)?;
                        r.vertices
                            .get(e.vertices[usize::from(!u.forward)] as usize)?
                    }
                    solidcore_record::brep::Loop::Vertex { vertex } => {
                        r.vertices.get(*vertex as usize)?
                    }
                };
                Some(sg::Vec3::new(v.point[0], v.point[1], v.point[2]))
            })
            .collect()
    }
}
