//! Headless GPU tests: render offscreen, read the pixels back. Every test
//! skips (passes with a note) when the machine has no GPU adapter at all,
//! hardware or software. No windows are opened.

use qb_gpu::blit::Blitter;
use qb_gpu::maptri::MapTriangle3d;
use qb_gpu::{Gpu, Target};

mod common;
use common::gpu;

fn px(rgba: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

/// 0xAARRGGBB -> RGBA bytes as read back from an RGBA8 target.
fn rgba_of(c: u32) -> [u8; 4] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 0xFF]
}

const FB: [u32; 8] = [
    0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF, 0xFFFF_FFFF, //
    0xFF12_3456, 0xFF80_8080, 0xFF00_0000, 0xFFFE_DCBA,
];

#[test]
fn blit_scales_framebuffer_pixels_exactly() {
    let Some(g) = gpu() else { return };
    let mut t = Target::offscreen(&g, 8, 4);
    let mut b = Blitter::new(&g, t.format());
    let f = t.frame(&g).expect("offscreen frame");
    b.draw_rect(&g, &f, &FB, 4, 2, (0, 0, 8, 4));
    f.present(&g);
    let out = t.read_rgba(&g).expect("readback");
    for y in 0..4 {
        for x in 0..8 {
            assert_eq!(px(&out, 8, x, y), rgba_of(FB[((y / 2) * 4 + x / 2) as usize]), "pixel {x},{y}");
        }
    }
}

#[test]
fn blit_letterboxes_when_the_aspect_differs() {
    let Some(g) = gpu() else { return };
    let mut t = Target::offscreen(&g, 8, 8);
    let mut b = Blitter::new(&g, t.format());
    let f = t.frame(&g).expect("offscreen frame");
    b.draw_rect(&g, &f, &FB, 4, 2, (0, 2, 8, 4));
    f.present(&g);
    let out = t.read_rgba(&g).expect("readback");
    // 4x2 scaled 2x into rows 2..6; black bars above and below.
    for x in 0..8 {
        for y in [0, 1, 6, 7] {
            assert_eq!(px(&out, 8, x, y), [0, 0, 0, 255], "bar {x},{y}");
        }
        for y in 2..6 {
            assert_eq!(px(&out, 8, x, y), rgba_of(FB[(((y - 2) / 2) * 4 + x / 2) as usize]), "image {x},{y}");
        }
    }
}

#[test]
fn fit_size_and_texture_scale_down_to_the_limit() {
    use qb_gpu::{fit_size, fit_texture};
    assert_eq!(fit_size(100, 50, 8192), (100, 50));
    assert_eq!(fit_size(16384, 100, 8192), (8192, 50));
    assert_eq!(fit_size(10, 40000, 8000), (2, 8000));
    assert_eq!(fit_size(0, 0, 10), (1, 1));
    let (t, w, h) = fit_texture(&[1u32, 2, 3, 4], 4, 1, 2);
    assert_eq!((&t[..], w, h), (&[1u32, 3][..], 2, 1));
    // short data padded
    let (t, w, h) = fit_texture(&[7u32], 2, 1, 16);
    assert_eq!((&t[..], w, h), (&[7u32, 0][..], 2, 1));
}

#[test]
fn oversized_and_short_images_do_not_panic() {
    let Some(g) = gpu() else { return };
    let max = g.max_texture_size();
    let w = max + 2;
    // a framebuffer wider than the device allows, red then green halves
    let fb: Vec<u32> = (0..w * 2).map(|i| if i % w < w / 2 { 0xFFFF_0000 } else { 0xFF00_FF00 }).collect();
    let mut t = Target::offscreen(&g, 8, 4);
    let mut b = Blitter::new(&g, t.format());
    let f = t.frame(&g).expect("frame");
    b.draw_rect(&g, &f, &fb, w, 2, (0, 0, 8, 4));
    f.present(&g);
    let out = t.read_rgba(&g).expect("readback");
    assert_eq!(px(&out, 8, 1, 1), [255, 0, 0, 255]);
    assert_eq!(px(&out, 8, 6, 1), [0, 255, 0, 255]);
    // short texture data and an oversized offscreen target are clamped, not rejected
    let _ = MapTriangle3d::new(&g, t.format()).source(&g, &[u32::MAX; 2], 4, 4);
    assert!(!g.failed());
    let big = Target::offscreen(&g, w, 1);
    assert_eq!(big.size().0, max);
}

#[test]
fn device_errors_set_a_flag_instead_of_panicking() {
    let Some(g) = gpu() else { return };
    assert!(!g.failed());
    // MAP_READ with MAP_WRITE is a validation error: wgpu's default handler panics
    let _ = g.device.create_buffer(&qb_gpu::wgpu::BufferDescriptor {
        label: None,
        size: 4,
        usage: qb_gpu::wgpu::BufferUsages::MAP_READ | qb_gpu::wgpu::BufferUsages::MAP_WRITE,
        mapped_at_creation: false,
    });
    assert!(g.failed());
    // another device is not affected
    let Some(h) = Gpu::headless() else { return };
    assert!(!h.failed());
}

/// A lost device (here destroyed) marks the GPU failed, as an error does, so
/// its holder falls back to software instead of drawing into nothing.
#[test]
fn lost_device_marks_the_gpu_failed() {
    let Some(g) = gpu() else { return };
    assert!(!g.failed());
    g.device.destroy();
    let _ = g.device.poll(qb_gpu::wgpu::PollType::wait_indefinitely());
    assert!(g.failed());
}
