//! The runtime side of the 3D API (`_LOADMODEL`, `_MESHCUBE`,
//! `_MESHPLANE`, `_MESHBEGIN`/`_MESHVERTEX`/`_MESHTRIANGLE`/`_MESHEND`,
//! `_MESHCOLOR`, `_MESHTEXTURE`, `_FREEMESH`, `_DRAW3D`, `_CAMERA`,
//! `_CAMERAORTHO`, `_CAMERARANGE`, `_AMBIENT`, `_LIGHT`, `_LIGHTON`,
//! `_FREELIGHT`, `_CLEAR3D`, `_GPU3D`). Design: `docs/dev/3d-api.md`.
//!
//! Handles and state live here; `qb-exec` calls the `qb_3d_*` functions.
//! `_DRAW3D` queues a draw; `_DISPLAY` ([`frame_done`]) turns the queue into the shown
//! 3D layer: a transparent image that [`compose`] blends over a frame, and over captured
//! frames. The graphics card draws it (feature `gpu`, `qb_gpu::scene`), or the processor
//! (`qb_scene::soft`) when there is no usable card, and in the browser.
//!
//! Errors: an unknown mesh/light handle is error 258 (invalid handle),
//! bad arguments error 5. Functions creating handles return -1 on failure.

use crate::error::code;
use std::sync::Mutex;

use qb_scene::camera::{Camera, Projection};
use qb_scene::glam::Vec3;
use qb_scene::{Image, Light, Lighting, Material, Model, transform};

/// Draws queued in one frame at most (a runaway loop without `_DISPLAY`).
const MAX_QUEUE: usize = 1 << 20;

struct Mesh {
    model: Model,
    /// `_MESHSHADER` handle, 0 = lit
    shader: i32,
    /// the model on the graphics card, from its first draw on; `Some(None)`: too large for it
    #[cfg(feature = "gpu")]
    on_card: Option<Option<qb_gpu::scene::Model>>,
}

/// A `_SHADER`: the 16 `_SHADERPARAM` values and (with a GPU layer) the
/// compiled form.
struct ShaderEntry {
    params: [f32; 16],
    #[cfg(feature = "gpu")]
    compiled: std::sync::Arc<qb_gpu::scene::Shader>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light3 {
    /// 1 directional, 2 point
    pub kind: i32,
    pub v: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    pub on: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera3 {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    /// perspective: vertical field of view in degrees; orthographic: visible height
    pub fov_or_height: f32,
    pub ortho: bool,
    pub near: f32,
    pub far: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Draw3 {
    pub mesh: i32,
    /// position, rotation (degrees), scale
    pub t: [f32; 9],
}

struct Builder {
    pos: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    idx: Vec<u32>,
}

struct State {
    meshes: Vec<Option<Mesh>>,
    shaders: Vec<Option<ShaderEntry>>,
    /// message of the last `_SHADER` that did not compile (`_SHADERERROR$`)
    shader_error: String,
    lights: Vec<Option<Light3>>,
    lights_touched: bool,
    ambient: [f32; 3],
    camera: Camera3,
    builder: Option<Builder>,
    queue: Vec<Draw3>,
    shown: Vec<Draw3>,
    /// layer clear colour (`_CLEAR3D`); 0 = transparent
    clear: u32,
    /// bumped whenever what the shown layer looks like may change
    generation: u64,
    /// the layer the processor drew last
    drawn: Option<Layer>,
}

/// A 3D layer: `0xAARRGGBB`, colours multiplied by their alpha, transparent where nothing
/// was drawn.
struct Layer {
    /// [`State::generation`] when it was drawn
    generation: u64,
    size: (u32, u32),
    px: Vec<u32>,
    renderer: qb_scene::soft::Renderer,
}

const DEFAULT_CAMERA: Camera3 = Camera3 { eye: [0.0, 0.0, 5.0], target: [0.0; 3], fov_or_height: 60.0, ortho: false, near: 0.1, far: 1000.0 };

static STATE: Mutex<State> = Mutex::new(State {
    meshes: Vec::new(),
    shaders: Vec::new(),
    shader_error: String::new(),
    lights: Vec::new(),
    lights_touched: false,
    ambient: [0.2; 3],
    camera: DEFAULT_CAMERA,
    builder: None,
    queue: Vec::new(),
    shown: Vec::new(),
    clear: 0,
    generation: 0,
    drawn: None,
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn rgba(c: u32) -> [f32; 4] {
    let ch = |s: u32| ((c >> s) & 255) as f32 / 255.0;
    [ch(16), ch(8), ch(0), ch(24)]
}

fn add<T>(v: &mut Vec<Option<T>>, x: T) -> i32 {
    if let Some(i) = v.iter().position(Option::is_none) {
        v[i] = Some(x);
        return i as i32 + 1;
    }
    v.push(Some(x));
    v.len() as i32
}

fn slot<T>(v: &mut [Option<T>], h: i32) -> Option<&mut T> {
    if h < 1 {
        return None;
    }
    v.get_mut(h as usize - 1).and_then(Option::as_mut)
}

fn add_mesh(model: Model) -> i32 {
    let mut s = state();
    let mesh = Mesh {
        model,
        shader: 0,
        #[cfg(feature = "gpu")]
        on_card: None,
    };
    add(&mut s.meshes, mesh)
}

/// Resets everything (tests, `RUN`).
pub fn reset() {
    let mut s = state();
    s.meshes.clear();
    s.shaders.clear();
    s.shader_error.clear();
    s.lights.clear();
    s.lights_touched = false;
    s.ambient = [0.2; 3];
    s.camera = DEFAULT_CAMERA;
    s.builder = None;
    s.queue.clear();
    s.shown.clear();
    s.clear = 0;
    s.drawn = None;
    s.generation += 1;
}

/// `_DISPLAY`: the queued draws become the shown 3D layer.
pub fn frame_done() {
    let mut s = state();
    let q = std::mem::take(&mut s.queue);
    if q.is_empty() && s.shown.is_empty() {
        return;
    }
    s.shown = q;
    s.generation += 1;
}

/// Draws of the shown layer (tests and diagnostics).
pub fn shown() -> Vec<Draw3> {
    state().shown.clone()
}

/// Draws queued for the next `_DISPLAY`.
pub fn queued() -> Vec<Draw3> {
    state().queue.clone()
}

pub fn camera() -> Camera3 {
    state().camera
}

pub fn light(h: i32) -> Option<Light3> {
    let mut s = state();
    slot(&mut s.lights, h).copied()
}

// ---- the statements and functions ----------------------------------------------

/// `_GPU3D`: -1 when the graphics card draws 3D (feature `gpu` and an adapter), so that a
/// `_SHADER` works; 0 when the processor draws it, without `_SHADER`s.
pub fn qb_3d_available() -> i32 {
    #[cfg(feature = "gpu")]
    {
        if gpu::with(|_| ()).is_some() {
            return -1;
        }
    }
    0
}

/// `_LOADMODEL(file$)`: a glTF 2.0 file (`.glb`, or `.gltf` with embedded
/// buffers). -1 when it cannot be read or is not glTF.
///
pub fn qb_3d_load_model(path: &[u8]) -> i32 {
    // as OPEN reads a name: "models\ship.glb" on Linux and macOS, any bytes on Unix
    let Ok(bytes) = crate::hostfs::read(&crate::gfs::user_path(path)) else { return -1 };
    Model::from_gltf(&bytes).map_or(-1, add_mesh)
}

/// `_MESHCUBE(size!)`.
pub fn qb_3d_mesh_cube(size: f32) -> i32 {
    if !(size.is_finite() && size > 0.0) {
        return -1;
    }
    add_mesh(Model::cube(size, Material::default()))
}

/// `_MESHPLANE(width!, depth!)`.
pub fn qb_3d_mesh_plane(w: f32, d: f32) -> i32 {
    if !(w.is_finite() && d.is_finite() && w > 0.0 && d > 0.0) {
        return -1;
    }
    add_mesh(Model::plane(w, d, Material::default()))
}

/// `_MESHBEGIN`: starts a mesh built vertex by vertex (drops an unfinished one).
pub fn qb_3d_mesh_begin() {
    state().builder = Some(Builder { pos: Vec::new(), uv: Vec::new(), idx: Vec::new() });
}

/// `_MESHVERTEX x!, y!, z! [, u!, v!]` (u, v from 0 to 1 over the texture).
/// Vertices are numbered from 0. Error 5 without `_MESHBEGIN`.
pub fn qb_3d_mesh_vertex(x: f32, y: f32, z: f32, u: f32, v: f32) -> i32 {
    let mut s = state();
    let Some(b) = s.builder.as_mut() else { return code::ILLEGAL_FUNCTION_CALL };
    // as _DRAW3D: a vertex that is not a finite number is an illegal function call
    if ![x, y, z, u, v].iter().all(|c| c.is_finite()) {
        return code::ILLEGAL_FUNCTION_CALL;
    }
    b.pos.push([x, y, z]);
    b.uv.push([u, v]);
    0
}

/// `_MESHTRIANGLE a&, b&, c&` (vertex numbers). Error 5 without `_MESHBEGIN`
/// or for a vertex not given yet.
pub fn qb_3d_mesh_triangle(a: i32, b: i32, c: i32) -> i32 {
    let mut s = state();
    let Some(bl) = s.builder.as_mut() else { return code::ILLEGAL_FUNCTION_CALL };
    let n = bl.pos.len() as i32;
    if [a, b, c].iter().any(|&i| i < 0 || i >= n) {
        return code::ILLEGAL_FUNCTION_CALL;
    }
    bl.idx.extend([a as u32, b as u32, c as u32]);
    0
}

/// `_MESHEND`: the built mesh's handle; -1 without `_MESHBEGIN` or triangles.
pub fn qb_3d_mesh_end() -> i32 {
    let Some(b) = state().builder.take() else { return -1 };
    if b.idx.is_empty() {
        return -1;
    }
    Model::from_arrays(&b.pos, &[], &b.uv, &b.idx, Material::default(), None).map_or(-1, add_mesh)
}

/// `_MESHCOLOR mesh&, colour~&` (`_RGBA32` value; multiplies the texture).
pub fn qb_3d_mesh_color(h: i32, color: u32) -> i32 {
    let mut s = state();
    let Some(m) = slot(&mut s.meshes, h) else { return code::INVALID_HANDLE };
    m.model.set_color(rgba(color));
    // a model on the card keeps its buffers and textures: only the colour changes
    #[cfg(feature = "gpu")]
    if let Some(Some(model)) = m.on_card.as_mut() {
        model.set_color(rgba(color));
    }
    s.generation += 1;
    0
}

/// `_MESHTEXTURE mesh&, image&` with the image's 32-bit pixels (`w*hh`).
pub fn qb_3d_mesh_texture(h: i32, px: &[u32], w: i32, hh: i32) -> i32 {
    if w <= 0 || hh <= 0 || px.len() < w as usize * hh as usize {
        return code::ILLEGAL_FUNCTION_CALL;
    }
    let rgba = px[..w as usize * hh as usize]
        .iter()
        .flat_map(|p| {
            let [b, g, r, a] = p.to_le_bytes();
            [r, g, b, a]
        })
        .collect();
    let mut s = state();
    let Some(m) = slot(&mut s.meshes, h) else { return code::INVALID_HANDLE };
    m.model.set_texture(Image { width: w as u32, height: hh as u32, rgba });
    #[cfg(feature = "gpu")]
    {
        m.on_card = None;
    }
    s.generation += 1;
    0
}

/// `_FREEMESH mesh&`. Queued and shown draws of it are dropped.
pub fn qb_3d_free_mesh(h: i32) -> i32 {
    let mut s = state();
    if slot(&mut s.meshes, h).is_none() {
        return code::INVALID_HANDLE;
    }
    s.meshes[h as usize - 1] = None;
    s.queue.retain(|d| d.mesh != h);
    s.shown.retain(|d| d.mesh != h);
    s.generation += 1;
    0
}

/// `_SHADER(wgsl$)`: user WGSL defining `fn shade(i: ShadeIn) -> vec4<f32>`
/// (see `qb_gpu::scene::Shader`). Returns the handle, or -1 when it does not
/// compile (`_SHADERERROR$` tells why). Without the `gpu` feature the text is
/// kept unchecked. A mesh drawn by the processor gets the default light instead.
pub fn qb_3d_shader(src: &[u8]) -> i32 {
    #[cfg_attr(not(feature = "gpu"), allow(unused_variables))]
    let text = String::from_utf8_lossy(src).into_owned();
    #[cfg(feature = "gpu")]
    let compiled = match qb_gpu::scene::Shader::compile(&text) {
        Ok(sh) => std::sync::Arc::new(sh),
        Err(e) => {
            state().shader_error = e.to_string();
            return -1;
        }
    };
    let mut s = state();
    s.shader_error.clear();
    add(
        &mut s.shaders,
        ShaderEntry {
            params: [0.0; 16],
            #[cfg(feature = "gpu")]
            compiled,
        },
    )
}

/// `_SHADERERROR$`: why the last `_SHADER` failed ("" after a success).
pub fn shader_error() -> String {
    state().shader_error.clone()
}


/// `_SHADERPARAM shader&, index&, value!` (index 0..15 = `i.params[index / 4][index % 4]`).
pub fn qb_3d_shader_param(h: i32, index: i32, value: f32) -> i32 {
    let mut s = state();
    let Some(sh) = slot(&mut s.shaders, h) else { return code::INVALID_HANDLE };
    if !(0..16).contains(&index) || !value.is_finite() {
        return code::ILLEGAL_FUNCTION_CALL;
    }
    sh.params[index as usize] = value;
    s.generation += 1;
    0
}

/// `_MESHSHADER mesh&, shader&` (0 = the lit default).
pub fn qb_3d_mesh_shader(mesh: i32, shader: i32) -> i32 {
    let mut s = state();
    if shader != 0 && slot(&mut s.shaders, shader).is_none() {
        return code::INVALID_HANDLE;
    }
    let Some(m) = slot(&mut s.meshes, mesh) else { return code::INVALID_HANDLE };
    m.shader = shader;
    s.generation += 1;
    0
}

/// `_FREESHADER shader&`; meshes using it go back to the lit default.
pub fn qb_3d_free_shader(h: i32) -> i32 {
    let mut s = state();
    if slot(&mut s.shaders, h).is_none() {
        return code::INVALID_HANDLE;
    }
    s.shaders[h as usize - 1] = None;
    for m in s.meshes.iter_mut().flatten() {
        if m.shader == h {
            m.shader = 0;
        }
    }
    s.generation += 1;
    0
}

/// Shader handle of a mesh (tests).
pub fn mesh_shader(mesh: i32) -> Option<i32> {
    let mut s = state();
    slot(&mut s.meshes, mesh).map(|m| m.shader)
}

/// `_DRAW3D mesh& [, x!, y!, z!] [, rx!, ry!, rz!] [, sx!, sy!, sz!]`:
/// queued for the next `_DISPLAY`. Angles in degrees (Y, then X, then Z).
#[allow(clippy::too_many_arguments)]
pub fn qb_3d_draw(h: i32, x: f32, y: f32, z: f32, rx: f32, ry: f32, rz: f32, sx: f32, sy: f32, sz: f32) -> i32 {
    let mut s = state();
    if slot(&mut s.meshes, h).is_none() {
        return code::INVALID_HANDLE;
    }
    let t = [x, y, z, rx, ry, rz, sx, sy, sz];
    if t.iter().any(|v| !v.is_finite()) {
        return code::ILLEGAL_FUNCTION_CALL;
    }
    if s.queue.len() < MAX_QUEUE {
        s.queue.push(Draw3 { mesh: h, t });
    }
    0
}

/// `_CAMERA (x!, y!, z!) TO (tx!, ty!, tz!) [, fov!]` (`ortho` 0, `fov` degrees)
/// or `_CAMERAORTHO ... , height!` (`ortho` 1). Error 5 for eye = target or a
/// field of view outside 1..179 / height <= 0.
#[allow(clippy::too_many_arguments)]
pub fn qb_3d_camera(ex: f32, ey: f32, ez: f32, tx: f32, ty: f32, tz: f32, fov_or_height: f32, ortho: i32) -> i32 {
    let v = [ex, ey, ez, tx, ty, tz, fov_or_height];
    if v.iter().any(|x| !x.is_finite()) || (ex, ey, ez) == (tx, ty, tz) {
        return code::ILLEGAL_FUNCTION_CALL;
    }
    let ok = if ortho != 0 { fov_or_height > 0.0 } else { (1.0..=179.0).contains(&fov_or_height) };
    if !ok {
        return code::ILLEGAL_FUNCTION_CALL;
    }
    let mut s = state();
    let (near, far) = (s.camera.near, s.camera.far);
    s.camera = Camera3 { eye: [ex, ey, ez], target: [tx, ty, tz], fov_or_height, ortho: ortho != 0, near, far };
    s.generation += 1;
    0
}

/// `_CAMERARANGE near!, far!` (0 < near < far).
pub fn qb_3d_camera_range(near: f32, far: f32) -> i32 {
    if !(near.is_finite() && far.is_finite() && near > 0.0 && far > near) {
        return code::ILLEGAL_FUNCTION_CALL;
    }
    let mut s = state();
    s.camera.near = near;
    s.camera.far = far;
    s.generation += 1;
    0
}

/// `_AMBIENT colour~& [, intensity!]` (intensity defaults to 1).
pub fn qb_3d_ambient(color: u32, intensity: f32) -> i32 {
    if !intensity.is_finite() || intensity < 0.0 {
        return code::ILLEGAL_FUNCTION_CALL;
    }
    let c = rgba(color);
    let mut s = state();
    s.ambient = [c[0] * intensity, c[1] * intensity, c[2] * intensity];
    s.lights_touched = true;
    s.generation += 1;
    0
}

/// `_LIGHT(kind&, x!, y!, z!, colour~&, intensity! [, range!])`: kind 1 =
/// directional (x, y, z = direction the light travels), 2 = point (x, y, z =
/// position). Returns the handle, -1 for a bad kind or values (the caller
/// raise error 5 then).
#[allow(clippy::too_many_arguments)]
pub fn qb_3d_light(kind: i32, x: f32, y: f32, z: f32, color: u32, intensity: f32, range: f32) -> i32 {
    if !(kind == 1 || kind == 2) || [x, y, z, intensity, range].iter().any(|v| !v.is_finite()) || intensity < 0.0 {
        return -1;
    }
    if kind == 1 && (x, y, z) == (0.0, 0.0, 0.0) {
        return -1;
    }
    let c = rgba(color);
    let mut s = state();
    s.lights_touched = true;
    s.generation += 1;
    add(&mut s.lights, Light3 { kind, v: [x, y, z], color: [c[0], c[1], c[2]], intensity, range, on: true })
}

/// `_LIGHTON light&, on&` (0 off, else on).
pub fn qb_3d_light_on(h: i32, on: i32) -> i32 {
    let mut s = state();
    let Some(l) = slot(&mut s.lights, h) else { return code::INVALID_HANDLE };
    l.on = on != 0;
    s.generation += 1;
    0
}

/// `_FREELIGHT light&`.
pub fn qb_3d_free_light(h: i32) -> i32 {
    let mut s = state();
    if slot(&mut s.lights, h).is_none() {
        return code::INVALID_HANDLE;
    }
    s.lights[h as usize - 1] = None;
    s.generation += 1;
    0
}

/// `_CLEAR3D [colour~&]`: drops this frame's queued draws; the layer is
/// cleared to `colour` (transparent when `passed` is 0).
pub fn qb_3d_clear(color: u32, passed: i32) {
    let mut s = state();
    s.queue.clear();
    s.clear = if passed & 1 != 0 { color } else { 0 };
    s.generation += 1;
}


/// No 3D layer is shown over the screen.
pub fn idle() -> bool {
    let s = state();
    s.shown.is_empty() && s.clear == 0
}

/// `layer` over `frame`. Drawing onto the transparent layer has multiplied its colours by
/// their alpha already (unlike the source of `raster::blend`).
fn over(frame: u32, layer: u32) -> u32 {
    let la = layer >> 24;
    let ch = |shift: u32| {
        let (l, f) = ((layer >> shift) & 255, (frame >> shift) & 255);
        (l + (f * (255 - la) + 127) / 255).min(255) << shift
    };
    ((la + (frame >> 24)).min(255) << 24) | ch(16) | ch(8) | ch(0)
}

/// Blends the shown layer over `frame`; a no-op when there is none.
pub fn compose(frame: &mut [u32], w: u32, h: u32) {
    let blend = |layer: &[u32]| {
        for (d, &l) in frame.iter_mut().zip(layer) {
            if l >> 24 != 0 {
                *d = over(*d, l);
            }
        }
    };
    let mut s = state();
    if s.shown.is_empty() && s.clear == 0 {
        return;
    }
    #[cfg(feature = "gpu")]
    let blend = match gpu::layer(&mut s, w, h, blend) {
        Ok(()) => return,
        Err(blend) => blend,
    };
    s.draw(w, h, blend);
}

impl State {
    fn camera(&self) -> Camera {
        let c = &self.camera;
        let projection = if c.ortho {
            Projection::Orthographic { height: c.fov_or_height, near: c.near, far: c.far }
        } else {
            Projection::Perspective { fov_y: c.fov_or_height.to_radians(), near: c.near, far: c.far }
        };
        let eye = Vec3::from(c.eye);
        let target = Vec3::from(c.target);
        // looking straight up or down: pick another up vector
        let dir = (target - eye).normalize_or_zero();
        let up = if dir.cross(Vec3::Y).length_squared() < 1e-6 { Vec3::Z } else { Vec3::Y };
        Camera { eye, target, up, projection }
    }

    fn lighting(&self) -> Lighting {
        if !self.lights_touched {
            return Lighting::default();
        }
        let light = |l: &Light3| {
            if l.kind == 1 {
                Light::Directional { direction: Vec3::from(l.v), color: l.color, intensity: l.intensity }
            } else {
                Light::Point { position: Vec3::from(l.v), color: l.color, intensity: l.intensity, range: l.range }
            }
        };
        Lighting { ambient: self.ambient, lights: self.lights.iter().flatten().filter(|l| l.on).map(light).collect() }
    }

    /// The meshes of the shown draws with their places.
    fn placed(&self) -> impl Iterator<Item = (&Mesh, qb_scene::glam::Mat4)> {
        self.shown.iter().filter_map(|d| {
            let [x, y, z, rx, ry, rz, sx, sy, sz] = d.t;
            let at = transform(Vec3::new(x, y, z), Vec3::new(rx, ry, rz), Vec3::new(sx, sy, sz));
            Some((self.meshes.get(d.mesh as usize - 1)?.as_ref()?, at))
        })
    }

    /// Gives `f` the shown layer drawn by the processor; kept while nothing changes.
    fn draw(&mut self, w: u32, h: u32, f: impl FnOnce(&[u32])) {
        let mut layer = self.drawn.take().unwrap_or_else(|| Layer { generation: self.generation.wrapping_sub(1), size: (0, 0), px: Vec::new(), renderer: Default::default() });
        if (layer.generation, layer.size) != (self.generation, (w, h)) {
            let instances: Vec<_> = self.placed().map(|(m, transform)| qb_scene::soft::Instance { model: &m.model, transform }).collect();
            layer.px.resize(w as usize * h as usize, 0);
            layer.renderer.render(&mut layer.px, w, h, &self.camera(), &self.lighting(), rgba(self.clear), &instances);
            (layer.generation, layer.size) = (self.generation, (w, h));
        }
        f(&layer.px);
        self.drawn = Some(layer);
    }
}

/// Capture hook: composes the shown layer into a frame record's 32-bit pixels.
pub(crate) fn apply_to_record(rec: &mut [u8], w: u32, h: u32, bytes_per_pixel: u32) {
    if bytes_per_pixel != 4 || idle() {
        return;
    }
    let n = (w * h) as usize;
    let Some(body) = rec.get_mut(24..24 + n * 4) else { return };
    let mut px: Vec<u32> = body.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect();
    compose(&mut px, w, h);
    for (c, p) in body.as_chunks_mut::<4>().0.iter_mut().zip(px) {
        *c = p.to_le_bytes();
    }
}

#[cfg(feature = "gpu")]
mod gpu {
    //! The GPU side: the shared headless device (batched 3D `_MAPTRIANGLE`
    //! draws on it too), models built lazily, the layer cache.

    use super::{State, rgba};
    use qb_gpu::scene::{Instance, Model, SceneRenderer};
    use qb_gpu::{Gpu, Target, wgpu};
    use std::sync::{Arc, Mutex};

    pub(super) struct Side {
        pub gpu: Arc<Gpu>,
        renderer: Option<SceneRenderer>,
        /// (generation, w, h, pixels)
        cache: Option<(u64, u32, u32, Vec<u32>)>,
        /// the offscreen target of the last frame size asked for, kept between frames
        target: Option<((u32, u32), Target)>,
        readback: qb_gpu::Readback,
    }

    /// `None` = not tried yet; `Some(None)` = no adapter.
    static SIDE: Mutex<Option<Option<Side>>> = Mutex::new(None);

    fn side(gpu: Arc<Gpu>) -> Side {
        Side { gpu, renderer: None, cache: None, target: None, readback: qb_gpu::Readback::default() }
    }

    /// Runs `f` with the GPU (taken on first use); `None` without an adapter,
    /// or after the device reported an error, here or in the other user of the
    /// shared device (the device is let go and the processor draws).
    pub(super) fn with<T>(f: impl FnOnce(&mut Side) -> T) -> Option<T> {
        let mut g = SIDE.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            *g = Some(Gpu::shared_headless().map(side));
        }
        if g.as_ref().and_then(Option::as_ref).is_some_and(|s| s.gpu.failed()) {
            eprintln!("qb-runtime: GPU error; the processor draws 3D from now on");
            *g = Some(None);
        }
        g.as_mut().and_then(Option::as_mut).map(f)
    }

    /// Forgets the device, so the next use takes the shared one again.
    #[cfg(test)]
    pub(super) fn reset() {
        *SIDE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Leaves the drawing to the processor, as on a computer without an adapter.
    #[cfg(test)]
    pub(super) fn turn_off() {
        *SIDE.lock().unwrap_or_else(|e| e.into_inner()) = Some(None);
    }

    /// A device of its own, for a test that breaks it: breaking the shared
    /// one would turn off the GPU for the other tests drawing on it.
    #[cfg(test)]
    pub(super) fn use_own_device() {
        *SIDE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Gpu::headless().map(|gpu| side(Arc::new(gpu))));
    }

    /// Runs `f` on the shown layer drawn by the card (kept for the next frame, not copied).
    /// Gives `f` back when it cannot draw it: no adapter, an error, a mesh too large.
    pub(super) fn layer<F: FnOnce(&[u32])>(s: &mut State, w: u32, h: u32, f: F) -> Result<(), F> {
        let mut f = Some(f);
        with(|side| draw(side, s, w, h).map(|px| f.take().map(|f| f(px))));
        f.map_or(Ok(()), Err)
    }

    fn draw<'a>(side: &'a mut Side, s: &mut State, w: u32, h: u32) -> Option<&'a [u32]> {
        let generation = s.generation;
        if side.cache.as_ref().is_none_or(|c| (c.0, c.1, c.2) != (generation, w, h)) {
            let old = side.cache.take().map(|c| c.3).unwrap_or_default();
            side.cache = Some((generation, w, h, render(side, s, w, h, old)?));
        }
        side.cache.as_ref().map(|c| c.3.as_slice())
    }

    /// Draws the layer into `px`, the pixels of an earlier one.
    fn render(side: &mut Side, s: &mut State, w: u32, h: u32, mut px: Vec<u32>) -> Option<Vec<u32>> {
        let gpu = &side.gpu;
        for d in &s.shown {
            let Some(Some(m)) = s.meshes.get_mut(d.mesh as usize - 1) else { continue };
            // (a mesh too large for the card: the processor draws the scene)
            let on_card = m.on_card.get_or_insert_with(|| Model::new(gpu, &m.model).ok()).as_mut()?;
            // _MESHSHADER: the compiled shader and its parameters
            let sh = s.shaders.get(m.shader.max(1) as usize - 1).and_then(Option::as_ref).filter(|_| m.shader > 0);
            on_card.shader = sh.map(|e| (e.compiled.clone(), e.params));
        }
        let instances: Vec<Instance> = s.placed().filter_map(|(m, transform)| Some(Instance { model: m.on_card.as_ref()?.as_ref()?, transform })).collect();
        // the target, the readback buffer and the pixel vector are reused from frame to frame
        if side.target.as_ref().is_none_or(|t| t.0 != (w, h)) {
            side.target = Some(((w, h), Target::offscreen_with_format(gpu, w, h, wgpu::TextureFormat::Bgra8Unorm)));
        }
        let (_, target) = side.target.as_mut()?;
        let renderer = side.renderer.get_or_insert_with(|| SceneRenderer::new(gpu, wgpu::TextureFormat::Bgra8Unorm));
        let frame = target.frame(gpu)?;
        // premultiplied, as what is drawn over it
        let [r, g, b, a] = rgba(s.clear).map(f64::from);
        let clear = wgpu::Color { r: r * a, g: g * a, b: b * a, a };
        renderer.render(gpu, &frame, &s.camera(), &s.lighting(), Some(clear), &instances);
        frame.present(gpu);
        let (lw, lh) = target.size();
        let Target::Offscreen { texture, .. } = &*target else { return None };
        px.resize(lw as usize * lh as usize, 0);
        let row_len = lw as usize;
        let ok = side.readback.read(gpu, texture, (0, 0, lw, lh), |j, bytes| {
            for (d, b) in px[j * row_len..(j + 1) * row_len].iter_mut().zip(bytes.as_chunks::<4>().0) {
                *d = u32::from_le_bytes(*b);
            }
        });
        // an error while drawing: the pixels are not used, and 3D turns off
        if !ok || gpu.failed() {
            return None;
        }
        // a frame above the device's texture limit was rendered smaller: scale up
        if (lw, lh) != (w, h) {
            let small = std::mem::take(&mut px);
            px = (0..w * h).map(|i| small[((i / w) * lh / h * lw + (i % w) * lw / w) as usize]).collect();
        }
        Some(px)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The 3D state is global: tests take this lock and start from a reset. The other tests
    /// that use a GPU device take it too (see `gpu_tests::Held`).
    pub(crate) static SERIAL: Mutex<()> = Mutex::new(());

    fn fresh() -> std::sync::MutexGuard<'static, ()> {
        let g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        g
    }

    #[test]
    fn handles_are_reused_and_checked() {
        let _g = fresh();
        let a = qb_3d_mesh_cube(1.0);
        let b = qb_3d_mesh_plane(2.0, 3.0);
        assert_eq!((a, b), (1, 2));
        assert_eq!(qb_3d_mesh_cube(0.0), -1);
        assert_eq!(qb_3d_mesh_plane(-1.0, 1.0), -1);
        assert_eq!(qb_3d_free_mesh(a), 0);
        assert_eq!(qb_3d_free_mesh(a), code::INVALID_HANDLE);
        assert_eq!(qb_3d_mesh_color(a, 0xFFFF_0000), code::INVALID_HANDLE);
        assert_eq!(qb_3d_draw(a, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0), code::INVALID_HANDLE);
        assert_eq!(qb_3d_mesh_cube(1.0), 1, "freed slot reused");
        assert_eq!(qb_3d_free_mesh(0), code::INVALID_HANDLE);
        assert_eq!(qb_3d_free_mesh(99), code::INVALID_HANDLE);
    }

    #[test]
    fn mesh_builder() {
        let _g = fresh();
        assert_eq!(qb_3d_mesh_vertex(0.0, 0.0, 0.0, 0.0, 0.0), code::ILLEGAL_FUNCTION_CALL, "no _MESHBEGIN");
        assert_eq!(qb_3d_mesh_end(), -1);
        qb_3d_mesh_begin();
        assert_eq!(qb_3d_mesh_end(), -1, "no triangles");
        qb_3d_mesh_begin();
        for v in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]] {
            assert_eq!(qb_3d_mesh_vertex(v[0], v[1], 0.0, v[0], v[1]), 0);
        }
        assert_eq!(qb_3d_mesh_triangle(0, 1, 3), code::ILLEGAL_FUNCTION_CALL, "vertex 3 not given");
        assert_eq!(qb_3d_mesh_triangle(0, 1, 2), 0);
        let m = qb_3d_mesh_end();
        assert_eq!(m, 1);
        assert_eq!(qb_3d_mesh_triangle(0, 1, 2), code::ILLEGAL_FUNCTION_CALL, "builder closed");
        let s = state();
        let Some(Some(mesh)) = s.meshes.first() else { panic!() };
let part = &mesh.model.parts[0];
        let verts: Vec<_> = part.verts.iter().map(|v| (v.pos, v.uv)).collect();
        assert_eq!(verts, [([0.0; 3], [0.0, 0.0]), ([1.0, 0.0, 0.0], [1.0, 0.0]), ([0.0, 1.0, 0.0], [0.0, 1.0])]);
        assert_eq!(part.idx, [0, 1, 2]);
    }

    #[test]
    fn draw_queue_moves_to_the_shown_layer_at_display() {
        let _g = fresh();
        let m = qb_3d_mesh_cube(1.0);
        assert_eq!(qb_3d_draw(m, 1.0, 2.0, 3.0, 0.0, 90.0, 0.0, 1.0, 1.0, 1.0), 0);
        assert_eq!(qb_3d_draw(m, 0.0, 0.0, f32::NAN, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0), code::ILLEGAL_FUNCTION_CALL);
        assert_eq!(queued().len(), 1);
        frame_done();
        assert_eq!((queued().len(), shown().len()), (0, 1));
        assert_eq!(shown()[0].t[..3], [1.0, 2.0, 3.0]);
        // a frame without draws clears the layer
        frame_done();
        assert!(shown().is_empty());
        // _CLEAR3D drops this frame's draws
        qb_3d_draw(m, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
        qb_3d_clear(0, 0);
        assert!(queued().is_empty());
        // freeing a mesh drops its draws
        qb_3d_draw(m, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
        frame_done();
        qb_3d_free_mesh(m);
        assert!(shown().is_empty());
    }

    #[test]
    fn camera_and_lights() {
        let _g = fresh();
        assert_eq!(qb_3d_camera(0.0, 0.0, 5.0, 0.0, 0.0, 5.0, 60.0, 0), code::ILLEGAL_FUNCTION_CALL, "eye = target");
        assert_eq!(qb_3d_camera(0.0, 0.0, 5.0, 0.0, 0.0, 0.0, 180.0, 0), code::ILLEGAL_FUNCTION_CALL);
        assert_eq!(qb_3d_camera(0.0, 0.0, 5.0, 0.0, 0.0, 0.0, 0.0, 1), code::ILLEGAL_FUNCTION_CALL);
        assert_eq!(qb_3d_camera(1.0, 2.0, 3.0, 0.0, 0.0, 0.0, 45.0, 0), 0);
        assert_eq!(qb_3d_camera_range(1.0, 0.5), code::ILLEGAL_FUNCTION_CALL);
        assert_eq!(qb_3d_camera_range(0.5, 50.0), 0);
        let c = camera();
        assert_eq!((c.eye, c.fov_or_height, c.ortho, c.near, c.far), ([1.0, 2.0, 3.0], 45.0, false, 0.5, 50.0));
        assert_eq!(qb_3d_light(3, 0.0, -1.0, 0.0, 0xFFFF_FFFF, 1.0, 0.0), -1, "bad kind");
        assert_eq!(qb_3d_light(1, 0.0, 0.0, 0.0, 0xFFFF_FFFF, 1.0, 0.0), -1, "no direction");
        let l = qb_3d_light(2, 1.0, 2.0, 3.0, 0xFF80_4020, 2.0, 5.0);
        assert_eq!(l, 1);
        let got = light(l).unwrap();
        assert_eq!((got.kind, got.v, got.intensity, got.range, got.on), (2, [1.0, 2.0, 3.0], 2.0, 5.0, true));
        assert!((got.color[0] - 128.0 / 255.0).abs() < 1e-6);
        assert_eq!(qb_3d_light_on(l, 0), 0);
        assert!(!light(l).unwrap().on);
        assert_eq!(qb_3d_free_light(l), 0);
        assert_eq!(qb_3d_light_on(l, 1), code::INVALID_HANDLE);
        assert_eq!(qb_3d_ambient(0xFFFF_FFFF, -1.0), code::ILLEGAL_FUNCTION_CALL);
    }

    #[test]
    fn load_model_rejects_non_gltf() {
        let _g = fresh();
        let dir = std::env::temp_dir().join(format!("qb3d-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let bad = dir.join("x.txt");
        std::fs::write(&bad, b"hello").unwrap();
        let p = bad.to_string_lossy().into_owned();
        assert_eq!(qb_3d_load_model(p.as_bytes()), -1);
        let missing = dir.join("missing.glb").to_string_lossy().into_owned();
        assert_eq!(qb_3d_load_model(missing.as_bytes()), -1);
        let _ = std::fs::remove_file(&bad);
    }

    /// Runs a test that draws on the graphics card, where there is one, and on the processor.
    fn both_ways(test: impl Fn()) {
        let _g = fresh();
        #[cfg(feature = "gpu")]
        {
            if qb_3d_available() == -1 {
                test();
            } else {
                eprintln!("skipped: no GPU adapter");
            }
            gpu::turn_off();
        }
        let _back = NewDevice;
        reset();
        assert_eq!(qb_3d_available(), 0);
        test();
    }

    /// The next test takes the shared device again.
    struct NewDevice;
    impl Drop for NewDevice {
        fn drop(&mut self) {
            #[cfg(feature = "gpu")]
            gpu::reset();
        }
    }

    #[test]
    fn display_draws_a_lit_cube_over_the_frame() {
        both_ways(lit_cube_over_the_frame);
    }

    fn lit_cube_over_the_frame() {
        let m = qb_3d_mesh_cube(2.0);
        assert_eq!(qb_3d_mesh_color(m, 0xFFFF_0000), 0);
        assert_eq!(qb_3d_camera(0.0, 0.0, 5.0, 0.0, 0.0, 0.0, 4.0, 1), 0);
        assert_eq!(qb_3d_ambient(0xFFFF_FFFF, 0.0), 0);
        assert_eq!(qb_3d_light(1, 0.0, 0.0, -1.0, 0xFFFF_FFFF, 1.0, 0.0), 1);
        assert_eq!(qb_3d_draw(m, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0), 0);
        // nothing shown before _DISPLAY in _DISPLAY mode
        let mut frame = vec![0xFF00_00FFu32; 32 * 32];
        frame_done();
        compose(&mut frame, 32, 32);
        let near = |a: u32, b: u32| (0..4).all(|k| ((a >> (k * 8)) & 255).abs_diff((b >> (k * 8)) & 255) <= 2);
        assert!(near(frame[16 * 32 + 16], 0xFFFF_0000), "{:08x}", frame[16 * 32 + 16]);
        assert_eq!(frame[0], 0xFF00_00FF, "outside the cube the frame shows through");
        // a capture record gets the same composition
        let mut rec = vec![0u8; 24];
        for _ in 0..32 * 32 {
            rec.extend(0xFF00_00FFu32.to_le_bytes());
        }
        apply_to_record(&mut rec, 32, 32, 4);
        let at = |i: usize| u32::from_le_bytes(rec[24 + i * 4..28 + i * 4].try_into().unwrap());
        assert!(near(at(16 * 32 + 16), 0xFFFF_0000));
        assert_eq!(at(0), 0xFF00_00FF);
        // a textured mesh built vertex by vertex covering the view
        reset();
        qb_3d_mesh_begin();
        for (x, y, u, v) in [(-2.0, 2.0, 0.0, 0.0), (2.0, 2.0, 1.0, 0.0), (2.0, -2.0, 1.0, 1.0), (-2.0, -2.0, 0.0, 1.0)] {
            qb_3d_mesh_vertex(x, y, 0.0, u, v);
        }
        qb_3d_mesh_triangle(0, 2, 1);
        qb_3d_mesh_triangle(0, 3, 2);
        let q = qb_3d_mesh_end();
        let tex = [0xFF00_FF00u32; 4];
        assert_eq!(qb_3d_mesh_texture(q, &tex, 2, 2), 0);
        qb_3d_camera(0.0, 0.0, 5.0, 0.0, 0.0, 0.0, 4.0, 1);
        qb_3d_ambient(0xFFFF_FFFF, 1.0);
        qb_3d_draw(q, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
        let mut frame = vec![0u32; 16 * 16];
        frame_done();
        compose(&mut frame, 16, 16);
        assert!(frame.iter().all(|&p| near(p, 0xFF00_FF00)), "{:08x}", frame[0]);
    }

    /// A half transparent mesh and a half transparent `_CLEAR3D` colour cover half
    /// of what is under them, and a new `_MESHCOLOR` shows on a mesh drawn before.
    #[test]
    fn half_transparent_colours_over_the_frame() {
        both_ways(half_transparent_colours);
    }

    fn half_transparent_colours() {
        let near = |a: u32, b: u32| (0..3).all(|k| ((a >> (k * 8)) & 255).abs_diff((b >> (k * 8)) & 255) <= 2);
        let m = qb_3d_mesh_plane(8.0, 8.0);
        qb_3d_camera(0.0, 5.0, 0.0, 0.0, 0.0, 0.0, 4.0, 1);
        qb_3d_ambient(0xFFFF_FFFF, 1.0);
        for (color, want) in [(0x80FF_0000, 0x0080_007F), (0x8000_FF00, 0x0000_807F), (0xFFFF_0000, 0x00FF_0000)] {
            assert_eq!(qb_3d_mesh_color(m, color), 0);
            qb_3d_draw(m, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
            frame_done();
            let mut frame = vec![0xFF00_00FFu32; 16 * 16];
            compose(&mut frame, 16, 16);
            assert!(near(frame[8 * 16 + 8], want), "{color:08x}: {:08x}", frame[8 * 16 + 8]);
        }
        qb_3d_clear(0x80FF_0000, 1);
        frame_done();
        let mut frame = vec![0xFF00_00FFu32; 16 * 16];
        compose(&mut frame, 16, 16);
        assert!(near(frame[0], 0x0080_007F), "{:08x}", frame[0]);
    }

    fn shader(src: &str) -> i32 {
        qb_3d_shader(src.as_bytes())
    }

    #[test]
    fn shader_handles_params_and_mesh_assignment() {
        let _g = fresh();
        let sh = shader("fn shade(i: ShadeIn) -> vec4<f32> { return vec4<f32>(i.params[0].xyz, 1.0); }");
        assert_eq!(sh, 1);
        assert_eq!(shader_error(), "");
        assert_eq!(qb_3d_shader_param(sh, 16, 1.0), code::ILLEGAL_FUNCTION_CALL);
        assert_eq!(qb_3d_shader_param(sh, 0, 0.5), 0);
        assert_eq!(qb_3d_shader_param(9, 0, 0.5), code::INVALID_HANDLE);
        let m = qb_3d_mesh_cube(1.0);
        assert_eq!(qb_3d_mesh_shader(m, 7), code::INVALID_HANDLE);
        assert_eq!(qb_3d_mesh_shader(m, sh), 0);
        assert_eq!(mesh_shader(m), Some(sh));
        assert_eq!(qb_3d_free_shader(sh), 0);
        assert_eq!(mesh_shader(m), Some(0), "back to the lit default");
        assert_eq!(qb_3d_free_shader(sh), code::INVALID_HANDLE);
        assert_eq!(qb_3d_mesh_shader(m, 0), 0);
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn bad_shader_reports_the_line() {
        let _g = fresh();
        assert_eq!(shader("fn shade(i: ShadeIn) -> vec4<f32> {\n  return vec4<f32>(oops);\n}"), -1);
        let e = shader_error();
        assert!(e.starts_with("line 2"), "{e}");
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn after_a_device_error_the_processor_draws() {
        let _g = fresh();
        let _d = NewDevice;
        gpu::use_own_device();
        if qb_3d_available() == 0 {
            eprintln!("skipped: no GPU adapter");
            return;
        }
        let m = qb_3d_mesh_cube(2.0);
        assert_eq!(qb_3d_draw(m, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0), 0);
        frame_done();
        // MAP_READ with MAP_WRITE is a validation error: wgpu's default handler would panic
        use qb_gpu::wgpu;
        gpu::with(|s| {
            s.gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 4,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::MAP_WRITE,
                mapped_at_creation: false,
            })
        });
        assert_eq!(qb_3d_available(), 0);
        // the shown draw is still there
        let mut px = vec![0xFF10_2030u32; 16 * 16];
        compose(&mut px, 16, 16);
        assert_ne!(px[8 * 16 + 8], 0xFF10_2030);
        assert_eq!(px[0], 0xFF10_2030);
        // the shared device the other tests draw on is not the broken one
        assert!(qb_gpu::Gpu::shared_headless().is_none_or(|g| !g.failed()));
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn shaded_mesh_in_the_layer() {
        let _g = fresh();
        if qb_3d_available() == 0 {
            eprintln!("skipped: no GPU adapter");
            return;
        }
        let sh = shader("fn shade(i: ShadeIn) -> vec4<f32> { return vec4<f32>(i.params[0].xyz, 1.0); }");
        for (k, v) in [0.0f32, 1.0, 0.0].iter().enumerate() {
            qb_3d_shader_param(sh, k as i32, *v);
        }
        let m = qb_3d_mesh_cube(2.0);
        qb_3d_mesh_shader(m, sh);
        qb_3d_camera(0.0, 0.0, 5.0, 0.0, 0.0, 0.0, 4.0, 1);
        qb_3d_draw(m, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
        frame_done();
        let mut frame = vec![0xFF00_0000u32; 16 * 16];
        compose(&mut frame, 16, 16);
        assert_eq!(frame[8 * 16 + 8] & 0x00FF_FFFF, 0x0000_FF00);
        // a new parameter value shows on the next composition
        qb_3d_shader_param(sh, 2, 1.0);
        let mut frame = vec![0xFF00_0000u32; 16 * 16];
        compose(&mut frame, 16, 16);
        assert_eq!(frame[8 * 16 + 8] & 0x00FF_FFFF, 0x0000_FFFF);
    }
}