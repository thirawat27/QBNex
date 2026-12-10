//! Presenting the window frame through the GPU (feature `gpu`).
//!
//! Hardware images are drawn here from their list ([`draw_list`]). Any other
//! SCREEN frame is composed by the CPU (the reference);
//! only the last step — scaling it into the window per [`raster::layout`] —
//! runs on the GPU instead of `raster::scale_to_window` + softbuffer. When
//! no adapter or surface is available (or `QB_GPU=off`), the window keeps
//! the software presenter; it switches to it when the device reports an error.

use std::sync::Arc;

use qb_gpu::blit::Blitter;
use qb_gpu::{wgpu, Frame, Gpu, GpuError, Target};
use winit::window::Window;

use crate::gfx::canvas::{List, Op};
use crate::raster::Layout;
use qb_gpu::canvas::{Canvas, Quad, Run, Texels};

/// The destination rectangle (x, y, w, h) of a [`Layout`].
pub fn layout_rect(l: &Layout) -> (i32, i32, u32, u32) {
    (l.x1, l.y1, l.scaled_w.max(0) as u32, l.scaled_h.max(0) as u32)
}

/// Draws the frame `px` (`w`×`h`, `0xAARRGGBB`) into `frame` as
/// `raster::scale_to_window` would: black outside the layout rectangle,
/// bilinear when the layout is smooth.
pub fn draw_layout(gpu: &Gpu, blit: &mut Blitter, frame: &Frame, px: &[u32], w: usize, h: usize, l: &Layout) {
    blit.smooth = l.smooth;
    blit.draw_rect(gpu, frame, px, w as u32, h as u32, layout_rect(l));
}

/// Whether the middle one of `n` pixels takes the later of the two source pixels it falls
/// between when `m` are spread over them. `_PUTIMAGE` adds up its steps from just inside
/// the first pixel, so the rounding of that sum decides.
fn middle_up(first: i32, m: i32, n: i32) -> bool {
    if m % 2 != 0 || n % 2 == 0 || n == 1 {
        return false;
    }
    let (from, to) = (f64::from(first) - 0.499_999, f64::from(first + m - 1) + 0.499_999);
    let step = (to - from) / f64::from(n - 1);
    let mut at = from;
    for _ in 0..n / 2 {
        at += step;
    }
    crate::gfx::qbr_d2l(at) == first + m / 2
}

/// Draws the list of a hardware image as a picture of its size; its view.
pub fn draw_list<'c>(gpu: &Gpu, canvas: &'c mut Canvas, l: &List) -> &'c wgpu::TextureView {
    let mut quads: Vec<Quad> = Vec::with_capacity(l.ops.len());
    let mut runs: Vec<Run> = Vec::new();
    let mut last = (u64::MAX, false);
    for op in &l.ops {
        let (quad, tex, blend) = match op {
            Op::Fill { x1, y1, x2, y2, col, blend } => {
                let [b, g, r, a] = col.to_le_bytes();
                let rect = [*x1, *y1, x2 - x1 + 1, y2 - y1 + 1];
                (Quad { rect, src: [0, 0, 1, 1], mid: 0, color: [r, g, b, a] }, None, *blend)
            }
            Op::Image { shot, d, s, blend } => {
                // the destination in order; a side that is turned over swaps the source
                let (mut d, mut s) = (*d, *s);
                for (a, b) in [(0, 2), (1, 3)] {
                    if d[b] < d[a] {
                        d.swap(a, b);
                        s.swap(a, b);
                    }
                }
                let (w, h) = (d[2] - d[0] + 1, d[3] - d[1] + 1);
                let (sx, sy) = (s[0].min(s[2]), s[1].min(s[3]));
                let (sw, sh) = ((s[2] - s[0]).abs() + 1, (s[3] - s[1]).abs() + 1);
                let mid = u32::from(middle_up(sx, sw, w)) | u32::from(middle_up(sy, sh, h)) << 1;
                let turn = |len: i32, over: bool| if over { -len } else { len };
                let src = [sx, sy, turn(sw, s[2] < s[0]), turn(sh, s[3] < s[1])];
                let t = Texels { id: shot.id, w: shot.w, h: shot.h, px: &shot.px };
                (Quad { rect: [d[0], d[1], w, h], src, mid, color: [255; 4] }, Some(t), *blend)
            }
        };
        let key = (tex.map_or(0, |t| t.id), blend);
        if key != last {
            runs.push(Run { tex, blend, first: quads.len() as u32, count: 0 });
            last = key;
        }
        quads.push(quad);
        if let Some(r) = runs.last_mut() {
            r.count += 1;
        }
    }
    canvas.render(gpu, l.w, l.h, &quads, &runs)
}

/// GPU presenter of one window.
pub struct Present {
    gpu: Gpu,
    target: Target,
    blit: Blitter,
    canvas: Canvas,
}

impl Present {
    pub fn new(window: Arc<Window>) -> Result<Present, GpuError> {
        let (gpu, target) = Gpu::for_window(window)?;
        let blit = Blitter::new(&gpu, target.format());
        let canvas = Canvas::new(&gpu);
        if gpu.failed() {
            return Err(GpuError("the GPU presenter could not be set up".into()));
        }
        Ok(Present { gpu, target, blit, canvas })
    }

    /// The device reported an error: the window should switch to the
    /// software presenter instead of drawing through it again.
    pub fn failed(&self) -> bool {
        self.gpu.failed()
    }

    pub fn adapter_name(&self) -> String {
        self.gpu.adapter_name()
    }

    /// The next frame of a `win_w`×`win_h` window; None when the surface
    /// cannot give one now (minimised, lost). Waiting for it (vertical sync)
    /// happens here, before the caller takes the lock of the pixels it draws.
    pub fn acquire(&mut self, win_w: u32, win_h: u32) -> Option<Frame> {
        if self.target.size() != (win_w, win_h) {
            self.target.resize(&self.gpu, win_w, win_h);
        }
        self.target.frame(&self.gpu)
    }

    /// Draws `px` into `frame` with layout `l` (black when there is no picture).
    pub fn draw(&mut self, frame: &Frame, px: &[u32], w: usize, h: usize, l: &Layout) {
        if w > 0 && h > 0 && px.len() >= w * h {
            draw_layout(&self.gpu, &mut self.blit, frame, &px[..w * h], w, h, l);
        } else {
            self.blit.clear(&self.gpu, frame);
        }
    }

    /// Draws the picture of `list` into `frame` with layout `l`.
    pub fn draw_list(&mut self, frame: &Frame, list: &List, l: &Layout) {
        let view = draw_list(&self.gpu, &mut self.canvas, list);
        self.blit.smooth = l.smooth;
        self.blit.draw_view(&self.gpu, frame, view, layout_rect(l));
    }

    pub fn present(&self, frame: Frame) {
        frame.present(&self.gpu);
    }
}
