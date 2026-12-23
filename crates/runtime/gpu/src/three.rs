//! The camera of the 3D scenes ([`crate::scene`]).
//!
//! Conventions: right-handed world, camera looks along −Z by default, clip
//! depth 0..1 (wgpu).

use glam::{Mat4, Vec3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Projection {
    /// Vertical field of view in radians.
    Perspective { fov_y: f32, near: f32, far: f32 },
    /// Visible height in world units (width follows the aspect ratio).
    Orthographic { height: f32, near: f32, far: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub projection: Projection,
}

impl Camera {
    pub fn perspective(eye: Vec3, target: Vec3, fov_y: f32) -> Camera {
        Camera { eye, target, up: Vec3::Y, projection: Projection::Perspective { fov_y, near: 0.1, far: 1000.0 } }
    }

    pub fn orthographic(eye: Vec3, target: Vec3, height: f32) -> Camera {
        Camera { eye, target, up: Vec3::Y, projection: Projection::Orthographic { height, near: 0.1, far: 1000.0 } }
    }

    /// Projection × view for a target of the given aspect ratio (width / height).
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = glam::camera::rh::view::look_at_mat4(self.eye, self.target, self.up);
        let proj = match self.projection {
            Projection::Perspective { fov_y, near, far } => glam::camera::rh::proj::directx::perspective(fov_y, aspect, near, far),
            Projection::Orthographic { height, near, far } => {
                let (h, w) = (height / 2.0, height * aspect / 2.0);
                glam::camera::rh::proj::directx::orthographic(-w, w, -h, h, near, far)
            }
        };
        proj * view
    }
}
