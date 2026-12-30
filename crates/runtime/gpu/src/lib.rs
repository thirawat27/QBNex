//! `qb-gpu` — GPU backend for QBNex, on wgpu (Vulkan / OpenGL / DX12 /
//! Metal / WebGPU). Pure Rust. Which one is used: [`choice`].
//!
//! - [`Gpu`]: instance, adapter, device and queue. [`Gpu::headless`] picks a
//!   hardware adapter or the platform's software one (WARP, llvmpipe, ...)
//!   and returns `None` when there is no adapter at all, so tests and
//!   tools can skip cleanly. [`Gpu::shared_headless`] is one such device
//!   shared by the whole process.
//! - [`Target`]: where frames go — an offscreen texture (readable back with
//!   [`Target::read_rgba`]) or a winit window surface.
//! - [`blit::Blitter`]: presents the software framebuffer the runtime draws
//!   (`u32` pixels `0xAARRGGBB`, i.e. BGRA bytes) scaled into a rectangle
//!   of the target.
//! - [`canvas::Canvas`]: draws a 2D picture from rectangles (hardware images).
//! - [`maptri::MapTriangle3d`]: draws 3D `_MAPTRIANGLE`s.
//! - [`scene::SceneRenderer`]: draws lit models (`_MESH`, `_LOADMODEL`) seen from a
//!   perspective or orthographic [`three::Camera`].
//!
//! The CPU renderer stays the reference: the GPU path presents its pixels
//! unchanged (offscreen targets use a non-sRGB format, so values round-trip).

pub mod blit;
pub mod canvas;
pub mod choice;
pub mod maptri;
pub mod scene;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use choice::Choice;
pub use glam;
pub use qb_scene::camera as three;
pub use wgpu;

/// GPU context.
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// Set by the first wgpu error on the device (see [`Gpu::failed`]).
    failed: Arc<AtomicBool>,
}

#[derive(Debug)]
pub struct GpuError(pub String);

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "qb-gpu: {}", self.0)
    }
}

impl std::error::Error for GpuError {}

/// What wgpu and the drivers it opens load by name (measured with NVIDIA's and
/// AMD's drivers).
#[cfg(windows)]
const SYSTEM_LIBRARIES: [&str; 14] = [
    "d3d12.dll", "D3D12Core.dll", "dxgi.dll", "d3dcompiler_47.dll", "D3DSCache.dll", "vulkan-1.dll",
    "bcrypt.dll", "cryptsp.dll", "profapi.dll", "sspicli.dll", "userenv.dll", "version.dll", "winmm.dll", "wtsapi32.dll",
];

fn instance(backends: wgpu::Backends, window: Option<&Arc<winit::window::Window>>) -> wgpu::Instance {
    #[cfg(windows)]
    qb_ffi::keep_system_libraries(&SYSTEM_LIBRARIES);
    let desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        display: window.map(|w| Box::new(w.clone()) as Box<dyn wgpu::wgt::WgpuHasDisplayHandle>),
        ..desc
    })
}

/// `QB_GPU_FALLBACK=1`: use the software adapter only.
fn fallback_forced() -> bool {
    std::env::var("QB_GPU_FALLBACK").is_ok_and(|v| v == "1")
}

/// The process's one instance and adapter, made on first use.
///
/// Creating a Vulkan instance or enumerating adapters makes the Vulkan loader
/// load and unload driver libraries; doing it while another thread uses a
/// device crashed that thread inside the loader (seen with Mesa's lavapipe).
/// So it happens once, and every [`Gpu`] gets its own device on the shared
/// adapter. `QB_GPU` and `QB_GPU_FALLBACK=1` (read then) pick the interface and the
/// software adapter, see [`choice`].
fn shared() -> Option<(wgpu::Instance, wgpu::Adapter)> {
    static SHARED: std::sync::OnceLock<Option<(wgpu::Instance, wgpu::Adapter)>> = std::sync::OnceLock::new();
    SHARED.get_or_init(|| find_adapter(&Choice::from_env(), fallback_forced())).clone()
}

/// The first hardware adapter, or the first software one when there is none (or
/// `software`, which asks for one).
fn find_adapter(choice: &Choice, software: bool) -> Option<(wgpu::Instance, wgpu::Adapter)> {
    let mut on_cpu = None;
    for backends in choice.order() {
        let instance = instance(backends, None);
        let Some(adapter) = request_adapter(&instance, None, software) else { continue };
        if software || adapter.get_info().device_type != wgpu::DeviceType::Cpu {
            return Some((instance, adapter));
        }
        on_cpu.get_or_insert((instance, adapter));
    }
    on_cpu
}

fn request_adapter(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'static>>, software: bool) -> Option<wgpu::Adapter> {
    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::default(),
        force_fallback_adapter: software,
        compatible_surface: surface,
        apply_limit_buckets: false,
    }))
    .ok()
}

/// An adapter that can show pictures in a window, with its instance and the surface.
type WindowAdapter = (wgpu::Instance, wgpu::Adapter, wgpu::Surface<'static>);

/// The adapter for `window`: the shared one when it can present there.
fn window_adapter(window: &Arc<winit::window::Window>) -> Result<WindowAdapter, GpuError> {
    let (instance, adapter) = shared().ok_or_else(|| GpuError("no adapter".into()))?;
    let info = adapter.get_info();
    // Only a software adapter (WARP, llvmpipe): presenting through it is no
    // faster than the software presenter and adds a driver that can fail, so
    // the window keeps softbuffer unless QB_GPU_FALLBACK=1 asks for it.
    if info.device_type == wgpu::DeviceType::Cpu && !fallback_forced() {
        return Err(GpuError(format!("{} is a software adapter", info.name)));
    }
    if info.backend != wgpu::Backend::Gl || cfg!(windows) {
        let surface = instance.create_surface(window.clone()).map_err(|e| GpuError(e.to_string()))?;
        if adapter.is_surface_supported(&surface) {
            return Ok((instance, adapter, surface));
        }
        // another adapter of the same interface (asking enumerates them again)
        if let Some(adapter) = request_adapter(&instance, Some(&surface), false) {
            return Ok((instance, adapter, surface));
        }
    }
    opengl_window_adapter(window).ok_or_else(|| GpuError("no adapter can present to the window".into()))
}

/// OpenGL for `window`. Its instance is one of its own: on Linux an OpenGL context can only
/// show pictures on the display it was made for (X11 or Wayland), and the shared one is
/// made without a display.
fn opengl_window_adapter(window: &Arc<winit::window::Window>) -> Option<WindowAdapter> {
    let choice = Choice::from_env();
    if !choice.only.is_none_or(|b| b.contains(wgpu::Backends::GL)) {
        return None;
    }
    let instance = instance(wgpu::Backends::GL, Some(window));
    let surface = instance.create_surface(window.clone()).ok()?;
    let adapter = request_adapter(&instance, Some(&surface), fallback_forced())?;
    (adapter.get_info().device_type != wgpu::DeviceType::Cpu || fallback_forced()).then_some((instance, adapter, surface))
}

/// The limits asked for: those of WebGPU's smallest devices, or of WebGL 2 where the
/// adapter has less (OpenGL ES 3.0, OpenGL 3.3: no compute shaders, which nothing here uses).
fn limits(adapter: &wgpu::Adapter) -> wgpu::Limits {
    let has = adapter.limits();
    let small = wgpu::Limits::downlevel_defaults().using_resolution(has.clone());
    if small.check_limits(&has) { small } else { wgpu::Limits::downlevel_webgl2_defaults().using_resolution(has) }
}

/// A device on `adapter` whose errors are not fatal: wgpu's default handler
/// panics, which would take the program down with a driver problem. The first
/// error is printed to stderr and sets the returned flag; the caller then stops
/// using the device and falls back to software.
fn device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue, Arc<AtomicBool>), GpuError> {
    let desc = wgpu::DeviceDescriptor {
        label: Some("qb-gpu"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits {
            // Direct3D keeps a table of this many entries from the start, 32 bytes each; the
            // default of a million is 32 MB. One texture or buffer in use takes one.
            max_non_sampler_bindings: 1 << 16,
            ..limits(adapter)
        },
        // The default takes hundreds of megabytes at once, which a window of widgets never
        // uses: start small, and let a program with many textures grow to the same blocks.
        memory_hints: wgpu::MemoryHints::Manual { suballocated_device_memory_block_size: 2 << 20..256 << 20 },
        ..Default::default()
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&desc)).map_err(|e| GpuError(e.to_string()))?;
    let failed = Arc::new(AtomicBool::new(false));
    let flag = failed.clone();
    device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
        if !flag.swap(true, Ordering::SeqCst) {
            // Display is only the kind ("Validation Error"); the description says what failed
            let what = match &e {
                wgpu::Error::Validation { description, .. } | wgpu::Error::Internal { description, .. } => description.clone(),
                other => other.to_string(),
            };
            eprintln!("qb-gpu: {}", what.trim_end());
        }
    }));
    // A lost device (driver reset or crash, GPU removed, the device destroyed)
    // runs nothing more: the holder falls back to software as for an error.
    let lost = failed.clone();
    device.set_device_lost_callback(move |reason, message| {
        if !lost.swap(true, Ordering::SeqCst) && reason != wgpu::DeviceLostReason::Destroyed {
            eprintln!("qb-gpu: device lost: {}", message.trim_end());
        }
    });
    Ok((device, queue, failed))
}

impl Gpu {
    /// A GPU for offscreen rendering: hardware if there is one, else the
    /// software adapter; `None` when the system has no adapter at all.
    /// `QB_GPU` picks the interface or turns the GPU off (see [`choice`]),
    /// `QB_GPU_FALLBACK=1` forces the software adapter.
    pub fn headless() -> Option<Gpu> {
        if Choice::from_env().off {
            return None;
        }
        let (instance, adapter) = shared()?;
        let (device, queue, failed) = device(&adapter).ok()?;
        Some(Gpu { instance, adapter, device, queue, failed })
    }

    /// The process's shared headless GPU, for the runtime parts that draw
    /// offscreen (the 3D layer, batched 3D `_MAPTRIANGLE`): each device costs
    /// tens of milliseconds to make and its own driver memory. Same rules as
    /// [`Gpu::headless`]. It lives while someone holds it. A device that
    /// reported an error is not handed out again (the next caller gets a new
    /// one): a holder that sees [`Gpu::failed`] drops it and falls back to
    /// software, since the error may have come from another holder.
    pub fn shared_headless() -> Option<Arc<Gpu>> {
        static SHARED_HEADLESS: Mutex<Weak<Gpu>> = Mutex::new(Weak::new());
        if Choice::from_env().off {
            return None;
        }
        let mut slot = SHARED_HEADLESS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(gpu) = slot.upgrade()
            && !gpu.failed()
        {
            return Some(gpu);
        }
        let gpu = Arc::new(Gpu::headless()?);
        *slot = Arc::downgrade(&gpu);
        Some(gpu)
    }

    /// A GPU and a surface for `window`.
    /// `QB_GPU=off` refuses (the caller keeps its software presenter), and so
    /// does a machine whose only adapter is a software one, unless `QB_GPU_FALLBACK=1`.
    pub fn for_window(window: Arc<winit::window::Window>) -> Result<(Gpu, Target), GpuError> {
        if Choice::from_env().off {
            return Err(GpuError("disabled by QB_GPU=off".into()));
        }
        let (instance, adapter, surface) = window_adapter(&window)?;
        let (device, queue, failed) = device(&adapter)?;
        let gpu = Gpu { instance, adapter, device, queue, failed };
        let size = window.inner_size();
        let caps = surface.get_capabilities(&gpu.adapter);
        // Prefer a non-sRGB format: framebuffer values are shown as they are.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.remove_srgb_suffix() == *f)
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| GpuError("surface has no format".into()))?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: fit_size(size.width, size.height, gpu.max_texture_size()).0,
            height: fit_size(size.width, size.height, gpu.max_texture_size()).1,
            present_mode: wgpu::PresentMode::AutoVsync,
            // (one frame ahead: another needs one more picture of the window in video memory)
            desired_maximum_frame_latency: 1,
            alpha_mode: caps.alpha_modes.first().copied().unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: vec![],
            color_space: Default::default(),
        };
        surface.configure(&gpu.device, &config);
        if gpu.failed() {
            return Err(GpuError("the window surface could not be configured".into()));
        }
        Ok((gpu, Target::Window { surface, config, window }))
    }

    /// The device reported an error (validation, out of memory, ...): what it
    /// draws can no longer be trusted, and the caller should fall back to software.
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::SeqCst)
    }

    /// The adapter renders on the CPU (WARP, llvmpipe, lavapipe).
    pub fn is_software(&self) -> bool {
        self.adapter.get_info().device_type == wgpu::DeviceType::Cpu
    }

    /// Largest texture side the device accepts.
    pub fn max_texture_size(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    /// The adapter and the graphics interface it is used through.
    pub fn adapter_name(&self) -> String {
        let info = self.adapter.get_info();
        format!("{}, {}", info.name, choice::backend_name(info.backend))
    }
}

/// Where frames are drawn.
pub enum Target {
    Offscreen { texture: wgpu::Texture, width: u32, height: u32, format: wgpu::TextureFormat },
    Window { surface: wgpu::Surface<'static>, config: wgpu::SurfaceConfiguration, window: Arc<winit::window::Window> },
}

/// Offscreen color format: 8-bit RGBA, not sRGB (values round-trip exactly).
pub const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A frame being drawn: render into `view`, then [`Frame::present`].
pub struct Frame {
    pub view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
    surface: Option<wgpu::SurfaceTexture>,
}

impl Frame {
    pub fn present(self, gpu: &Gpu) {
        if let Some(s) = self.surface {
            gpu.queue.present(s);
        }
    }
}

impl Target {
    pub fn offscreen(gpu: &Gpu, width: u32, height: u32) -> Target {
        Target::offscreen_with_format(gpu, width, height, OFFSCREEN_FORMAT)
    }

    /// An offscreen target of a given 4-byte colour format (`Bgra8Unorm` reads back as runtime pixels).
    /// Sides above the device limit are clamped (keeping the aspect ratio).
    pub fn offscreen_with_format(gpu: &Gpu, width: u32, height: u32, format: wgpu::TextureFormat) -> Target {
        let (width, height) = fit_size(width, height, gpu.max_texture_size());
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("qb-gpu offscreen"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Target::Offscreen { texture, width, height, format }
    }

    pub fn size(&self) -> (u32, u32) {
        match self {
            Target::Offscreen { width, height, .. } => (*width, *height),
            Target::Window { config, .. } => (config.width, config.height),
        }
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        match self {
            Target::Offscreen { format, .. } => *format,
            Target::Window { config, .. } => config.format,
        }
    }

    /// Follows a window resize.
    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        if let Target::Window { surface, config, .. } = self {
            (config.width, config.height) = fit_size(width, height, gpu.max_texture_size());
            surface.configure(&gpu.device, config);
        }
    }

    /// The next frame, or `None` when the window cannot draw now (minimized, timeout).
    pub fn frame(&mut self, gpu: &Gpu) -> Option<Frame> {
        match self {
            Target::Offscreen { texture, width, height, format } => Some(Frame {
                view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
                width: *width,
                height: *height,
                format: *format,
                surface: None,
            }),
            Target::Window { surface, config, .. } => {
                // configuring on a failed or lost device only adds validation errors
                if gpu.failed() {
                    return None;
                }
                let st = match surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                    wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                        surface.configure(&gpu.device, config);
                        return None;
                    }
                    _ => return None,
                };
                Some(Frame {
                    view: st.texture.create_view(&wgpu::TextureViewDescriptor::default()),
                    width: config.width,
                    height: config.height,
                    format: config.format,
                    surface: Some(st),
                })
            }
        }
    }

    /// Reads an offscreen target back as tightly packed rows of its format
    /// (RGBA8 for [Target::offscreen]).
    pub fn read_rgba(&self, gpu: &Gpu) -> Option<Vec<u8>> {
        let Target::Offscreen { texture, width, height, .. } = self else { return None };
        let (w, h) = (*width, *height);
        let mut out = Vec::with_capacity(w as usize * h as usize * 4);
        Readback::default().read(gpu, texture, (0, 0, w, h), |_, row| out.extend_from_slice(row)).then_some(out)
    }

    /// Reads a `Bgra8Unorm` offscreen target back as runtime pixels (`0xAARRGGBB`).
    pub fn read_pixels(&self, gpu: &Gpu) -> Option<Vec<u32>> {
        let bytes = self.read_rgba(gpu)?;
        Some(bytes.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect())
    }
}

/// A readback buffer kept from frame to frame (grown when a bigger rectangle
/// comes), so reading a frame back allocates nothing.
#[derive(Default)]
pub struct Readback {
    buf: Option<(wgpu::Buffer, u64)>,
}

impl Readback {
    /// Copies rectangle `(x, y, w, h)` of `texture` (4 bytes per texel) and
    /// hands its rows to `row(index, bytes)`, top to bottom. `false` when the
    /// copy failed (device lost or an error).
    pub fn read(&mut self, gpu: &Gpu, texture: &wgpu::Texture, rect: (u32, u32, u32, u32), mut row: impl FnMut(usize, &[u8])) -> bool {
        let (x, y, w, h) = rect;
        if w == 0 || h == 0 {
            return true;
        }
        let bytes = w * 4;
        let padded = bytes.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let need = u64::from(padded) * u64::from(h);
        if self.buf.as_ref().is_none_or(|b| b.1 < need) {
            let size = need.next_power_of_two();
            let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("qb-gpu readback"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.buf = Some((buf, size));
        }
        let Some((buf, _)) = &self.buf else { return false };
        let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("qb-gpu readback") });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d { x, y, z: 0 }, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        // waits for this copy (and the drawing before it on the queue), not for work
        // submitted after it from elsewhere
        let done = gpu.queue.submit([enc.finish()]);
        let slice = buf.slice(..need);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        if gpu.device.poll(wgpu::PollType::Wait { submission_index: done, timeout: None }).is_err() {
            return false;
        }
        let Ok(data) = slice.get_mapped_range() else { return false };
        for j in 0..h as usize {
            let at = j * padded as usize;
            row(j, &data[at..at + bytes as usize]);
        }
        drop(data);
        buf.unmap();
        true
    }
}

/// Depth buffer format of every renderer.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Depth test of a pipeline: `compare` against the depth buffer, writing it when `write`.
pub(crate) fn depth_test(write: bool, compare: wgpu::CompareFunction) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(write),
        depth_compare: Some(compare),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}

/// A depth buffer of `width`×`height` (at least 1×1) for render passes.
pub(crate) fn depth_texture(gpu: &Gpu, label: &str, width: u32, height: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// An RGBA8 texture that shaders sample, holding `rgba` (`width`×`height`
/// pixels of 4 bytes, as [`fit_texture`] gives them).
pub(crate) fn rgba_texture(gpu: &Gpu, label: &str, width: u32, height: u32, rgba: &[u8]) -> wgpu::Texture {
    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        rgba,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
        size,
    );
    tex
}

/// Layout entry of a filterable 2D texture that the fragment shader samples.
pub(crate) const fn fragment_texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

/// Layout entry of the filtering sampler that goes with [`fragment_texture_entry`].
pub(crate) const fn fragment_sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

/// Bind group layout of one texture (binding 0) and its sampler (binding 1).
pub(crate) fn texture_layout(d: &wgpu::Device, label: &str) -> wgpu::BindGroupLayout {
    d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[fragment_texture_entry(0), fragment_sampler_entry(1)],
    })
}

/// Size that fits `max` on both sides keeping the aspect ratio (at least 1×1).
pub fn fit_size(w: u32, h: u32, max: u32) -> (u32, u32) {
    let (w, h, max) = (w.max(1), h.max(1), max.max(1));
    if w <= max && h <= max {
        return (w, h);
    }
    let big = w.max(h);
    let s = |v: u32| ((u64::from(v) * u64::from(max) / u64::from(big)) as u32).clamp(1, max);
    (s(w), s(h))
}

/// An empty `width`x`height` texture of `0xAARRGGBB` pixels.
fn bgra_texture(gpu: &Gpu, label: &str, width: u32, height: u32, usage: wgpu::TextureUsages) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// A render pass into `view` that starts by filling it with black.
fn black_pass<'e>(enc: &'e mut wgpu::CommandEncoder, view: &wgpu::TextureView, label: &str) -> wgpu::RenderPass<'e> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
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
    })
}

/// A texture holding the `w`x`h` image `px` (`0xAARRGGBB` pixels), to sample from; one
/// blank texel for an image without any.
fn upload_bgra(gpu: &Gpu, label: &str, px: &[u32], w: u32, h: u32) -> wgpu::TextureView {
    let texture = bgra_texture(gpu, label, w.max(1), h.max(1), wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
    if w > 0 && h > 0 {
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            bytemuck::cast_slice(px),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            texture.size(),
        );
    }
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// Texel data ready for a texture of at most `max`×`max`: a `w`×`h` image
/// (`px` shorter than `w*h` is padded with the default value, extra data is
/// ignored) scaled down with nearest sampling when a side exceeds `max`
/// (wgpu panics on textures above `max_texture_dimension_2d`).
pub fn fit_texture<T: Copy + Default>(px: &[T], w: u32, h: u32, max: u32) -> (std::borrow::Cow<'_, [T]>, u32, u32) {
    let (fw, fh) = fit_size(w, h, max);
    let n = w as usize * h as usize;
    if (fw, fh) == (w, h) && px.len() == n {
        return (std::borrow::Cow::Borrowed(px), w, h);
    }
    let get = |x: usize, y: usize| px.get(y * w as usize + x).copied().unwrap_or_default();
    let mut out = Vec::with_capacity(fw as usize * fh as usize);
    for y in 0..fh as usize {
        let sy = (y * h.max(1) as usize / fh as usize).min(h.max(1) as usize - 1);
        for x in 0..fw as usize {
            let sx = (x * w.max(1) as usize / fw as usize).min(w.max(1) as usize - 1);
            out.push(if w == 0 || h == 0 { T::default() } else { get(sx, sy) });
        }
    }
    (std::borrow::Cow::Owned(out), fw, fh)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests of this crate make one device at a time (see tests/common).
    pub(crate) fn one_device() -> std::sync::MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The only test here that uses the shared device (it breaks it).
    #[test]
    fn shared_headless_is_one_device_until_it_fails() {
        let _one = one_device();
        let Some(a) = Gpu::shared_headless() else {
            eprintln!("skipped: no GPU adapter");
            return;
        };
        let b = Gpu::shared_headless().expect("the live device");
        assert!(Arc::ptr_eq(&a, &b), "two callers get the same device");
        drop(b);
        // MAP_READ with MAP_WRITE is a validation error
        let _ = a.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 4,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::MAP_WRITE,
            mapped_at_creation: false,
        });
        assert!(a.failed());
        let c = Gpu::shared_headless().expect("a new device");
        assert!(!Arc::ptr_eq(&a, &c) && !c.failed(), "a failed device is not handed out again");
        // nobody holds it: the next caller makes a new one
        let weak = Arc::downgrade(&c);
        drop((a, c));
        assert!(weak.upgrade().is_none());
    }
}