//! The GPU device (wgpu), its buffers and the queue of recorded work.
//!
//! Work is recorded, not run: [`launch`] adds a dispatch to an open command
//! encoder and returns at once. The encoder is submitted every
//! [`SUBMIT_EVERY`] dispatches (so the GPU starts while the CPU records the
//! rest of a training step) and whenever values are read back with
//! [`download`], which is the only call that waits for the GPU.
//!
//! Buffers come from a pool keyed by size class. A buffer whose tensor is
//! dropped goes to a waiting list first, and only after the next submit back
//! into the pool: commands recorded before the drop may still read it, and a
//! buffer is never written by an upload while unsubmitted commands use it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// A compute shader: the common prelude plus `src`, entry point `main`.
pub struct Kernel {
    pub name: &'static str,
    pub src: &'static str,
}

/// Bytes of parameters each dispatch gets (64 words, one uniform binding).
const SLOT: usize = 256;
/// Dispatches recorded before the encoder is submitted.
const SUBMIT_EVERY: usize = 48;

/// A buffer of 32-bit values on the GPU. Dropping it returns the memory to the pool.
pub struct Buf {
    buffer: Option<wgpu::Buffer>,
    /// Bytes reserved (the size class).
    bytes: u64,
    /// Values it holds.
    len: usize,
}

impl Buf {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn raw(&self) -> &wgpu::Buffer {
        self.buffer.as_ref().expect("a live GPU buffer")
    }
}

impl Drop for Buf {
    fn drop(&mut self) {
        if let (Some(b), Some(ctx)) = (self.buffer.take(), ctx()) {
            ctx.in_use.fetch_sub(self.bytes, Ordering::Relaxed);
            ctx.cached.fetch_add(self.bytes, Ordering::Relaxed);
            if let Ok(mut pool) = ctx.pool.lock() {
                pool.waiting.push((self.bytes, b));
            }
        }
    }
}

struct Pipe {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

struct Batch {
    enc: Option<wgpu::CommandEncoder>,
    params: Vec<u8>,
    count: usize,
    pipes: HashMap<&'static str, Arc<Pipe>>,
}

#[derive(Default)]
struct Pool {
    free: HashMap<u64, Vec<wgpu::Buffer>>,
    /// Dropped since the last submit; free after the next one.
    waiting: Vec<(u64, wgpu::Buffer)>,
    staging: HashMap<u64, Vec<wgpu::Buffer>>,
}

struct Ctx {
    _instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    name: String,
    /// Largest storage binding, in values.
    max_elems: usize,
    failed: Arc<AtomicBool>,
    /// Parameters of the recorded dispatches, written just before each submit.
    params: wgpu::Buffer,
    batch: Mutex<Batch>,
    pool: Mutex<Pool>,
    in_use: AtomicU64,
    cached: AtomicU64,
}

fn ctx() -> Option<&'static Ctx> {
    static CTX: OnceLock<Option<Ctx>> = OnceLock::new();
    CTX.get_or_init(|| std::panic::catch_unwind(init).ok().flatten()).as_ref()
}

fn live() -> &'static Ctx {
    match ctx() {
        Some(c) if !c.failed.load(Ordering::SeqCst) => c,
        _ => panic!("qb-ml: the GPU stopped working; tensors that lived on it are lost"),
    }
}

fn init() -> Option<Ctx> {
    if std::env::var("QBNEX_ML_GPU").is_ok_and(|v| v.trim() == "0") {
        return None;
    }
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..wgpu::InstanceDescriptor::new_without_display_handle_from_env()
    });
    // The discrete GPU when a laptop has two.
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .ok()?;
    let info = adapter.get_info();
    // A software rasterizer runs on the same cores as the CPU path, only slower.
    if info.device_type == wgpu::DeviceType::Cpu {
        return None;
    }
    let limits = adapter.limits();
    if limits.max_compute_invocations_per_workgroup < 256
        || limits.max_compute_workgroup_size_x < 256
        || limits.max_compute_workgroup_storage_size < 8192
        || limits.max_storage_buffers_per_shader_stage < 8
        || limits.max_compute_workgroups_per_dimension < 65535
        || limits.min_uniform_buffer_offset_alignment as usize > SLOT
    {
        return None;
    }
    let desc = wgpu::DeviceDescriptor { label: Some("qb-ml"), required_features: wgpu::Features::empty(), required_limits: limits.clone(), ..Default::default() };
    let (device, queue) = pollster::block_on(adapter.request_device(&desc)).ok()?;
    let failed = Arc::new(AtomicBool::new(false));
    let flag = failed.clone();
    device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
        if !flag.swap(true, Ordering::SeqCst) {
            eprintln!("qb-ml: GPU error, the GPU is not used from now on: {}", error_text(&e));
        }
    }));
    let flag = failed.clone();
    device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::SeqCst));
    let params = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("qb-ml params"),
        size: (SLOT * SUBMIT_EVERY) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let backend = match info.backend {
        wgpu::Backend::Vulkan => "Vulkan".to_string(),
        wgpu::Backend::Metal => "Metal".to_string(),
        wgpu::Backend::Dx12 => "DX12".to_string(),
        wgpu::Backend::Gl => "OpenGL".to_string(),
        other => format!("{other:?}"),
    };
    let max_binding = limits.max_storage_buffer_binding_size.min(limits.max_buffer_size) & !3;
    Some(Ctx {
        _instance: instance,
        device,
        queue,
        name: format!("{} ({backend})", info.name.trim()),
        // indices in the shaders are u32
        max_elems: usize::try_from(max_binding / 4).unwrap_or(usize::MAX).min(u32::MAX as usize),
        failed,
        params,
        batch: Mutex::new(Batch { enc: None, params: Vec::with_capacity(SLOT * SUBMIT_EVERY), count: 0, pipes: HashMap::new() }),
        pool: Mutex::new(Pool::default()),
        in_use: AtomicU64::new(0),
        cached: AtomicU64::new(0),
    })
}

fn error_text(e: &wgpu::Error) -> String {
    match e {
        wgpu::Error::Validation { description, .. } | wgpu::Error::Internal { description, .. } => description.trim_end().to_string(),
        other => other.to_string(),
    }
}

/// Whether a GPU device could be created (the first call creates it).
pub fn available() -> bool {
    ctx().is_some_and(|c| !c.failed.load(Ordering::SeqCst))
}

/// The adapter's name and API, e.g. `"NVIDIA GeForce RTX 3060 (Vulkan)"`.
pub fn adapter_name() -> Option<String> {
    ctx().map(|c| c.name.clone())
}

/// The most values one buffer may hold (0 without a GPU).
pub fn max_elems() -> usize {
    ctx().map_or(0, |c| c.max_elems)
}

/// Bytes held by live GPU tensors.
pub fn memory_in_use() -> u64 {
    ctx().map_or(0, |c| c.in_use.load(Ordering::Relaxed))
}

/// Bytes kept in the pool for reuse.
pub fn memory_cached() -> u64 {
    ctx().map_or(0, |c| c.cached.load(Ordering::Relaxed))
}

/// Gives the pooled buffers back to the driver (like `torch.cuda.empty_cache`).
pub fn empty_cache() {
    let Some(c) = ctx() else { return };
    synchronize();
    if let Ok(mut pool) = c.pool.lock() {
        let mut freed = 0;
        for (size, list) in pool.free.drain() {
            freed += size * list.len() as u64;
            for b in list {
                b.destroy();
            }
        }
        for (_, list) in pool.staging.drain() {
            for b in list {
                b.destroy();
            }
        }
        c.cached.fetch_sub(freed.min(c.cached.load(Ordering::Relaxed)), Ordering::Relaxed);
    }
}

/// Waits until the GPU has done everything recorded so far.
pub fn synchronize() {
    let Some(c) = ctx() else { return };
    let idx = c.batch.lock().ok().and_then(|mut b| c.submit(&mut b));
    let _ = c.device.poll(wgpu::PollType::Wait { submission_index: idx, timeout: None });
}

/// Sizes rounded so a training step's buffers repeat: powers of two up to
/// 4 KiB, then eight steps per power of two (at most 12.5% unused).
fn size_class(bytes: u64) -> u64 {
    let b = bytes.max(256);
    let p = b.next_power_of_two();
    if p <= 4096 {
        return p;
    }
    let q = p / 16;
    b.div_ceil(q) * q
}

/// A buffer of `len` values (contents undefined).
pub fn alloc(len: usize) -> Arc<Buf> {
    let c = live();
    let bytes = size_class(len.max(1) as u64 * 4);
    // with nothing recorded since the last submit, what was dropped is free now
    if let Ok(b) = c.batch.lock()
        && b.enc.is_none()
        && let Ok(mut pool) = c.pool.lock()
    {
        pool.release_waiting();
    }
    let reused = c.pool.lock().ok().and_then(|mut p| p.free.get_mut(&bytes).and_then(Vec::pop));
    let buffer = match reused {
        Some(b) => {
            c.cached.fetch_sub(bytes, Ordering::Relaxed);
            b
        }
        None => c.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qb-ml tensor"),
            size: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
    };
    c.in_use.fetch_add(bytes, Ordering::Relaxed);
    Arc::new(Buf { buffer: Some(buffer), bytes, len })
}

/// Copies values to a new GPU buffer.
pub fn upload(data: &[f32]) -> Arc<Buf> {
    let b = alloc(data.len());
    if !data.is_empty() {
        live().queue.write_buffer(b.raw(), 0, bytemuck::cast_slice(data));
    }
    b
}

/// Copies whole numbers (indices) to a new GPU buffer.
pub fn upload_u32(data: &[u32]) -> Arc<Buf> {
    let b = alloc(data.len());
    if !data.is_empty() {
        live().queue.write_buffer(b.raw(), 0, bytemuck::cast_slice(data));
    }
    b
}

/// Reads a buffer back: submits what is recorded and waits for it.
pub fn download(b: &Buf) -> Vec<f32> {
    let mut out = vec![0.0f32; b.len];
    if b.len == 0 {
        return out;
    }
    let c = live();
    let size = b.len as u64 * 4;
    let class = size_class(size);
    let staging = c.pool.lock().ok().and_then(|mut p| p.staging.get_mut(&class).and_then(Vec::pop)).unwrap_or_else(|| {
        c.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qb-ml readback"),
            size: class,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    });
    let idx = {
        let mut batch = c.batch.lock().expect("GPU queue lock");
        let enc = c.encoder(&mut batch);
        enc.copy_buffer_to_buffer(b.raw(), 0, &staging, 0, size);
        c.submit(&mut batch)
    };
    let slice = staging.slice(..size);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r.is_ok());
    });
    if c.device.poll(wgpu::PollType::Wait { submission_index: idx, timeout: None }).is_err() || !rx.recv().unwrap_or(false) {
        c.failed.store(true, Ordering::SeqCst);
        panic!("qb-ml: reading values back from the GPU failed");
    }
    {
        let Ok(view) = slice.get_mapped_range() else {
            c.failed.store(true, Ordering::SeqCst);
            panic!("qb-ml: reading values back from the GPU failed");
        };
        let data: &[u8] = &view;
        match bytemuck::try_cast_slice::<u8, f32>(data) {
            Ok(f) => out.copy_from_slice(f),
            Err(_) => {
                for (o, w) in out.iter_mut().zip(data.as_chunks::<4>().0) {
                    *o = f32::from_ne_bytes(*w);
                }
            }
        }
    }
    staging.unmap();
    if let Ok(mut p) = c.pool.lock() {
        p.staging.entry(class).or_default().push(staging);
    }
    out
}

/// Records one dispatch of `k` with `params` (at most 64 words) over the
/// buffers `bufs` (bindings 1, 2, ...), `groups` workgroups.
pub fn launch(k: &'static Kernel, params: &[u32], bufs: &[&Buf], groups: [u32; 3]) {
    let c = live();
    debug_assert!(params.len() <= SLOT / 4);
    let mut batch = c.batch.lock().expect("GPU queue lock");
    let pipe = c.pipe(&mut batch, k);
    let offset = batch.count * SLOT;
    let mut words = [0u32; SLOT / 4];
    words[..params.len()].copy_from_slice(params);
    batch.params.extend_from_slice(bytemuck::cast_slice(&words));
    batch.count += 1;
    let mut entries = Vec::with_capacity(bufs.len() + 1);
    entries.push(wgpu::BindGroupEntry {
        binding: 0,
        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &c.params, offset: offset as u64, size: wgpu::BufferSize::new(SLOT as u64) }),
    });
    for (i, b) in bufs.iter().enumerate() {
        entries.push(wgpu::BindGroupEntry { binding: i as u32 + 1, resource: b.raw().as_entire_binding() });
    }
    let bind = c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(k.name), layout: &pipe.layout, entries: &entries });
    {
        let enc = c.encoder(&mut batch);
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(k.name), timestamp_writes: None });
        pass.set_pipeline(&pipe.pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(groups[0].max(1), groups[1].max(1), groups[2].max(1));
    }
    if batch.count >= SUBMIT_EVERY {
        c.submit(&mut batch);
    }
}

impl Pool {
    fn release_waiting(&mut self) {
        for (size, b) in self.waiting.drain(..) {
            self.free.entry(size).or_default().push(b);
        }
    }
}

impl Ctx {
    fn encoder<'a>(&self, batch: &'a mut Batch) -> &'a mut wgpu::CommandEncoder {
        batch.enc.get_or_insert_with(|| self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("qb-ml") }))
    }

    /// Submits what is recorded; the parameters go up first (a queue write
    /// runs before the commands of the submit that follows it).
    fn submit(&self, batch: &mut Batch) -> Option<wgpu::SubmissionIndex> {
        let enc = batch.enc.take()?;
        if !batch.params.is_empty() {
            self.queue.write_buffer(&self.params, 0, &batch.params);
        }
        batch.params.clear();
        batch.count = 0;
        let idx = self.queue.submit([enc.finish()]);
        if let Ok(mut pool) = self.pool.lock() {
            pool.release_waiting();
        }
        Some(idx)
    }

    fn pipe(&self, batch: &mut Batch, k: &'static Kernel) -> Arc<Pipe> {
        if let Some(p) = batch.pipes.get(k.name) {
            return p.clone();
        }
        let source = format!("{}\n{}", super::shaders::PRELUDE, k.src);
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(k.name), source: wgpu::ShaderSource::Wgsl(source.into()) });
        let pipeline = self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(k.name),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let layout = pipeline.get_bind_group_layout(0);
        if let Some(e) = pollster::block_on(scope.pop()) {
            self.failed.store(true, Ordering::SeqCst);
            panic!("qb-ml: the GPU kernel {} did not compile: {}", k.name, error_text(&e));
        }
        let p = Arc::new(Pipe { pipeline, layout });
        batch.pipes.insert(k.name, p.clone());
        p
    }
}

#[cfg(test)]
mod tests {
    use super::size_class;

    #[test]
    fn size_classes_cover_and_repeat() {
        for b in [1u64, 255, 256, 257, 4096, 4097, 10_000, 1 << 20, (1 << 20) + 1, 123_456_789] {
            let c = size_class(b);
            assert!(c >= b && c.is_multiple_of(4), "{b} -> {c}");
            assert!(c <= (b * 9 / 8).max(4096), "{b} -> {c} wastes too much");
            assert_eq!(size_class(c), c);
        }
    }
}
