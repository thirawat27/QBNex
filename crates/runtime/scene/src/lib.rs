//! The scenes of the 3D BASIC API (`_LOADMODEL`, `_MESH*`, `_CAMERA`, `_LIGHT`, `_DRAW3D`;
//! design: `docs/dev/3d-api.md`), without a graphics card.
//!
//! - [`Model`]: one or more [`Part`]s (triangles, a [`Material`], a local transform), from
//!   glTF 2.0 ([`Model::from_gltf`]), from arrays ([`Model::from_arrays`]) or primitives
//!   ([`Model::cube`], [`Model::plane`]).
//! - [`Lighting`]: ambient colour plus up to [`MAX_LIGHTS`] [`Light`]s, directional or point.
//! - [`camera::Camera`], and [`soft::render`], which draws on the processor what
//!   `qb_gpu::scene` draws on the graphics card.

pub mod camera;
mod gltf;
pub mod soft;

use bytemuck::{Pod, Zeroable};
pub use glam;
use glam::{Mat3, Mat4, Vec3};

/// Lights a [`Lighting`] can hold; more are ignored.
pub const MAX_LIGHTS: usize = 8;

/// A lit-mesh vertex.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct MeshVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// RGBA8 texture pixels (not sRGB: values are used as they are).
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Surface description of a part.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// Linear RGBA multiplier.
    pub base_color: [f32; 4],
    /// Index into [`Model::images`].
    pub texture: Option<usize>,
}

impl Default for Material {
    fn default() -> Material {
        Material { base_color: [1.0; 4], texture: None }
    }
}

/// One drawable piece of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub verts: Vec<MeshVertex>,
    /// Triangles: three vertex numbers each, all below `verts.len()`.
    pub idx: Vec<u32>,
    pub material: Material,
    /// Node transform within the model (glTF node tree).
    pub local: Mat4,
}

/// A model: parts, the images they use, and its bounds.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub parts: Vec<Part>,
    pub images: Vec<Image>,
    /// Axis-aligned bounds in model space (after node transforms).
    pub bounds: (Vec3, Vec3),
}

#[derive(Debug)]
pub struct LoadError(pub String);

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "qb-gpu model: {}", self.0)
    }
}

impl std::error::Error for LoadError {}

/// Smooth vertex normals from triangle faces (area weighted).
pub fn compute_normals(pos: &[[f32; 3]], idx: &[u32]) -> Vec<[f32; 3]> {
    let mut n = vec![Vec3::ZERO; pos.len()];
    for t in idx.as_chunks::<3>().0 {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        if a >= pos.len() || b >= pos.len() || c >= pos.len() {
            continue;
        }
        let (pa, pb, pc) = (Vec3::from(pos[a]), Vec3::from(pos[b]), Vec3::from(pos[c]));
        let f = (pb - pa).cross(pc - pa);
        n[a] += f;
        n[b] += f;
        n[c] += f;
    }
    n.into_iter().map(|v| v.normalize_or(Vec3::Y).to_array()).collect()
}

/// The matrix that turns the normals of a part placed by `m`. A mirrored part shows the back
/// of its triangles, where the renderers turn the normal around: turned here too, it points
/// out of the model again.
pub fn normal_matrix(m: Mat4) -> Mat3 {
    let m3 = Mat3::from_mat4(m);
    m3.inverse().transpose() * m3.determinant().signum()
}

impl Model {
    fn new(parts: Vec<Part>, images: Vec<Image>) -> Model {
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for p in &parts {
            for v in &p.verts {
                let w = p.local.transform_point3(Vec3::from(v.pos));
                lo = lo.min(w);
                hi = hi.max(w);
            }
        }
        if lo.x > hi.x {
            (lo, hi) = (Vec3::ZERO, Vec3::ZERO);
        }
        Model { parts, images, bounds: (lo, hi) }
    }

    /// A model from arrays (`_MESH`). `normals` empty: computed. `uvs` empty: zeros.
    /// `indices` empty: consecutive triangles.
    pub fn from_arrays(
        positions: &[[f32; 3]],
        normals: &[[f32; 3]],
        uvs: &[[f32; 2]],
        indices: &[u32],
        material: Material,
        image: Option<Image>,
    ) -> Result<Model, LoadError> {
        let idx: Vec<u32> = if indices.is_empty() { (0..positions.len() as u32).collect() } else { indices.to_vec() };
        if !idx.len().is_multiple_of(3) {
            return Err(LoadError("index count is not a multiple of 3".into()));
        }
        if let Some(&bad) = idx.iter().find(|&&i| i as usize >= positions.len()) {
            return Err(LoadError(format!("index {bad} out of range")));
        }
        if !normals.is_empty() && normals.len() != positions.len() || !uvs.is_empty() && uvs.len() != positions.len() {
            return Err(LoadError("normals/uvs must match the positions".into()));
        }
        let n = if normals.is_empty() { compute_normals(positions, &idx) } else { normals.to_vec() };
        let verts = (0..positions.len())
            .map(|i| MeshVertex { pos: positions[i], normal: n[i], uv: uvs.get(i).copied().unwrap_or([0.0; 2]) })
            .collect();
        let mut material = material;
        let images = match image {
            Some(img) => {
                material.texture = Some(0);
                vec![img]
            }
            None => {
                material.texture = None;
                vec![]
            }
        };
        Ok(Model::new(vec![Part { verts, idx, material, local: Mat4::IDENTITY }], images))
    }

    /// `_MESHTEXTURE`: every part uses `image` from now on.
    pub fn set_texture(&mut self, image: Image) {
        self.images = vec![image];
        for p in &mut self.parts {
            p.material.texture = Some(0);
        }
    }

    /// `_MESHCOLOR`: every part's base colour.
    pub fn set_color(&mut self, color: [f32; 4]) {
        for p in &mut self.parts {
            p.material.base_color = color;
        }
    }

    /// `_MESHCUBE`: a cube of edge `size` centred on the origin, flat faces.
    pub fn cube(size: f32, material: Material) -> Model {
        let h = size / 2.0;
        let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
            ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
            ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
            ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
            ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ];
        let (mut verts, mut idx) = (Vec::new(), Vec::new());
        for (n, u, v) in faces {
            let (n, u, v) = (Vec3::from(n), Vec3::from(u), Vec3::from(v));
            let base = verts.len() as u32;
            for (su, sv, uv) in [(-1.0, -1.0, [0.0, 1.0]), (1.0, -1.0, [1.0, 1.0]), (1.0, 1.0, [1.0, 0.0]), (-1.0, 1.0, [0.0, 0.0])] {
                let p = (n + u * su + v * sv) * h;
                verts.push(MeshVertex { pos: p.to_array(), normal: n.to_array(), uv });
            }
            idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        Model::new(vec![Part { verts, idx, material, local: Mat4::IDENTITY }], vec![])
    }

    /// `_MESHPLANE`: a `w`×`d` plane in XZ facing +Y.
    pub fn plane(w: f32, d: f32, material: Material) -> Model {
        let (x, z) = (w / 2.0, d / 2.0);
        let n = [0.0, 1.0, 0.0];
        let verts = vec![
            MeshVertex { pos: [-x, 0.0, z], normal: n, uv: [0.0, 1.0] },
            MeshVertex { pos: [x, 0.0, z], normal: n, uv: [1.0, 1.0] },
            MeshVertex { pos: [x, 0.0, -z], normal: n, uv: [1.0, 0.0] },
            MeshVertex { pos: [-x, 0.0, -z], normal: n, uv: [0.0, 0.0] },
        ];
        Model::new(vec![Part { verts, idx: vec![0, 1, 2, 0, 2, 3], material, local: Mat4::IDENTITY }], vec![])
    }

    /// `_LOADMODEL`: glTF 2.0, `.glb` or `.gltf` with embedded (data URI) buffers.
    pub fn from_gltf(bytes: &[u8]) -> Result<Model, LoadError> {
        let file = crate::gltf::read(bytes).map_err(LoadError)?;
        let mut data = Vec::new();
        for p in file.primitives {
            let pos = p.pos;
            let idx = p.indices.unwrap_or_else(|| (0..pos.len() as u32).collect());
            let nrm = p.normals.unwrap_or_else(|| compute_normals(&pos, &idx));
            let uv = p.uv.unwrap_or_else(|| vec![[0.0; 2]; pos.len()]);
            if nrm.len() != pos.len() || uv.len() != pos.len() || idx.iter().any(|&i| i as usize >= pos.len()) {
                return Err(LoadError("inconsistent primitive".into()));
            }
            let material = Material { base_color: p.base_color, texture: p.image.filter(|&i| i < file.images.len()) };
            let verts = Vec::from_fn(pos.len(), |i| MeshVertex { pos: pos[i], normal: nrm[i], uv: uv[i] });
            data.push(Part { verts, idx, material, local: p.world });
        }
        if data.is_empty() {
            return Err(LoadError("no triangle meshes".into()));
        }
        Ok(Model::new(data, file.images))
    }
}

/// A light source.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Light {
    /// Light travelling along `direction` (from the light towards the scene).
    Directional { direction: Vec3, color: [f32; 3], intensity: f32 },
    /// Light at `position`; `range` softens the fall-off (see module docs).
    Point { position: Vec3, color: [f32; 3], intensity: f32, range: f32 },
}

/// Ambient light plus the active lights.
#[derive(Debug, Clone, PartialEq)]
pub struct Lighting {
    pub ambient: [f32; 3],
    pub lights: Vec<Light>,
}

impl Default for Lighting {
    /// Dim ambient, one white light from above-front.
    fn default() -> Lighting {
        Lighting {
            ambient: [0.2; 3],
            lights: vec![Light::Directional { direction: Vec3::new(-0.3, -1.0, -0.5), color: [1.0; 3], intensity: 0.8 }],
        }
    }
}

/// `_DRAW3D` transform: translate × rotate (degrees, Y then X then Z) × scale.
pub fn transform(pos: Vec3, rot_deg: Vec3, scale: Vec3) -> Mat4 {
    let r = Mat4::from_rotation_y(rot_deg.y.to_radians()) * Mat4::from_rotation_x(rot_deg.x.to_radians()) * Mat4::from_rotation_z(rot_deg.z.to_radians());
    Mat4::from_translation(pos) * r * Mat4::from_scale(scale)
}
