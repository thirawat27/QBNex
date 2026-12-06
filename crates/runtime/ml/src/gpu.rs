//! Matrix products on the GPU (wgpu compute shaders).
//!
//! [`matmul`] runs `C = A * B` on the first hardware adapter wgpu finds through
//! the platform's main API (Vulkan, DX12 or Metal). Everything here is
//! best effort: when there is no adapter, the product is too big for the
//! device, or the driver reports any error, the answer is `None` and the caller
//! ([`crate::backend::matmul`]) does the product on the CPU instead. Nothing in
//! this module panics on a GPU problem, so a broken driver costs speed, never
//! the program.
//!
//! Without the `gpu` feature (and on wasm) the functions are stubs that say
//! there is no GPU.

#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
pub use imp::{adapter_name, available, matmul};

/// Whether a GPU device could be created (always `false` without the `gpu` feature).
#[cfg(not(all(feature = "gpu", not(target_arch = "wasm32"))))]
pub fn available() -> bool {
    false
}

/// The adapter's name and API (always `None` without the `gpu` feature).
#[cfg(not(all(feature = "gpu", not(target_arch = "wasm32"))))]
pub fn adapter_name() -> Option<String> {
    None
}

/// `C[m,n] = A[m,k] * B[k,n]` (always `None` without the `gpu` feature, so the
/// caller uses the CPU).
#[cfg(not(all(feature = "gpu", not(target_arch = "wasm32"))))]
pub fn matmul(_a: &[f32], _b: &[f32], _m: usize, _k: usize, _n: usize) -> Option<Vec<f32>> {
    None
}

#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    /// Rows and columns of `C` one workgroup computes. Each of its 16x16
    /// threads computes a 4x4 block, so every value loaded from shared memory
    /// is used four times from registers; that is what makes the kernel run at
    /// a useful fraction of the GPU's speed instead of being bound by memory.
    const TILE: usize = 64;

    /// The kernel. `C` is split into 64x64 tiles, one per workgroup. The
    /// workgroup walks `k` in steps of 16: it copies a 64x16 slice of `A` and a
    /// 16x64 slice of `B` into workgroup memory (zero past the edges, so sizes
    /// need not be multiples of the tile), then each thread multiplies its four
    /// rows by its four columns out of that copy. A thread's rows and columns
    /// are 16 apart rather than adjacent, so neighbouring threads read
    /// neighbouring words of workgroup memory (no bank conflicts) and write
    /// neighbouring words of `C`.
    const SHADER: &str = r"
struct Dims {
    m: u32,
    k: u32,
    n: u32,
    pad: u32,
}

@group(0) @binding(0) var<uniform> dims: Dims;
@group(0) @binding(1) var<storage, read> a: array<f32>;
@group(0) @binding(2) var<storage, read> b: array<f32>;
@group(0) @binding(3) var<storage, read_write> c: array<f32>;

const TM: u32 = 64u;
const TN: u32 = 64u;
const TK: u32 = 16u;

// tile_a[kk * TM + row], tile_b[kk * TN + col]
var<workgroup> tile_a: array<f32, 1024>;
var<workgroup> tile_b: array<f32, 1024>;

fn store(row: u32, col0: u32, v: vec4<f32>) {
    if (row >= dims.m) {
        return;
    }
    let base = row * dims.n;
    if (col0 < dims.n) { c[base + col0] = v.x; }
    if (col0 + 16u < dims.n) { c[base + col0 + 16u] = v.y; }
    if (col0 + 32u < dims.n) { c[base + col0 + 32u] = v.z; }
    if (col0 + 48u < dims.n) { c[base + col0 + 48u] = v.w; }
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>) {
    let row0 = wg.y * TM;
    let col0 = wg.x * TN;
    let tid = lid.y * 16u + lid.x;

    var acc0 = vec4<f32>(0.0);
    var acc1 = vec4<f32>(0.0);
    var acc2 = vec4<f32>(0.0);
    var acc3 = vec4<f32>(0.0);

    let tiles = (dims.k + TK - 1u) / TK;
    for (var t = 0u; t < tiles; t = t + 1u) {
        let k0 = t * TK;
        // 1024 values of each slice, four per thread; consecutive threads
        // read consecutive addresses of A (along k) and of B (along n).
        for (var j = 0u; j < 4u; j = j + 1u) {
            let i = tid + j * 256u;

            let ar = i / TK;
            let ak = i % TK;
            let gr = row0 + ar;
            let gk = k0 + ak;
            var av = 0.0;
            if (gr < dims.m && gk < dims.k) {
                av = a[gr * dims.k + gk];
            }
            tile_a[ak * TM + ar] = av;

            let bk = i / TN;
            let bc = i % TN;
            let hk = k0 + bk;
            let hc = col0 + bc;
            var bv = 0.0;
            if (hk < dims.k && hc < dims.n) {
                bv = b[hk * dims.n + hc];
            }
            tile_b[bk * TN + bc] = bv;
        }
        workgroupBarrier();

        for (var kk = 0u; kk < TK; kk = kk + 1u) {
            let pa = kk * TM + lid.y;
            let pb = kk * TN + lid.x;
            let x = vec4<f32>(tile_a[pa], tile_a[pa + 16u], tile_a[pa + 32u], tile_a[pa + 48u]);
            let y = vec4<f32>(tile_b[pb], tile_b[pb + 16u], tile_b[pb + 32u], tile_b[pb + 48u]);
            acc0 = acc0 + x.x * y;
            acc1 = acc1 + x.y * y;
            acc2 = acc2 + x.z * y;
            acc3 = acc3 + x.w * y;
        }
        workgroupBarrier();
    }

    let r = row0 + lid.y;
    let cc = col0 + lid.x;
    store(r, cc, acc0);
    store(r + 16u, cc, acc1);
    store(r + 32u, cc, acc2);
    store(r + 48u, cc, acc3);
}
";

    /// A buffer and its size in bytes.
    type Slot = Option<(wgpu::Buffer, u64)>;

    /// Buffers kept from call to call: a training loop multiplies matrices of
    /// the same few shapes every step, so after the first steps nothing is
    /// allocated. They only grow (to the next power of two, so a slowly
    /// growing size does not reallocate every time).
    #[derive(Default)]
    struct Bufs {
        a: Slot,
        b: Slot,
        c: Slot,
        read: Slot,
        /// Binds `a`, `b`, `c`; made again whenever one of them is.
        bind: Option<wgpu::BindGroup>,
    }

    /// The device and everything made once for it.
    struct Ctx {
        /// Kept alive for as long as the device.
        _instance: wgpu::Instance,
        device: wgpu::Device,
        queue: wgpu::Queue,
        pipeline: wgpu::ComputePipeline,
        layout: wgpu::BindGroupLayout,
        /// `m, k, n` of the current dispatch.
        dims: wgpu::Buffer,
        name: String,
        /// Largest storage binding, in bytes (a multiple of 4).
        max_binding: u64,
        /// Largest buffer, in bytes (a multiple of 4).
        max_buffer: u64,
        max_groups: usize,
        /// Set by any driver error the error scopes did not catch (device
        /// lost, an internal error): from then on every call says `None`.
        failed: Arc<AtomicBool>,
        /// One product at a time: the buffers are shared, and the error scopes
        /// must see only this product's errors.
        bufs: Mutex<Bufs>,
    }

    /// The process's GPU, made on first use. `None` (for good) when there is
    /// no hardware adapter, the device could not be made, or
    /// `QBNEX_ML_GPU=0` was set when it was first asked for.
    fn ctx() -> Option<&'static Ctx> {
        static CTX: OnceLock<Option<Ctx>> = OnceLock::new();
        CTX.get_or_init(|| std::panic::catch_unwind(init).ok().flatten()).as_ref()
    }

    fn init() -> Option<Ctx> {
        if std::env::var("QBNEX_ML_GPU").is_ok_and(|v| v.trim() == "0") {
            return None;
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle_from_env()
        });
        // The discrete GPU when a laptop has two: products are what it is for.
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .ok()?;
        let info = adapter.get_info();
        // A software rasterizer (WARP, lavapipe, SwiftShader) runs on the same
        // cores as the CPU product, only slower.
        if info.device_type == wgpu::DeviceType::Cpu {
            return None;
        }
        // The adapter's own limits rather than the defaults: storage buffers
        // of a gigabyte or more instead of 128 MiB.
        let limits = adapter.limits();
        if limits.max_compute_invocations_per_workgroup < 256
            || limits.max_compute_workgroup_size_x < 16
            || limits.max_compute_workgroup_size_y < 16
            || limits.max_compute_workgroup_storage_size < 8192
            || limits.max_storage_buffers_per_shader_stage < 3
        {
            return None;
        }
        let desc = wgpu::DeviceDescriptor {
            label: Some("qb-ml"),
            required_features: wgpu::Features::empty(),
            required_limits: limits.clone(),
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&desc)).ok()?;

        // wgpu's default handler panics on an error no scope caught; record it
        // instead and stop using the device.
        let failed = Arc::new(AtomicBool::new(false));
        let flag = failed.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            if !flag.swap(true, Ordering::SeqCst) {
                eprintln!("qb-ml: GPU error, products go to the CPU from now on: {}", error_text(&e));
            }
        }));
        let flag = failed.clone();
        device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::SeqCst));

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("qb-ml matmul"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("qb-ml matmul"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(2, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(3, wgpu::BufferBindingType::Storage { read_only: false }),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("qb-ml matmul"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("qb-ml matmul"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let dims = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qb-ml dims"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if let Some(e) = pollster::block_on(scope.pop()) {
            eprintln!("qb-ml: the GPU matrix kernel did not compile, products stay on the CPU: {}", error_text(&e));
            return None;
        }

        let backend = match info.backend {
            wgpu::Backend::Vulkan => "Vulkan".to_string(),
            wgpu::Backend::Metal => "Metal".to_string(),
            wgpu::Backend::Dx12 => "DX12".to_string(),
            wgpu::Backend::Gl => "OpenGL".to_string(),
            other => format!("{other:?}"),
        };
        Some(Ctx {
            _instance: instance,
            device,
            queue,
            pipeline,
            layout,
            dims,
            name: format!("{} ({backend})", info.name.trim()),
            max_binding: limits.max_storage_buffer_binding_size.min(limits.max_buffer_size) & !3,
            max_buffer: limits.max_buffer_size & !3,
            max_groups: limits.max_compute_workgroups_per_dimension as usize,
            failed,
            bufs: Mutex::new(Bufs::default()),
        })
    }

    /// What went wrong, without the kind wgpu's `Display` leads with.
    fn error_text(e: &wgpu::Error) -> String {
        match e {
            wgpu::Error::Validation { description, .. } | wgpu::Error::Internal { description, .. } => description.trim_end().to_string(),
            other => other.to_string(),
        }
    }

    /// Whether a GPU device could be created. The first call creates it.
    pub fn available() -> bool {
        ctx().is_some_and(|c| !c.failed.load(Ordering::SeqCst))
    }

    /// The adapter's name and API, e.g. `"NVIDIA GeForce RTX 3060 (Vulkan)"`.
    pub fn adapter_name() -> Option<String> {
        ctx().map(|c| c.name.clone())
    }

    /// `C[m,n] = A[m,k] * B[k,n]`, row-major, on the GPU; `None` when it cannot
    /// run there (no GPU, too big for the device, a driver error, an empty
    /// matrix), and the caller then uses the CPU.
    pub fn matmul(a: &[f32], b: &[f32], m: usize, k: usize, n: usize) -> Option<Vec<f32>> {
        matmul_limited(a, b, m, k, n, usize::MAX)
    }

    /// [`matmul`] with storage bindings held to `cap` floats, which lets the
    /// tests split a small product into chunks the way a huge one would be.
    fn matmul_limited(a: &[f32], b: &[f32], m: usize, k: usize, n: usize, cap: usize) -> Option<Vec<f32>> {
        if m == 0 || k == 0 || n == 0 || a.len() < m.checked_mul(k)? || b.len() < k.checked_mul(n)? {
            return None;
        }
        let ctx = ctx()?;
        if ctx.failed.load(Ordering::SeqCst) {
            return None;
        }
        // Indices in the shader are u32, so no binding holds more floats than that.
        let max_elems = usize::try_from(ctx.max_binding / 4).unwrap_or(usize::MAX).min(u32::MAX as usize).min(cap);
        let rows = rows_per_chunk(m, k, n, max_elems, ctx.max_groups)?;
        let run = std::panic::AssertUnwindSafe(|| ctx.run(&a[..m * k], &b[..k * n], m, k, n, rows));
        match std::panic::catch_unwind(run) {
            Ok(c) => c,
            Err(_) => {
                ctx.failed.store(true, Ordering::SeqCst);
                None
            }
        }
    }

    /// How many rows of `A` (and `C`) one dispatch takes so that its slice of
    /// `A`, all of `B` and its slice of `C` each fit in a binding of
    /// `max_elems` floats and its workgroups fit in a dispatch; `None` when
    /// `B` alone (or one row) does not fit.
    fn rows_per_chunk(m: usize, k: usize, n: usize, max_elems: usize, max_groups: usize) -> Option<usize> {
        if k.checked_mul(n)? > max_elems || n.div_ceil(TILE) > max_groups {
            return None;
        }
        let mut rows = (max_elems / k).min(max_elems / n).min(max_groups.saturating_mul(TILE));
        if rows < m && rows >= TILE {
            // whole tiles per chunk, so no workgroup of a middle chunk idles
            rows -= rows % TILE;
        }
        (rows > 0).then(|| rows.min(m))
    }

    /// Makes `slot` a buffer of at least `need` bytes (at most `cap`) unless it
    /// already is one; `true` when it made a new buffer.
    fn grow(device: &wgpu::Device, slot: &mut Slot, need: u64, cap: u64, usage: wgpu::BufferUsages, label: &str) -> bool {
        if slot.as_ref().is_some_and(|s| s.1 >= need) {
            return false;
        }
        let size = need.next_power_of_two().max(1 << 16).min(cap).max(need);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
        *slot = Some((buffer, size));
        true
    }

    impl Ctx {
        fn run(&self, a: &[f32], b: &[f32], m: usize, k: usize, n: usize, rows: usize) -> Option<Vec<f32>> {
            // A poisoned lock means a product panicked half way; treat the
            // device as broken like any other failure.
            let mut bufs = self.bufs.lock().ok()?;
            // Validation and out-of-memory errors of this product land in
            // these scopes instead of the process-wide handler.
            let oom = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
            let invalid = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
            let out = self.compute(&mut bufs, a, b, m, k, n, rows);
            let invalid = pollster::block_on(invalid.pop());
            let oom = pollster::block_on(oom.pop());
            if let Some(e) = invalid {
                // A product that passed the size checks was refused: something
                // about this device is not what the code expects.
                if !self.failed.swap(true, Ordering::SeqCst) {
                    eprintln!("qb-ml: GPU error, products go to the CPU from now on: {}", error_text(&e));
                }
                *bufs = Bufs::default();
                return None;
            }
            if oom.is_some() || out.is_none() || self.failed.load(Ordering::SeqCst) {
                // Out of video memory (or a readback that failed): free the
                // kept buffers, so a smaller product later can still fit.
                *bufs = Bufs::default();
                return None;
            }
            out
        }

        #[allow(clippy::too_many_arguments)]
        fn compute(&self, bufs: &mut Bufs, a: &[f32], b: &[f32], m: usize, k: usize, n: usize, rows: usize) -> Option<Vec<f32>> {
            use wgpu::BufferUsages as U;
            let bytes = |floats: usize| floats as u64 * 4;
            let mut rebind = bufs.bind.is_none();
            rebind |= grow(&self.device, &mut bufs.a, bytes(rows * k), self.max_binding, U::STORAGE | U::COPY_DST, "qb-ml a");
            rebind |= grow(&self.device, &mut bufs.b, bytes(k * n), self.max_binding, U::STORAGE | U::COPY_DST, "qb-ml b");
            rebind |= grow(&self.device, &mut bufs.c, bytes(rows * n), self.max_binding, U::STORAGE | U::COPY_SRC, "qb-ml c");
            grow(&self.device, &mut bufs.read, bytes(rows * n), self.max_buffer, U::MAP_READ | U::COPY_DST, "qb-ml readback");
            let (Some((abuf, _)), Some((bbuf, _)), Some((cbuf, _)), Some((read, _))) = (&bufs.a, &bufs.b, &bufs.c, &bufs.read) else {
                return None;
            };
            if rebind {
                bufs.bind = Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("qb-ml matmul"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: self.dims.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: abuf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: bbuf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: cbuf.as_entire_binding() },
                    ],
                }));
            }
            let bind = bufs.bind.as_ref()?;

            self.queue.write_buffer(bbuf, 0, bytemuck::cast_slice(b));
            let mut out = vec![0.0f32; m * n];
            let groups_x = u32::try_from(n.div_ceil(TILE)).ok()?;
            for r0 in (0..m).step_by(rows) {
                let r = rows.min(m - r0);
                self.queue.write_buffer(abuf, 0, bytemuck::cast_slice(&a[r0 * k..(r0 + r) * k]));
                let dims = [u32::try_from(r).ok()?, u32::try_from(k).ok()?, u32::try_from(n).ok()?, 0];
                self.queue.write_buffer(&self.dims, 0, bytemuck::cast_slice(&dims));
                let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("qb-ml matmul") });
                {
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("qb-ml matmul"), timestamp_writes: None });
                    pass.set_pipeline(&self.pipeline);
                    pass.set_bind_group(0, bind, &[]);
                    pass.dispatch_workgroups(groups_x, u32::try_from(r.div_ceil(TILE)).ok()?, 1);
                }
                let size = bytes(r * n);
                enc.copy_buffer_to_buffer(cbuf, 0, read, 0, size);
                self.queue.submit([enc.finish()]);
                // Each chunk waits for the one before: they share the buffers
                // and the dims uniform.
                self.read_back(read, size, &mut out[r0 * n..(r0 + r) * n])?;
            }
            Some(out)
        }

        /// Waits for the GPU and copies the first `size` bytes of `buf` into `out`.
        fn read_back(&self, buf: &wgpu::Buffer, size: u64, out: &mut [f32]) -> Option<()> {
            let slice = buf.slice(..size);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r.is_ok());
            });
            if self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).is_err() {
                // The device is gone (or hung): stop using it.
                self.failed.store(true, Ordering::SeqCst);
                return None;
            }
            if !rx.try_recv().unwrap_or(false) {
                return None;
            }
            let copied = match slice.get_mapped_range() {
                Ok(view) => {
                    let data: &[u8] = &view;
                    match bytemuck::try_cast_slice::<u8, f32>(data) {
                        Ok(floats) => out.copy_from_slice(floats),
                        // a mapping not aligned to 4 bytes: copy value by value
                        Err(_) => {
                            for (o, w) in out.iter_mut().zip(data.as_chunks::<4>().0) {
                                *o = f32::from_ne_bytes(*w);
                            }
                        }
                    }
                    true
                }
                Err(_) => false,
            };
            buf.unmap();
            copied.then_some(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::backend::matmul_cpu;

        /// Deterministic values in [-1, 1).
        fn values(len: usize, seed: u64) -> Vec<f32> {
            let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            (0..len)
                .map(|_| {
                    s ^= s << 13;
                    s ^= s >> 7;
                    s ^= s << 17;
                    (s >> 40) as f32 / (1u64 << 23) as f32 - 1.0
                })
                .collect()
        }

        fn gpu_or_skip() -> bool {
            if available() {
                eprintln!("qb-ml gpu tests on {}", adapter_name().unwrap_or_default());
                true
            } else {
                eprintln!("qb-ml gpu tests: no GPU adapter here, nothing to check");
                false
            }
        }

        /// The GPU product agrees with the CPU one to about 1e-3 of the
        /// result's largest value (the two add the terms in different orders).
        fn check(m: usize, k: usize, n: usize, cap: usize) {
            let a = values(m * k, (m * 31 + k * 7 + n) as u64);
            let b = values(k * n, (n * 17 + k * 3 + m) as u64);
            let want = matmul_cpu(&a, &b, m, k, n);
            let got = matmul_limited(&a, &b, m, k, n, cap).unwrap_or_else(|| panic!("GPU product {m}x{k}x{n} failed"));
            assert_eq!(got.len(), want.len());
            let scale = want.iter().fold(1.0f32, |s, v| s.max(v.abs()));
            for (i, (g, w)) in got.iter().zip(&want).enumerate() {
                assert!((g - w).abs() <= 1e-3 * scale, "{m}x{k}x{n}: C[{}, {}] = {g}, CPU says {w}", i / n, i % n);
            }
        }

        #[test]
        fn shapes_match_cpu() {
            if !gpu_or_skip() {
                return;
            }
            for &(m, k, n) in &[
                (1, 1, 1),
                (17, 33, 9),
                (128, 64, 200),
                (300, 1, 5),
                (1, 300, 1),
                (64, 64, 64),
                (65, 15, 129),
                (3, 4097, 70),
                (96, 8192, 33),
            ] {
                check(m, k, n, usize::MAX);
            }
        }

        #[test]
        fn chunks_of_rows_match_cpu() {
            if !gpu_or_skip() {
                return;
            }
            // 6400 floats per binding: 64 rows per chunk, five chunks
            check(300, 64, 50, 6400);
            // fewer than a tile of rows per chunk
            check(37, 200, 30, 6000);
        }

        #[test]
        fn chunk_sizes() {
            assert_eq!(rows_per_chunk(300, 64, 50, 6400, 65535), Some(64));
            assert_eq!(rows_per_chunk(10, 64, 50, 6400, 65535), Some(10));
            assert_eq!(rows_per_chunk(37, 200, 30, 6000, 65535), Some(30));
            // B does not fit
            assert_eq!(rows_per_chunk(4, 100, 100, 9999, 65535), None);
            // too many columns for one dispatch
            assert_eq!(rows_per_chunk(4, 1, 64 * 3 + 1, 1 << 20, 3), None);
            // rows held to what a dispatch can take
            assert_eq!(rows_per_chunk(1000, 1, 1, 1 << 20, 2), Some(128));
        }

        #[test]
        fn bad_input_is_none() {
            assert!(matmul(&[], &[], 0, 3, 3).is_none());
            assert!(matmul(&[1.0; 3], &[1.0; 3], 2, 3, 1).is_none());
        }

        #[test]
        fn repeated_calls_reuse_buffers() {
            if !gpu_or_skip() {
                return;
            }
            for _ in 0..3 {
                check(50, 40, 30, usize::MAX);
                check(200, 100, 150, usize::MAX);
            }
        }

        /// `cargo test -p qb-ml --features gpu --release gpu:: -- --ignored --nocapture`
        #[test]
        #[ignore]
        fn bench_1024() {
            if !gpu_or_skip() {
                return;
            }
            let s = 1024;
            let a = values(s * s, 1);
            let b = values(s * s, 2);
            let flops = 2.0 * (s * s * s) as f64;
            matmul(&a, &b, s, s, s).expect("GPU product");
            let t = std::time::Instant::now();
            let runs = 5;
            for _ in 0..runs {
                matmul(&a, &b, s, s, s).expect("GPU product");
            }
            let gpu = t.elapsed().as_secs_f64() / runs as f64;
            let t = std::time::Instant::now();
            let want = matmul_cpu(&a, &b, s, s, s);
            let cpu = t.elapsed().as_secs_f64();
            let got = matmul(&a, &b, s, s, s).expect("GPU product");
            let scale = want.iter().fold(1.0f32, |m, v| m.max(v.abs()));
            assert!(got.iter().zip(&want).all(|(g, w)| (g - w).abs() <= 1e-3 * scale));
            eprintln!(
                "1024^3: GPU {:.2} ms ({:.0} GFLOP/s, with upload and readback), CPU {:.2} ms ({:.0} GFLOP/s)",
                gpu * 1e3,
                flops / gpu / 1e9,
                cpu * 1e3,
                flops / cpu / 1e9
            );
        }
    }
}
