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
    /// Compiled without the checks wgpu adds to shaders (array bounds, loop
    /// bounds, division by zero): for generated kernels whose every access
    /// is guarded and whose loops are bounded by their parameters.
    pub trusted: bool,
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
    /// Where the values start in `buffer`, in bytes: 0, or the place of a
    /// view in the arena it was cut from.
    offset: u64,
    /// For a view, the arena it keeps alive; dropping a view gives nothing back.
    arena: Option<Arc<Buf>>,
}

/// Views into an arena start at multiples of this many bytes (no adapter asks
/// more of a storage binding's offset; checked when the device is made).
pub const VIEW_ALIGN: usize = 256;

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

    /// The bytes of this buffer's values, for a binding or a copy.
    fn binding(&self) -> wgpu::BufferBinding<'_> {
        if self.arena.is_none() {
            return self.raw().as_entire_buffer_binding();
        }
        wgpu::BufferBinding { buffer: self.raw(), offset: self.offset, size: wgpu::BufferSize::new(self.len.max(1) as u64 * 4) }
    }
}

impl Drop for Buf {
    fn drop(&mut self) {
        if self.arena.is_some() {
            return;
        }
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
    /// Runs on Metal (see `gemm::source`).
    metal: bool,
    /// Largest storage binding, in values.
    max_elems: usize,
    failed: Arc<AtomicBool>,
    /// Parameters of the recorded dispatches, written just before each submit.
    params: wgpu::Buffer,
    batch: Mutex<Batch>,
    pool: Mutex<Pool>,
    in_use: AtomicU64,
    cached: AtomicU64,
    /// GPU timestamps for the profiler (only asked for while profiling).
    timer: Option<Timer>,
    cache: Option<PipeCache>,
}

struct Timer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    /// Nanoseconds per tick.
    period: f32,
}

fn ctx() -> Option<&'static Ctx> {
    static CTX: OnceLock<Option<Ctx>> = OnceLock::new();
    CTX.get_or_init(|| std::panic::catch_unwind(init).ok().flatten()).as_ref()
}

/// Whether the GPU in use is driven through Metal.
pub(crate) fn on_metal() -> bool {
    ctx().is_some_and(|c| c.metal)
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
    // Vulkan alone first: asking every API at once also starts DX12, whose
    // adapter list takes about 0.4 s on Windows, longer than the rest of the
    // start together. The other APIs are tried only when Vulkan has no GPU.
    let (instance, adapter) = open_adapter(wgpu::Backends::VULKAN).or_else(|| open_adapter(wgpu::Backends::PRIMARY - wgpu::Backends::VULKAN))?;
    let info = adapter.get_info();
    let limits = adapter.limits();
    let timed = profiler().is_some() && adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
    let mut features = if timed { wgpu::Features::TIMESTAMP_QUERY } else { wgpu::Features::empty() };
    let cache_file = cache_dir().zip(wgpu::util::pipeline_cache_key(&info)).filter(|_| adapter.features().contains(wgpu::Features::PIPELINE_CACHE));
    if cache_file.is_some() {
        features |= wgpu::Features::PIPELINE_CACHE;
    }
    let desc = wgpu::DeviceDescriptor { label: Some("qb-ml"), required_features: features, required_limits: limits.clone(), ..Default::default() };
    let (device, queue) = pollster::block_on(adapter.request_device(&desc)).ok()?;
    let cache = cache_file.map(|(dir, key)| {
        let path = dir.join(format!("{key}.bin"));
        let data = load_cache(&path);
        // SAFETY: the data is only ever what `get_data` gave for an adapter
        // with this key (the file is checked against its own length and hash,
        // so a damaged or foreign file is not passed on), and with `fallback`
        // wgpu starts an empty cache when the driver does not take it
        let cache = unsafe { device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor { label: Some("qb-ml"), data: data.as_deref(), fallback: true }) };
        PipeCache { cache, path, dirty: AtomicBool::new(false) }
    });
    let timer = timed.then(|| Timer {
        set: device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("qb-ml timer"), ty: wgpu::QueryType::Timestamp, count: 2 }),
        resolve: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qb-ml timer"),
            size: 16,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        }),
        read: device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qb-ml timer"),
            size: 16,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
        period: queue.get_timestamp_period(),
    });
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
        metal: info.backend == wgpu::Backend::Metal,
        // indices in the shaders are u32
        max_elems: usize::try_from(max_binding / 4).unwrap_or(usize::MAX).min(u32::MAX as usize),
        failed,
        params,
        batch: Mutex::new(Batch { enc: None, params: Vec::with_capacity(SLOT * SUBMIT_EVERY), count: 0, pipes: HashMap::new() }),
        pool: Mutex::new(Pool::default()),
        in_use: AtomicU64::new(0),
        cached: AtomicU64::new(0),
        timer,
        cache,
    })
}

/// An instance of `backends` and its best adapter for compute (the discrete
/// GPU when a laptop has two), when it has one that can run the kernels.
fn open_adapter(backends: wgpu::Backends) -> Option<(wgpu::Instance, wgpu::Adapter)> {
    if backends.is_empty() {
        return None;
    }
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends, ..wgpu::InstanceDescriptor::new_without_display_handle_from_env() });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .ok()?;
    // A software rasterizer runs on the same cores as the CPU path, only slower;
    // QBNEX_ML_GPU=software takes it anyway, so the kernels can be tested on
    // machines without a GPU (Mesa's lavapipe, Windows' WARP).
    if adapter.get_info().device_type == wgpu::DeviceType::Cpu && !std::env::var("QBNEX_ML_GPU").is_ok_and(|v| v.trim() == "software") {
        return None;
    }
    let limits = adapter.limits();
    if limits.max_compute_invocations_per_workgroup < 256
        || limits.max_compute_workgroup_size_x < 256
        // the largest product tile holds two slices of each operand in 16 KiB
        || limits.max_compute_workgroup_storage_size < 16384
        || limits.max_storage_buffers_per_shader_stage < 8
        || limits.max_compute_workgroups_per_dimension < 65535
        || limits.min_uniform_buffer_offset_alignment as usize > SLOT
        || limits.min_storage_buffer_offset_alignment as usize > VIEW_ALIGN
    {
        return None;
    }
    Some((instance, adapter))
}

/// The compiled pipelines kept on disk between runs (Vulkan only: the other
/// APIs have no pipeline cache in wgpu, and their drivers keep their own).
struct PipeCache {
    cache: wgpu::PipelineCache,
    path: std::path::PathBuf,
    /// A pipeline was made since the file was last written.
    dirty: AtomicBool,
}

/// Where the pipeline cache lives: `QBNEX_ML_GPU_CACHE` when set (`0`
/// turns it off), else the user's cache folder: `%LOCALAPPDATA%\QBNex\gpu-cache`,
/// `~/Library/Caches/QBNex/gpu-cache` or `$XDG_CACHE_HOME/qbnex/gpu-cache`
/// (`~/.cache/qbnex/gpu-cache`).
fn cache_dir() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if let Some(v) = std::env::var_os("QBNEX_ML_GPU_CACHE") {
        return (v != "0" && !v.is_empty()).then(|| PathBuf::from(v));
    }
    let var = |n: &str| std::env::var_os(n).map(PathBuf::from).filter(|p| p.is_absolute());
    if cfg!(windows) {
        var("LOCALAPPDATA").map(|d| d.join("QBNex").join("gpu-cache"))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library").join("Caches").join("QBNex").join("gpu-cache"))
    } else {
        var("XDG_CACHE_HOME").or_else(|| var("HOME").map(|h| h.join(".cache"))).map(|d| d.join("qbnex").join("gpu-cache"))
    }
}

/// The cache file starts with this, then the data's length and hash.
const CACHE_MAGIC: &[u8; 8] = b"QBNXPC01";

fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// The pipeline cache data of `path`, or `None` when the file is missing,
/// cut short or damaged (then the pipelines are compiled again).
pub(crate) fn load_cache(path: &std::path::Path) -> Option<Vec<u8>> {
    let mut bytes = std::fs::read(path).ok()?;
    if bytes.len() < 24 || &bytes[..8] != CACHE_MAGIC {
        return None;
    }
    let len = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
    let hash = u64::from_le_bytes(bytes[16..24].try_into().ok()?);
    if len != (bytes.len() - 24) as u64 || fnv1a(&bytes[24..]) != hash {
        return None;
    }
    bytes.drain(..24);
    Some(bytes)
}

/// Writes the pipeline cache data to `path` (through a temporary file, so a
/// reader never sees half of it). Failing to write only costs the next run
/// its compile time.
pub(crate) fn store_cache(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut out = Vec::with_capacity(data.len() + 24);
    out.extend_from_slice(CACHE_MAGIC);
    out.extend_from_slice(&(data.len() as u64).to_le_bytes());
    out.extend_from_slice(&fnv1a(data).to_le_bytes());
    out.extend_from_slice(data);
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&tmp, &out)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Saves the pipeline cache when kernels were compiled since the last save.
/// Called where the CPU waits for the GPU anyway.
fn save_cache(c: &Ctx) {
    if let Some(pc) = &c.cache
        && pc.dirty.swap(false, Ordering::Relaxed)
        && let Some(data) = pc.cache.get_data()
    {
        let _ = store_cache(&pc.path, &data);
    }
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

/// Sends what is recorded to the GPU without waiting, so the buffers dropped
/// since go back to the pool for the next ones of their size.
pub fn flush() {
    let Some(c) = ctx() else { return };
    if let Ok(mut b) = c.batch.lock() {
        c.submit(&mut b);
    }
}

/// Waits until the GPU has done everything recorded so far.
pub fn synchronize() {
    let Some(c) = ctx() else { return };
    let idx = c.batch.lock().ok().and_then(|mut b| c.submit(&mut b));
    let _ = c.device.poll(wgpu::PollType::Wait { submission_index: idx, timeout: None });
    save_cache(c);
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
        None => tensor_buffer(c, bytes),
    };
    c.in_use.fetch_add(bytes, Ordering::Relaxed);
    Arc::new(Buf { buffer: Some(buffer), bytes, len, offset: 0, arena: None })
}

/// A new buffer of `bytes`. When the card is full, the GPU is waited for (so
/// the staging copies of uploads are freed), the pooled buffers of other sizes
/// are given back to the driver and the buffer is asked for again.
fn tensor_buffer(c: &Ctx, bytes: u64) -> wgpu::Buffer {
    let desc = wgpu::BufferDescriptor {
        label: Some("qb-ml tensor"),
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    };
    let scope = c.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let buffer = c.device.create_buffer(&desc);
    if pollster::block_on(scope.pop()).is_none() {
        return buffer;
    }
    buffer.destroy();
    empty_cache();
    c.device.create_buffer(&desc)
}

/// `len` values of `arena` from value `at` on (a multiple of
/// [`VIEW_ALIGN`] / 4), as a buffer of their own: kernels read and write it in
/// place, and it keeps the arena alive.
pub fn view(arena: &Arc<Buf>, at: usize, len: usize) -> Arc<Buf> {
    assert!(arena.arena.is_none() && (at * 4).is_multiple_of(VIEW_ALIGN) && at + len <= arena.len, "a view inside its arena");
    Arc::new(Buf { buffer: arena.buffer.clone(), bytes: 0, len, offset: at as u64 * 4, arena: Some(arena.clone()) })
}

/// Records a copy of `len` values from `src` (from value `from`) into `dst`
/// (from value `to`). Like a kernel it runs when the GPU gets there.
pub fn copy(src: &Buf, from: usize, dst: &Buf, to: usize, len: usize) {
    if len == 0 {
        return;
    }
    assert!(from + len <= src.len && to + len <= dst.len, "a copy inside both buffers");
    let c = live();
    let mut batch = c.batch.lock().expect("GPU queue lock");
    let enc = c.encoder(&mut batch);
    enc.copy_buffer_to_buffer(src.raw(), src.offset + from as u64 * 4, dst.raw(), dst.offset + to as u64 * 4, len as u64 * 4);
}

/// Bytes written to the GPU whose staging copies may not be freed yet.
static STAGED: AtomicU64 = AtomicU64::new(0);
/// Staged bytes past which an upload waits for the GPU to take them, so
/// loading a model of gigabytes never holds a second copy of it in staging.
const STAGED_MAX: u64 = 256 << 20;

/// Writes `bytes` into `b`, waiting first for earlier uploads past [`STAGED_MAX`].
fn write(b: &Buf, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    let c = live();
    c.queue.write_buffer(b.raw(), 0, bytes);
    if STAGED.fetch_add(bytes.len() as u64, Ordering::Relaxed) + bytes.len() as u64 > STAGED_MAX {
        STAGED.store(0, Ordering::Relaxed);
        synchronize();
    }
}

/// Copies values to a new GPU buffer.
pub fn upload(data: &[f32]) -> Arc<Buf> {
    let b = alloc(data.len());
    write(&b, bytemuck::cast_slice(data));
    b
}

/// Copies whole numbers (indices) to a new GPU buffer.
pub fn upload_u32(data: &[u32]) -> Arc<Buf> {
    let b = alloc(data.len());
    write(&b, bytemuck::cast_slice(data));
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
        enc.copy_buffer_to_buffer(b.raw(), b.offset, &staging, 0, size);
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
    save_cache(c);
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
        entries.push(wgpu::BindGroupEntry { binding: i as u32 + 1, resource: wgpu::BindingResource::Buffer(b.binding()) });
    }
    let bind = c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(k.name), layout: &pipe.layout, entries: &entries });
    let prof = profiler();
    let timer = c.timer.as_ref().filter(|_| prof.is_some());
    {
        let enc = c.encoder(&mut batch);
        let ts = timer.map(|t| wgpu::ComputePassTimestampWrites { query_set: &t.set, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: Some(1) });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(k.name), timestamp_writes: ts });
        pass.set_pipeline(&pipe.pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(groups[0].max(1), groups[1].max(1), groups[2].max(1));
    }
    if let Some(p) = prof {
        // each dispatch alone: GPU timestamps around the pass when the
        // adapter has them, else the wall time (launch overhead included)
        if let Some(t) = timer {
            let enc = c.encoder(&mut batch);
            enc.resolve_query_set(&t.set, 0..2, &t.resolve, 0);
            enc.copy_buffer_to_buffer(&t.resolve, 0, &t.read, 0, 16);
        }
        let t0 = std::time::Instant::now();
        let idx = c.submit(&mut batch);
        let _ = c.device.poll(wgpu::PollType::Wait { submission_index: idx, timeout: None });
        let mut dt = t0.elapsed().as_secs_f64();
        if let Some(t) = timer {
            let slice = t.read.slice(..16);
            slice.map_async(wgpu::MapMode::Read, |_| {});
            let _ = c.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
            if let Ok(view) = slice.get_mapped_range() {
                let (a, b) = view.split_at(8);
                let ticks = u64::from_ne_bytes(b[..8].try_into().unwrap_or_default()).saturating_sub(u64::from_ne_bytes(a.try_into().unwrap_or_default()));
                dt = ticks as f64 * t.period as f64 * 1e-9;
            }
            t.read.unmap();
        }
        if let Ok(mut m) = p.lock() {
            let e = m.entry(k.name).or_insert((0, 0.0));
            e.0 += 1;
            e.1 += dt;
        }
    } else if batch.count >= SUBMIT_EVERY {
        c.submit(&mut batch);
    }
}

type Profile = Mutex<HashMap<&'static str, (u64, f64)>>;

/// With `QBNEX_ML_GPU_PROFILE=1` every dispatch is run and timed on its own.
fn profiler() -> Option<&'static Profile> {
    static P: OnceLock<Option<Profile>> = OnceLock::new();
    P.get_or_init(|| std::env::var("QBNEX_ML_GPU_PROFILE").is_ok_and(|v| v.trim() == "1").then(|| Mutex::new(HashMap::new()))).as_ref()
}

/// The kernels timed so far under `QBNEX_ML_GPU_PROFILE=1`, slowest first
/// (name, dispatches, seconds); the table starts again empty.
pub fn profile_take() -> Vec<(&'static str, u64, f64)> {
    let Some(p) = profiler() else { return Vec::new() };
    let mut v: Vec<_> = p.lock().map(|mut m| m.drain().map(|(k, (n, t))| (k, n, t)).collect()).unwrap_or_default();
    v.sort_by(|a, b| b.2.total_cmp(&a.2));
    v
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
        // with no kernels recorded an empty submit still sends the uploads,
        // so their staging copies are freed (loading a model records none)
        let Some(enc) = batch.enc.take() else {
            return Some(self.queue.submit([]));
        };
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
        let desc = wgpu::ShaderModuleDescriptor { label: Some(k.name), source: wgpu::ShaderSource::Wgsl(source.into()) };
        let module = if k.trusted {
            // SAFETY: trusted kernels check every index against the sizes
            // they are given and loop only up to those sizes (the tests run
            // each one on odd shapes against the CPU)
            unsafe { self.device.create_shader_module_trusted(desc, wgpu::ShaderRuntimeChecks::unchecked()) }
        } else {
            self.device.create_shader_module(desc)
        };
        let pipeline = self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(k.name),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: self.cache.as_ref().map(|c| &c.cache),
        });
        if let Some(c) = &self.cache {
            c.dirty.store(true, Ordering::Relaxed);
        }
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
    use super::{load_cache, size_class, store_cache};

    #[test]
    fn a_damaged_pipeline_cache_is_ignored() {
        let dir = std::env::temp_dir().join(format!("qbnex-gpu-cache-test-{}", std::process::id()));
        let path = dir.join("cache.bin");
        let data: Vec<u8> = (0..5000u32).map(|i| (i * 7 % 251) as u8).collect();
        store_cache(&path, &data).unwrap();
        assert_eq!(load_cache(&path).as_deref(), Some(&data[..]), "a written cache reads back");
        let good = std::fs::read(&path).unwrap();
        // one byte changed, cut short, longer, another file's header, empty, missing
        let mut flipped = good.clone();
        flipped[good.len() / 2] ^= 0x40;
        let mut longer = good.clone();
        longer.push(0);
        let mut foreign = good.clone();
        foreign[..8].copy_from_slice(b"NOTACACH");
        for (what, bytes) in [("flipped", flipped), ("truncated", good[..good.len() - 9].to_vec()), ("longer", longer), ("foreign", foreign), ("empty", Vec::new())] {
            std::fs::write(&path, &bytes).unwrap();
            assert!(load_cache(&path).is_none(), "a {what} cache file must be ignored");
        }
        std::fs::remove_file(&path).unwrap();
        assert!(load_cache(&path).is_none());
        let _ = std::fs::remove_dir(&dir);
    }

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
