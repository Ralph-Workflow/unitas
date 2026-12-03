use std::sync::OnceLock;

use crate::mesh::{Mesh, MeshAttributes};
use crate::model::{BlendMode, Material};
use crate::sprite::sprite_quad;

/// The quad every particle draws: a unit quad in the XY plane with the
/// texture coordinates of a full sprite.
pub fn particle_quad() -> (&'static Mesh, &'static MeshAttributes) {
    static QUAD: OnceLock<(Mesh, MeshAttributes)> = OnceLock::new();
    let quad = QUAD.get_or_init(sprite_quad);
    (&quad.0, &quad.1)
}

/// The material a particle draws in: the albedo of its system, blended with
/// the alpha of the particle.
pub const PARTICLE_MATERIAL: Material = Material {
    albedo: None,
    normal: None,
    emissive: None,
    metallic: 0.0,
    smoothness: 0.0,
    alpha: 1.0,
    blend: BlendMode::Blend,
};
