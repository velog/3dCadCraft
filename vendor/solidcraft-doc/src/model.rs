//! A body of the model as the sheet code reads it: its name, the body, and its reference mesh.
use std::sync::{Arc, OnceLock};

use solidcraft_geom::Mesh;
use solidcraft_kernel::Body;

/// A body in the evaluated model (SolidCraft's `ModelBody`, cut down to what sheet metal reads).
#[derive(Clone, Debug)]
pub struct ModelBody {
    pub name: String,
    pub body: Body,
    /// Feature that created it.
    pub feature: u64,
    mesh: Arc<OnceLock<Arc<Mesh>>>,
}

impl ModelBody {
    pub fn new(name: String, body: Body, feature: u64) -> Self {
        ModelBody { name, body, feature, mesh: Arc::new(OnceLock::new()) }
    }

    /// The display tolerance SolidCraft's model meshes a body at.
    pub fn display_tol(&self) -> f64 {
        (self.body.size() * 1e-3).max(1e-3)
    }

    /// The reference mesh (SolidCraft's `placed_mesh::reference_mesh` for a B-rep body).
    pub fn mesh(&self) -> Arc<Mesh> {
        self.mesh
            .get_or_init(|| {
                let tol = solidcraft_kernel::MeshTolerance { chord: self.display_tol(), angle: Some(solidcraft_kernel::DISPLAY_ANGLE) };
                Arc::new(self.body.mesh(&tol).unwrap_or_default())
            })
            .clone()
    }
}
