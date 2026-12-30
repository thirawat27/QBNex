//! Draws the scenes of [`qb_scene`] on the graphics card.
//!
//! - [`Model`]: a [`qb_scene::Model`] in buffers and textures of the card.
//! - [`Shader`]: the text of a `_SHADER`.
//! - [`SceneRenderer`]: draws [`Instance`]s with a [`Camera`] and a depth
//!   buffer, Lambert diffuse:
//!   `base × texture × (ambient + Σ max(n·l, 0) × colour × intensity × atten)`,
//!   point attenuation `1 / (1 + (d/range)²)` (`range <= 0`: `1/d²`).
//!
//! `qb_scene::soft` draws the same picture without a card: what changes here changes there.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use bytemuck::{Pod, Zeroable};
use glam::Mat4;
pub use qb_scene::{Image, Light, Lighting, LoadError, MAX_LIGHTS, Material, MeshVertex, compute_normals, transform};
use wgpu::util::DeviceExt;

use crate::three::Camera;
use crate::{Frame, Gpu};

/// One drawable piece of a model.
pub struct Part {
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    pub index_count: u32,
    pub material: Material,
    /// Node transform within the model (glTF node tree).
    pub local: Mat4,
}

/// A model on the graphics card.
pub struct Model {
    pub parts: Vec<Part>,
    textures: Vec<wgpu::TextureView>,
    /// `_MESHSHADER`: the shader and its 16 `_SHADERPARAM` values (`None`: lit).
    pub shader: Option<(Arc<Shader>, [f32; 16])>,
}

impl Model {
    /// Copies `model` to the card. An error for a part too large for it: wgpu ends the
    /// program over a buffer above the device's limit.
    pub fn new(gpu: &Gpu, model: &qb_scene::Model) -> Result<Model, LoadError> {
        let max = gpu.device.limits().max_buffer_size;
        let buffer = |label, contents: &[u8], usage| gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let mut parts = Vec::with_capacity(model.parts.len());
        for p in &model.parts {
            let (verts, idx): (&[u8], &[u8]) = (bytemuck::cast_slice(&p.verts), bytemuck::cast_slice(&p.idx));
            if verts.len().max(idx.len()) as u64 > max {
                return Err(LoadError(format!("a mesh of {} vertices and {} indices is too large for the GPU", p.verts.len(), p.idx.len())));
            }
            parts.push(Part {
                vbuf: buffer("qb-gpu model vertices", verts, wgpu::BufferUsages::VERTEX),
                ibuf: buffer("qb-gpu model indices", idx, wgpu::BufferUsages::INDEX),
                index_count: p.idx.len() as u32,
                material: p.material.clone(),
                local: p.local,
            });
        }
        Ok(Model { parts, textures: model.images.iter().map(|i| upload(gpu, i)).collect(), shader: None })
    }

    /// `_MESHCOLOR`: every part's base colour.
    pub fn set_color(&mut self, color: [f32; 4]) {
        for p in &mut self.parts {
            p.material.base_color = color;
        }
    }
}

/// The per-frame uniform: camera and the first [`MAX_LIGHTS`] lights.
fn frame_uniform(view_proj: Mat4, lighting: &Lighting) -> FrameUniform {
    let mut fu = FrameUniform {
        view_proj: view_proj.to_cols_array(),
        ambient: [lighting.ambient[0], lighting.ambient[1], lighting.ambient[2], 0.0],
        count: [lighting.lights.len().min(MAX_LIGHTS) as u32, 0, 0, 0],
        lights: [GpuLight::zeroed(); MAX_LIGHTS],
    };
    for (slot, l) in fu.lights.iter_mut().zip(&lighting.lights) {
        *slot = match *l {
            Light::Directional { direction, color, intensity } => GpuLight {
                pos: [direction.x, direction.y, direction.z, 0.0],
                color: [color[0] * intensity, color[1] * intensity, color[2] * intensity, 0.0],
            },
            Light::Point { position, color, intensity, range } => GpuLight {
                pos: [position.x, position.y, position.z, 1.0],
                color: [color[0] * intensity, color[1] * intensity, color[2] * intensity, range],
            },
        };
    }
    fu
}

fn upload(gpu: &Gpu, img: &Image) -> wgpu::TextureView {
    // short data padded, oversized images scaled down to the device limit
    let (texels, w, h) = crate::fit_texture(img.rgba.as_chunks::<4>().0, img.width, img.height, gpu.max_texture_size());
    // (fit_texture gives at least 1x1 and exactly w*h pixels)
    let tex = crate::rgba_texture(gpu, "qb-gpu model texture", w, h, texels.as_flattened());
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

/// One model drawn with a world transform.
#[derive(Clone, Copy)]
pub struct Instance<'a> {
    pub model: &'a Model,
    pub transform: Mat4,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuLight {
    /// xyz direction or position, w: 0 directional, 1 point
    pos: [f32; 4],
    /// rgb × intensity, w: range
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameUniform {
    view_proj: [f32; 16],
    ambient: [f32; 4],
    /// x: light count
    count: [u32; 4],
    lights: [GpuLight; MAX_LIGHTS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawUniform {
    model: [f32; 16],
    normal: [f32; 16],
    base: [f32; 4],
    /// `_SHADERPARAM` values 0..15
    params: [f32; 16],
}

/// Shader text before the user's code: bindings, vertex stage, `ShadeIn`,
/// the lighting helper and the default `shade`.
const PRELUDE: &str = r#"
struct Light { pos: vec4<f32>, color: vec4<f32> };
struct FrameU {
    view_proj: mat4x4<f32>,
    ambient: vec4<f32>,
    count: vec4<u32>,
    lights: array<Light, 8>,
};
struct DrawU { model: mat4x4<f32>, normal: mat4x4<f32>, base: vec4<f32>, params: array<vec4<f32>, 4> };

@group(0) @binding(0) var<uniform> fu: FrameU;
@group(1) @binding(0) var<uniform> du: DrawU;
@group(2) @binding(0) var tex: texture_2d<f32>;
@group(2) @binding(1) var smp: sampler;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>) -> Out {
    var o: Out;
    let w = du.model * vec4<f32>(pos, 1.0);
    o.clip = fu.view_proj * w;
    o.world = w.xyz;
    o.normal = (du.normal * vec4<f32>(normal, 0.0)).xyz;
    o.uv = uv;
    return o;
}

/// What a `_SHADER` sees for one pixel.
struct ShadeIn {
    world: vec3<f32>,   // position in the world
    normal: vec3<f32>,  // unit normal, facing the camera
    uv: vec2<f32>,      // texture coordinate
    base: vec4<f32>,    // _MESHCOLOR x texture
    light: vec3<f32>,   // ambient + lights (Lambert) at this pixel
    params: array<vec4<f32>, 4>, // _SHADERPARAM 0..15 (params[i / 4][i % 4])
};

/// The default shading: base colour lit.
fn shade_lit(i: ShadeIn) -> vec4<f32> {
    return vec4<f32>(i.base.rgb * i.light, i.base.a);
}

fn lighting(n: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    var light = fu.ambient.rgb;
    for (var i = 0u; i < fu.count.x; i = i + 1u) {
        let l = fu.lights[i];
        var dir: vec3<f32>;
        var att = 1.0;
        if (l.pos.w < 0.5) {
            dir = -normalize(l.pos.xyz);
        } else {
            let d = l.pos.xyz - world;
            let dist = length(d);
            dir = d / max(dist, 1e-6);
            if (l.color.w > 0.0) {
                let k = dist / l.color.w;
                att = 1.0 / (1.0 + k * k);
            } else {
                att = 1.0 / max(dist * dist, 1e-6);
            }
        }
        light = light + max(dot(n, dir), 0.0) * l.color.rgb * att;
    }
    return light;
}
"#;

/// The variables of [`PRELUDE`] with a binding.
const BINDINGS: [&str; 4] = ["fu", "du", "tex", "smp"];

const EPILOGUE: &str = r#"
@fragment
fn fs(o: Out, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var n = normalize(o.normal);
    if (!front) { n = -n; }
    let base = du.base * textureSample(tex, smp, o.uv);
    let i = ShadeIn(o.world, n, o.uv, base, lighting(n, o.world), du.params);
    return shade(i);
}
"#;

const DEFAULT_SHADE: &str = "fn shade(i: ShadeIn) -> vec4<f32> { return shade_lit(i); }\n";

/// Lines of shader text before the user's first line.
fn prelude_lines() -> u32 {
    PRELUDE.matches('\n').count() as u32
}

static NEXT_SHADER: AtomicU64 = AtomicU64::new(1);

/// A compiled `_SHADER`: user WGSL that defines
/// `fn shade(i: ShadeIn) -> vec4<f32>`, called for every pixel of the meshes
/// that use it. `ShadeIn` gives the world position, the normal, the texture
/// coordinate, the base colour (mesh colour × texture), the light arriving
/// there and the 16 `_SHADERPARAM` values; `shade_lit(i)` is the default
/// look. Checked with naga when compiled, so a bad shader is an error message,
/// never a GPU validation panic.
#[derive(Debug)]
pub struct Shader {
    id: u64,
    source: String,
}

/// Why a shader did not compile: position in the user's text (line 0 when
/// the problem is not at one place of it) and naga's message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderError {
    pub line: u32,
    pub column: u32,
    pub message: String,
}

impl std::fmt::Display for ShaderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.line > 0 {
            write!(f, "line {}, column {}: {}", self.line, self.column, self.message)
        } else {
            f.write_str(&self.message)
        }
    }
}

impl std::error::Error for ShaderError {}

impl Shader {
    /// Compiles and validates user WGSL. Pure CPU (no GPU needed).
    pub fn compile(user: &str) -> Result<Shader, ShaderError> {
        if !user.contains("fn shade") {
            return Err(ShaderError { line: 0, column: 0, message: "the shader must define fn shade(i: ShadeIn) -> vec4<f32>".into() });
        }
        let source = format!("{PRELUDE}{user}\n{EPILOGUE}");
        let user_lines = user.matches('\n').count() as u32 + 1;
        let place = |loc: Option<naga::SourceLocation>, message: String| {
            let (off, l) = (prelude_lines(), loc.map_or(0, |l| l.line_number));
            if l > off && l <= off + user_lines {
                ShaderError { line: l - off, column: loc.map_or(0, |l| l.line_position), message }
            } else {
                ShaderError {
                    line: 0,
                    column: 0,
                    message: format!("{message} (check that shade takes ShadeIn and returns vec4<f32>, and that no name clashes with ShadeIn, shade_lit, lighting, vs or fs)"),
                }
            }
        };
        let module = naga::front::wgsl::parse_str(&source).map_err(|e| place(e.location(&source), e.message().to_string()))?;
        // The pipeline layout has the prelude's bindings only. A shader with a binding
        // or an override of its own passes naga and fails when the pipeline is made,
        // which loses the device instead of returning an error here.
        let own = |v: &naga::GlobalVariable| v.binding.is_some() && !v.name.as_deref().is_some_and(|n| BINDINGS.contains(&n));
        if !module.overrides.is_empty() || module.global_variables.iter().any(|(_, v)| own(v)) {
            return Err(ShaderError { line: 0, column: 0, message: "a shader cannot declare @group/@binding variables or overrides of its own".into() });
        }
        let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty());
        v.validate(&module).map_err(|e| {
            let mut msg = e.as_inner().to_string();
            let mut src = std::error::Error::source(e.as_inner());
            while let Some(s) = src {
                msg.push_str(": ");
                msg.push_str(&s.to_string());
                src = s.source();
            }
            place(e.location(&source), msg)
        })?;
        Ok(Shader { id: NEXT_SHADER.fetch_add(1, Ordering::Relaxed), source })
    }

    fn default_lit() -> Shader {
        Shader { id: 0, source: format!("{PRELUDE}{DEFAULT_SHADE}\n{EPILOGUE}") }
    }
}

/// Lit renderer for one colour format.
///
/// Draws are batched: all per-draw uniforms of a frame go into one
/// buffer bound with dynamic offsets, texture bind groups are shared by every
/// draw using the same texture, and pipeline/buffer changes are only issued
/// when they differ from the previous draw.
pub struct SceneRenderer {
    format: wgpu::TextureFormat,
    pipeline_layout: wgpu::PipelineLayout,
    frame_layout: wgpu::BindGroupLayout,
    draw_layout: wgpu::BindGroupLayout,
    tex_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    white: wgpu::TextureView,
    default_shader: Arc<Shader>,
    /// by shader id, with the shader each is for (see [`SceneRenderer::ensure_pipelines`])
    pipelines: HashMap<u64, (Weak<Shader>, wgpu::RenderPipeline)>,
    draw_buf: Option<(wgpu::Buffer, u64)>,
    depth: Option<(wgpu::TextureView, u32, u32)>,
    /// Draw calls of the last [`SceneRenderer::render`].
    pub last_draw_calls: u32,
}

impl SceneRenderer {
    pub fn new(gpu: &Gpu, target_format: wgpu::TextureFormat) -> SceneRenderer {
        let d = &gpu.device;
        let frame_layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("qb-gpu scene frame"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let draw_layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("qb-gpu scene draw"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<DrawUniform>() as u64),
                },
                count: None,
            }],
        });
        let tex_layout = crate::texture_layout(d, "qb-gpu scene texture");

        let pipeline_layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("qb-gpu scene"),
            bind_group_layouts: &[Some(&frame_layout), Some(&draw_layout), Some(&tex_layout)],
            immediate_size: 0,
        });
        let sampler = d.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("qb-gpu scene"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let white = upload(gpu, &Image { width: 1, height: 1, rgba: vec![255; 4] });
        SceneRenderer {
            format: target_format,
            pipeline_layout,
            frame_layout,
            draw_layout,
            tex_layout,
            sampler,
            white,
            default_shader: Arc::new(Shader::default_lit()),
            pipelines: HashMap::new(),
            draw_buf: None,
            depth: None,
            last_draw_calls: 0,
        }
    }

    fn ensure_pipeline(&mut self, gpu: &Gpu, shader: &Arc<Shader>) {
        if self.pipelines.contains_key(&shader.id) {
            return;
        }
        let d = &gpu.device;
        let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("qb-gpu scene"),
            source: wgpu::ShaderSource::Wgsl(shader.source.as_str().into()),
        });
        let p = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("qb-gpu scene"),
            layout: Some(&self.pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<MeshVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: self.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(crate::depth_test(true, wgpu::CompareFunction::Less)),

            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        self.pipelines.insert(shader.id, (Arc::downgrade(shader), p));
    }

    fn depth_view(&mut self, gpu: &Gpu, w: u32, h: u32) {
        if self.depth.as_ref().is_none_or(|d| d.1 != w || d.2 != h) {
            let t = crate::depth_texture(gpu, "qb-gpu scene depth", w, h);

            self.depth = Some((t.create_view(&wgpu::TextureViewDescriptor::default()), w, h));
        }
    }

    /// Pipelines of the default shader and of every shader `instances` use; those of
    /// shaders freed since the last frame go.
    fn ensure_pipelines(&mut self, gpu: &Gpu, instances: &[Instance]) {
        self.pipelines.retain(|_, (shader, _)| shader.strong_count() > 0);
        let mut shaders = vec![self.default_shader.clone()];
        for inst in instances {
            if let Some((s, _)) = &inst.model.shader
                && !shaders.iter().any(|x| x.id == s.id)
            {
                shaders.push(s.clone());
            }
        }
        for s in &shaders {
            self.ensure_pipeline(gpu, s);
        }
    }

    /// Draws `instances` into `frame` (`clear`: colour to clear to first; depth is always cleared).
    pub fn render(&mut self, gpu: &Gpu, frame: &Frame, camera: &Camera, lighting: &Lighting, clear: Option<wgpu::Color>, instances: &[Instance]) {
        let aspect = frame.width.max(1) as f32 / frame.height.max(1) as f32;
        let fu = frame_uniform(camera.view_proj(aspect), lighting);
        let default_id = self.default_shader.id;
        self.ensure_pipelines(gpu, instances);
        self.depth_view(gpu, frame.width, frame.height);
        // all per-draw uniforms in one buffer (dynamic offsets)
        let d = &gpu.device;
        let size = std::mem::size_of::<DrawUniform>() as u64;
        let align = u64::from(d.limits().min_uniform_buffer_offset_alignment);
        let stride = size.div_ceil(align) * align;
        struct One<'a> {
            part: &'a Part,
            view: &'a wgpu::TextureView,
            shader: u64,
        }
        let mut draws: Vec<One> = Vec::new();
        let mut bytes: Vec<u8> = Vec::new();
        for inst in instances {
            let (shader, params) = match &inst.model.shader {
                Some((s, p)) => (s.id, *p),
                None => (default_id, [0.0; 16]),
            };
            for part in &inst.model.parts {
                let m = inst.transform * part.local;
                let nm = Mat4::from_mat3(qb_scene::normal_matrix(m));
                let du = DrawUniform { model: m.to_cols_array(), normal: nm.to_cols_array(), base: part.material.base_color, params };
                bytes.extend_from_slice(bytemuck::bytes_of(&du));
                bytes.resize(bytes.len() + (stride - size) as usize, 0);
                let view = part.material.texture.and_then(|i| inst.model.textures.get(i)).unwrap_or(&self.white);
                draws.push(One { part, view, shader });
            }
        }
        let fbuf = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("qb-gpu scene frame"),
            contents: bytemuck::bytes_of(&fu),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let fgroup = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("qb-gpu scene frame"),
            layout: &self.frame_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: fbuf.as_entire_binding() }],
        });
        let need = (bytes.len() as u64).max(stride);
        if self.draw_buf.as_ref().is_none_or(|b| b.1 < need) {
            let cap = need.next_power_of_two();
            let buf = d.create_buffer(&wgpu::BufferDescriptor {
                label: Some("qb-gpu scene draws"),
                size: cap,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.draw_buf = Some((buf, cap));
        }
        let draw_buf = &self.draw_buf.as_ref().expect("draw buffer").0;
        if !bytes.is_empty() {
            gpu.queue.write_buffer(draw_buf, 0, &bytes);
        }
        let dgroup = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("qb-gpu scene draws"),
            layout: &self.draw_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: draw_buf, offset: 0, size: wgpu::BufferSize::new(size) }),
            }],
        });
        // one texture bind group per distinct texture
        let mut tex_groups: HashMap<*const wgpu::TextureView, wgpu::BindGroup> = HashMap::new();
        for dr in &draws {
            tex_groups.entry(std::ptr::from_ref(dr.view)).or_insert_with(|| {
                d.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("qb-gpu scene texture"),
                    layout: &self.tex_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(dr.view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    ],
                })
            });
        }
        let depth = &self.depth.as_ref().expect("depth").0;
        let mut enc = d.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("qb-gpu scene") });
        let mut calls = 0u32;
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("qb-gpu scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &frame.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &fgroup, &[]);
            let (mut cur_shader, mut cur_view, mut cur_part) = (u64::MAX, std::ptr::null(), std::ptr::null());
            for (k, dr) in draws.iter().enumerate() {
                if dr.shader != cur_shader {
                    pass.set_pipeline(&self.pipelines[&dr.shader].1);
                    cur_shader = dr.shader;
                }
                let v = std::ptr::from_ref(dr.view);
                if v != cur_view {
                    pass.set_bind_group(2, &tex_groups[&v], &[]);
                    cur_view = v;
                }
                let p = std::ptr::from_ref(dr.part);
                if p != cur_part {
                    pass.set_vertex_buffer(0, dr.part.vbuf.slice(..));
                    pass.set_index_buffer(dr.part.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    cur_part = p;
                }
                pass.set_bind_group(1, &dgroup, &[(k as u64 * stride) as u32]);
                pass.draw_indexed(0..dr.part.index_count, 0, 0..1);
                calls += 1;
            }
        }
        gpu.queue.submit([enc.finish()]);
        self.last_draw_calls = calls;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    /// A program that compiles, uses and frees shaders all the time keeps the pipelines of
    /// those it still has, not of all it ever had.
    #[test]
    fn pipelines_of_freed_shaders_are_dropped() {
        let _one = crate::tests::one_device();
        let Some(g) = Gpu::headless() else {
            eprintln!("skipped: no GPU adapter");
            return;
        };
        let mut t = crate::Target::offscreen(&g, 8, 8);
        let mut r = SceneRenderer::new(&g, t.format());
        let cam = Camera::orthographic(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, 4.0);
        let mut cube = Model::new(&g, &qb_scene::Model::cube(1.0, Material::default())).expect("model");
        for k in 0..5 {
            let sh = Shader::compile(&format!("fn shade(i: ShadeIn) -> vec4<f32> {{ return vec4<f32>({k}.0, 0.0, 0.0, 1.0); }}")).expect("shader");
            cube.shader = Some((Arc::new(sh), [0.0; 16]));
            let f = t.frame(&g).expect("frame");
            r.render(&g, &f, &cam, &Lighting::default(), None, &[Instance { model: &cube, transform: Mat4::IDENTITY }]);
            f.present(&g);
            // the default look and the shader in use
            assert_eq!(r.pipelines.len(), 2, "after shader {k}");
        }
    }
}
