//! Draws a 2D picture from rectangles: filled ones and parts of images.
//!
//! The runtime's hardware images (`gfx::canvas`) are drawn with it. The caller
//! gives rectangles in drawing order, grouped into [`Run`]s that share a texture
//! and a way of blending; each run is one instanced draw call. The picture goes to
//! a texture of its own size, which [`crate::blit::Blitter::draw_view`] then scales
//! into the window like a frame of pixels. Textures are kept by the caller's id and
//! dropped when no picture has used them for a while.

use crate::Gpu;
use std::collections::HashMap;

/// One rectangle of the picture.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Quad {
    /// x, y, width, height in pixels of the picture.
    pub rect: [i32; 4],
    /// x, y, width, height in pixels of the texture (a negative width or height: the
    /// same part, turned over). A pixel outside the texture is not drawn.
    pub src: [i32; 4],
    /// Which way the middle pixel goes that falls between two source pixels: 1 takes the
    /// later column, 2 the later row.
    pub mid: u32,
    /// Multiplied with the texture: red, green, blue, alpha.
    pub color: [u8; 4],
}

/// An image of pixels `0xAARRGGBB`. The same id always means the same pixels.
#[derive(Debug, Clone, Copy)]
pub struct Texels<'a> {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub px: &'a [u32],
}

/// Rectangles that follow each other with one texture.
#[derive(Debug, Clone, Copy)]
pub struct Run<'a> {
    /// `None`: plain colour.
    pub tex: Option<Texels<'a>>,
    /// Mix with what is below by alpha, else replace it.
    pub blend: bool,
    /// Index of the first rectangle and their number.
    pub first: u32,
    pub count: u32,
}

const SHADER: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(0) var<uniform> size: vec4<f32>;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) rect: vec4<i32>,
    @location(1) @interpolate(flat) src: vec4<i32>,
    @location(2) @interpolate(flat) mid: u32,
    @location(3) @interpolate(flat) color: vec4<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32, @location(0) rect: vec4<i32>, @location(1) src: vec4<i32>, @location(2) mid: u32, @location(3) color: vec4<f32>) -> Out {
    let c = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let p = vec2<f32>(rect.xy) + c * vec2<f32>(rect.zw);
    var o: Out;
    o.pos = vec4<f32>(p.x / size.x * 2.0 - 1.0, 1.0 - p.y / size.y * 2.0, 0.0, 1.0);
    o.rect = rect;
    o.src = src;
    o.mid = mid;
    o.color = color;
    return o;
}

// The source pixel for pixel `at` of `n`, when `m` source pixels are spread over them: the
// first and the last pixel take the first and the last source pixel, the others the
// nearest. In whole numbers, as pixels on the edge between two source pixels are common.
fn source(at: i32, n: i32, m: i32, up: bool) -> i32 {
    if n == 1 { return 0; }
    let last = u32(n - 1);
    let k = select(u32(at), last - u32(at), m < 0);
    let p = k * u32(abs(m));
    let q = i32(p / last);
    if p % last != 0u || 2u * k < last || (2u * k == last && up) { return q; }
    return q - 1;
}

@fragment
fn fs(o: Out) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(o.pos.xy)) - o.rect.xy;
    let t = o.src.xy + vec2<i32>(source(p.x, o.rect.z, o.src.z, (o.mid & 1u) != 0u), source(p.y, o.rect.w, o.src.w, (o.mid & 2u) != 0u));
    let size = vec2<i32>(textureDimensions(tex));
    if any(t < vec2<i32>(0)) || any(t >= size) { discard; }
    return textureLoad(tex, t, 0) * o.color;
}
"#;

/// A texture no picture used for this many pictures goes.
const KEEP: u64 = 240;

/// Most graphics memory the kept textures may hold. An image redrawn by the
/// processor every frame gets a new id each time; kept for `KEEP` pictures, a
/// full-screen one would fill gigabytes. Past this, the textures the last picture
/// did not use go first, the oldest first.
const KEEP_BYTES: u64 = 256 << 20;

struct Kept {
    group: wgpu::BindGroup,
    used: u64,
    bytes: u64,
}

struct Picture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    w: u32,
    h: u32,
}

/// The renderer, its textures and the picture it drew last.
pub struct Canvas {
    /// with blending, without
    pipelines: [wgpu::RenderPipeline; 2],
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    size_group: wgpu::BindGroup,
    white: wgpu::BindGroup,
    quads: wgpu::Buffer,
    kept: HashMap<u64, Kept>,
    count: u64,
    picture: Option<Picture>,
}

fn upload(gpu: &Gpu, t: Texels) -> wgpu::TextureView {
    let size = wgpu::Extent3d { width: t.w, height: t.h, depth_or_array_layers: 1 };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("qb-gpu canvas image"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        bytemuck::cast_slice(t.px),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(t.w * 4), rows_per_image: Some(t.h) },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// Drops kept textures, oldest first, until they hold at most `budget` bytes;
/// those picture `now` used stay whatever they take.
fn trim_kept<V: KeptSize>(kept: &mut HashMap<u64, V>, now: u64, budget: u64) {
    let mut total: u64 = kept.values().map(KeptSize::bytes).sum();
    if total <= budget {
        return;
    }
    let mut old: Vec<(u64, u64, u64)> = kept.iter().filter(|(_, k)| k.used() < now).map(|(&id, k)| (k.used(), id, k.bytes())).collect();
    old.sort_unstable();
    for (_, id, bytes) in old {
        if total <= budget {
            break;
        }
        kept.remove(&id);
        total -= bytes;
    }
}

/// What [`trim_kept`] needs of a kept texture (a trait, so it can be tested
/// without a GPU).
trait KeptSize {
    fn used(&self) -> u64;
    fn bytes(&self) -> u64;
}

impl KeptSize for Kept {
    fn used(&self) -> u64 {
        self.used
    }
    fn bytes(&self) -> u64 {
        self.bytes
    }
}

fn quad_buffer(gpu: &Gpu, n: usize) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("qb-gpu canvas"),
        size: (n * size_of::<Quad>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Canvas {
    pub fn new(gpu: &Gpu) -> Canvas {
        let d = &gpu.device;
        let module = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("qb-gpu canvas"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("qb-gpu canvas image"),
            entries: &[crate::fragment_texture_entry(0)],
        });
        let size_layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("qb-gpu canvas size"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("qb-gpu canvas"),
            bind_group_layouts: &[Some(&layout), Some(&size_layout)],
            immediate_size: 0,
        });
        // (the picture is shown opaque: only its colours are mixed)
        let mix = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = |blend: Option<wgpu::BlendState>| {
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("qb-gpu canvas"),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Quad>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![0 => Sint32x4, 1 => Sint32x4, 2 => Uint32, 3 => Unorm8x4],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Bgra8Unorm, blend, write_mask: wgpu::ColorWrites::COLOR })],
                }),
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipelines = [pipeline(Some(wgpu::BlendState { color: mix, alpha: mix })), pipeline(None)];
        let uniform = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qb-gpu canvas size"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let size_group = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("qb-gpu canvas size"),
            layout: &size_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
        });
        let white = image_group(gpu, &layout, Texels { id: 0, w: 1, h: 1, px: &[u32::MAX] });
        Canvas { pipelines, layout, uniform, size_group, white, quads: quad_buffer(gpu, 1024), kept: HashMap::new(), count: 0, picture: None }
    }

    /// Draws a `w`×`h` picture: `runs` of `quads`, in order, on black. Its view.
    pub fn render(&mut self, gpu: &Gpu, w: u32, h: u32, quads: &[Quad], runs: &[Run]) -> &wgpu::TextureView {
        self.count += 1;
        if self.picture.as_ref().is_none_or(|p| (p.w, p.h) != (w, h)) {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("qb-gpu canvas picture"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            self.picture = Some(Picture { texture, view, w, h });
        }
        if size_of_val(quads) > self.quads.size() as usize {
            self.quads = quad_buffer(gpu, quads.len().next_power_of_two());
        }
        if !quads.is_empty() {
            gpu.queue.write_buffer(&self.quads, 0, bytemuck::cast_slice(quads));
        }
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::cast_slice(&[w as f32, h as f32, 0.0, 0.0]));
        for t in runs.iter().filter_map(|r| r.tex) {
            let now = self.count;
            self.kept
                .entry(t.id)
                .or_insert_with(|| Kept { group: image_group(gpu, &self.layout, t), used: now, bytes: u64::from(t.w) * u64::from(t.h) * 4 })
                .used = now;
        }
        let view = &self.picture.as_ref().expect("made above").view;
        let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("qb-gpu canvas") });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("qb-gpu canvas"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(1, &self.size_group, &[]);
            pass.set_vertex_buffer(0, self.quads.slice(..));
            for r in runs.iter().filter(|r| r.count > 0) {
                pass.set_pipeline(&self.pipelines[usize::from(!r.blend)]);
                let group = r.tex.and_then(|t| self.kept.get(&t.id)).map_or(&self.white, |k| &k.group);
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..4, r.first..r.first + r.count);
            }
        }
        gpu.queue.submit([enc.finish()]);
        let now = self.count;
        self.kept.retain(|_, k| now - k.used < KEEP);
        trim_kept(&mut self.kept, now, KEEP_BYTES);
        view
    }

    /// The last picture as pixels `0xAARRGGBB` (tests).
    pub fn read(&self, gpu: &Gpu) -> Option<Vec<u32>> {
        let p = self.picture.as_ref()?;
        let t = crate::Target::Offscreen { texture: p.texture.clone(), width: p.w, height: p.h, format: wgpu::TextureFormat::Bgra8Unorm };
        t.read_pixels(gpu)
    }
}

fn image_group(gpu: &Gpu, layout: &wgpu::BindGroupLayout, t: Texels) -> wgpu::BindGroup {
    let view = upload(gpu, t);
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("qb-gpu canvas image"),
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct K(u64, u64);
    impl KeptSize for K {
        fn used(&self) -> u64 {
            self.0
        }
        fn bytes(&self) -> u64 {
            self.1
        }
    }

    /// Over the budget the oldest textures go first, and those the last picture
    /// used stay even when they alone are over it.
    #[test]
    fn kept_textures_stay_within_the_budget() {
        let mut kept: HashMap<u64, K> = HashMap::from([(1, K(5, 40)), (2, K(7, 40)), (3, K(9, 40)), (4, K(10, 40))]);
        trim_kept(&mut kept, 10, 100);
        let mut left: Vec<u64> = kept.keys().copied().collect();
        left.sort_unstable();
        assert_eq!(left, [3, 4]);
        let mut big: HashMap<u64, K> = HashMap::from([(1, K(10, 500)), (2, K(3, 1))]);
        trim_kept(&mut big, 10, 100);
        assert_eq!(big.len(), 1);
        assert!(big.contains_key(&1));
    }
}