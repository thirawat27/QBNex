//! Without the `gpu` feature (and on wasm) there is no device: [`available`]
//! says so, no tensor is ever placed on the GPU, and the functions that need
//! a buffer cannot be reached (a [`Buf`] cannot exist).

use std::sync::Arc;

// the kernels are still declared in this build, only never compiled
#[allow(dead_code)]
pub struct Kernel {
    pub name: &'static str,
    pub src: &'static str,
    pub trusted: bool,
}

/// A GPU buffer; this build has none.
pub enum Buf {}

impl Buf {
    pub fn len(&self) -> usize {
        match *self {}
    }

    pub fn is_empty(&self) -> bool {
        match *self {}
    }
}

pub fn available() -> bool {
    false
}

pub fn adapter_name() -> Option<String> {
    None
}

pub(crate) fn on_metal() -> bool {
    false
}

pub fn max_elems() -> usize {
    0
}

pub fn memory_in_use() -> u64 {
    0
}

pub fn memory_cached() -> u64 {
    0
}

pub fn empty_cache() {}

pub fn synchronize() {}

pub fn flush() {}

pub fn profile_take() -> Vec<(&'static str, u64, f64)> {
    Vec::new()
}

pub fn alloc(_len: usize) -> Arc<Buf> {
    unreachable!("qb-ml was built without the gpu feature")
}

pub fn upload(_data: &[f32]) -> Arc<Buf> {
    unreachable!("qb-ml was built without the gpu feature")
}

pub fn upload_u32(_data: &[u32]) -> Arc<Buf> {
    unreachable!("qb-ml was built without the gpu feature")
}

pub fn download(b: &Buf) -> Vec<f32> {
    match *b {}
}

pub const VIEW_ALIGN: usize = 256;

pub fn view(arena: &Arc<Buf>, _at: usize, _len: usize) -> Arc<Buf> {
    match **arena {}
}

pub fn copy(src: &Buf, _from: usize, _dst: &Buf, _to: usize, _len: usize) {
    match *src {}
}

pub fn launch(_k: &'static Kernel, _params: &[u32], bufs: &[&Buf], _groups: [u32; 3]) {
    if let Some(b) = bufs.first() {
        match **b {}
    }
    unreachable!("qb-ml was built without the gpu feature")
}
