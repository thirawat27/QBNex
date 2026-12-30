//! Draws a scene on the processor: the picture `qb_gpu::scene::SceneRenderer` draws, for a
//! computer without a usable graphics card and for the browser build. The rules are those of
//! its pipeline and shader: pixel centres with the top-left rule, 8 bits of subpixel
//! precision, no culling, a depth buffer that is written by every pixel drawn, perspective
//! correct attributes, bilinear textures that repeat, Lambert light per pixel, source-over
//! blending. A `_SHADER` is the one thing it cannot run: such a mesh gets the default light.

use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::camera::Camera;
use crate::{Image, Light, Lighting, MAX_LIGHTS, Model, normal_matrix};

/// One model drawn with a world transform.
#[derive(Clone, Copy)]
pub struct Instance<'a> {
    pub model: &'a Model,
    pub transform: Mat4,
}

/// Positions are rounded to 1/256 of a pixel, as graphics cards do.
const SUBPIXEL: i64 = 256;
/// Triangles reach this many half screens from the middle before they are cut at the side:
/// far enough that few are, near enough for the edge functions to fit 64 bits.
const GUARD: f32 = 16.0;
/// Triangles collected before they are drawn (they take about 200 bytes each).
const BATCH: usize = 1 << 15;
/// Pixels of triangle area from which a second thread pays for its start.
#[cfg(not(target_arch = "wasm32"))]
const THREADED_AREA: u64 = 30_000;
#[cfg(not(target_arch = "wasm32"))]
const MAX_THREADS: usize = 8;

/// What is interpolated over a triangle.
#[derive(Clone, Copy)]
struct Vertex {
    clip: Vec4,
    world: Vec3,
    normal: Vec3,
    uv: Vec2,
}

impl Vertex {
    fn lerp(&self, to: &Vertex, t: f32) -> Vertex {
        Vertex {
            clip: self.clip.lerp(to.clip, t),
            world: self.world.lerp(to.world, t),
            normal: self.normal.lerp(to.normal, t),
            uv: self.uv.lerp(to.uv, t),
        }
    }
}

/// A linear function of the pixel: the value at the first corner and the changes towards
/// the second and third.
#[derive(Clone, Copy)]
struct Plane<T> {
    at: T,
    d1: T,
    d2: T,
}

impl<T: Copy + std::ops::Add<Output = T> + std::ops::Sub<Output = T> + std::ops::Mul<f32, Output = T>> Plane<T> {
    fn new(v: [T; 3]) -> Plane<T> {
        Plane { at: v[0], d1: v[1] - v[0], d2: v[2] - v[0] }
    }

    fn eval(&self, b1: f32, b2: f32) -> T {
        self.at + self.d1 * b1 + self.d2 * b2
    }
}

/// A triangle on the screen, its corners in the order that makes `area` positive.
struct Triangle<'a> {
    x: [i64; 3],
    y: [i64; 3],
    area: i64,
    front: bool,
    z: Plane<f32>,
    /// 1/w, and the attributes divided by w: linear on the screen
    inv_w: Plane<f32>,
    world: Plane<Vec3>,
    normal: Plane<Vec3>,
    uv: Plane<Vec2>,
    base: Vec4,
    texture: Option<&'a Image>,
}

/// A light as the pixels use it.
#[derive(Clone, Copy)]
enum Lamp {
    /// `to`: the unit vector towards the light
    Sun { to: Vec3, color: Vec3 },
    Point { at: Vec3, color: Vec3, range: f32 },
}

struct Lamps {
    ambient: Vec3,
    list: Vec<Lamp>,
}

impl Lamps {
    fn new(l: &Lighting) -> Lamps {
        let lamp = |l: &Light| match *l {
            Light::Directional { direction, color, intensity } => Lamp::Sun { to: -direction.normalize_or_zero(), color: Vec3::from(color) * intensity },
            Light::Point { position, color, intensity, range } => Lamp::Point { at: position, color: Vec3::from(color) * intensity, range },
        };
        Lamps { ambient: Vec3::from(l.ambient), list: l.lights.iter().take(MAX_LIGHTS).map(lamp).collect() }
    }

    fn at(&self, n: Vec3, world: impl Fn() -> Vec3) -> Vec3 {
        let mut light = self.ambient;
        for lamp in &self.list {
            light += match *lamp {
                Lamp::Sun { to, color } => color * n.dot(to).max(0.0),
                Lamp::Point { at, color, range } => {
                    let d = at - world();
                    let dist = d.length();
                    let fall = if range > 0.0 {
                        let k = dist / range;
                        1.0 / (1.0 + k * k)
                    } else {
                        1.0 / (dist * dist).max(1e-6)
                    };
                    color * (n.dot(d / dist.max(1e-6)).max(0.0) * fall)
                }
            };
        }
        light
    }
}

/// The buffers of a renderer, kept from frame to frame.
#[derive(Default)]
pub struct Renderer {
    depth: Vec<f32>,
    vertices: Vec<Vertex>,
}

impl Renderer {
    /// Draws `instances` in their order into `px` (`w`×`h`, `0xAARRGGBB`, colours multiplied
    /// by their alpha), after filling it with `clear` (RGBA, not multiplied).
    #[allow(clippy::too_many_arguments)]
    pub fn render(&mut self, px: &mut [u32], w: u32, h: u32, camera: &Camera, lighting: &Lighting, clear: [f32; 4], instances: &[Instance]) {
        let (width, height) = (w as usize, h as usize);
        let px = &mut px[..width * height];
        let [r, g, b, a] = clear;
        px.fill(pack(Vec4::new(r * a, g * a, b * a, a)));
        if px.is_empty() {
            return;
        }
        self.depth.clear();
        self.depth.resize(px.len(), 1.0);
        let view_proj = camera.view_proj(w as f32 / h as f32);
        let lamps = Lamps::new(lighting);
        let mut batch = Vec::new();
        for inst in instances {
            for part in &inst.model.parts {
                let m = inst.transform * part.local;
                let nm = normal_matrix(m);
                let mvp = view_proj * m;
                self.vertices.clear();
                self.vertices.extend(part.verts.iter().map(|v| {
                    let pos = Vec3::from(v.pos);
                    Vertex { clip: mvp * pos.extend(1.0), world: m.transform_point3(pos), normal: nm * Vec3::from(v.normal), uv: Vec2::from(v.uv) }
                }));
                let base = Vec4::from(part.material.base_color);
                let texture = part.material.texture.and_then(|i| inst.model.images.get(i)).filter(|i| i.width > 0 && i.height > 0);
                for t in part.idx.as_chunks::<3>().0 {
                    let [Some(a), Some(b), Some(c)] = t.map(|i| self.vertices.get(i as usize)) else { continue };
                    clip([*a, *b, *c], |corners| batch.extend(setup(corners, w, h, base, texture)));
                    if batch.len() >= BATCH {
                        draw(&batch, px, &mut self.depth, width, &lamps);
                        batch.clear();
                    }
                }
            }
        }
        draw(&batch, px, &mut self.depth, width, &lamps);
    }
}

/// Distances to the six planes a triangle is cut at (inside: not negative).
fn planes(c: Vec4) -> [f32; 6] {
    let side = GUARD * c.w;
    [c.z, c.w - c.z, side - c.x, side + c.x, side - c.y, side + c.y]
}

/// Gives `out` the triangles of what is left of `t` between the near and the far plane.
fn clip(t: [Vertex; 3], mut out: impl FnMut([Vertex; 3])) {
    if t.iter().any(|v| !v.clip.is_finite()) {
        return;
    }
    let d = t.map(|v| planes(v.clip));
    if (0..6).any(|p| d.iter().all(|d| d[p] < 0.0)) {
        return;
    }
    let crossed = |p: usize| d.iter().any(|d| d[p] < 0.0);
    if !(0..6).any(crossed) {
        out(t);
        return;
    }
    let mut poly = t.to_vec();
    for p in (0..6).filter(|&p| crossed(p)) {
        let from = std::mem::take(&mut poly);
        for (i, v) in from.iter().enumerate() {
            let next = &from[(i + 1) % from.len()];
            let (dv, dn) = (planes(v.clip)[p], planes(next.clip)[p]);
            if dv >= 0.0 {
                poly.push(*v);
            }
            if (dv < 0.0) != (dn < 0.0) {
                poly.push(v.lerp(next, dv / (dv - dn)));
            }
        }
    }
    for i in 2..poly.len() {
        out([poly[0], poly[i - 1], poly[i]]);
    }
}

fn setup<'a>(mut v: [Vertex; 3], w: u32, h: u32, base: Vec4, texture: Option<&'a Image>) -> Option<Triangle<'a>> {
    if v.iter().any(|v| v.clip.w <= 0.0) {
        return None; // only the eye itself, with nothing in front of the near plane
    }
    let place = |v: &Vertex| {
        let (x, y) = (v.clip.x / v.clip.w, v.clip.y / v.clip.w);
        let fixed = |ndc: f32, size: u32| ((f64::from(ndc) + 1.0) * 0.5 * f64::from(size) * SUBPIXEL as f64).round() as i64;
        (fixed(x, w), fixed(-y, h))
    };
    let mut at = [place(&v[0]), place(&v[1]), place(&v[2])];
    let twice = |p: &[(i64, i64); 3]| (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
    let mut area = twice(&at);
    if area == 0 {
        return None;
    }
    // y goes down here: a triangle whose corners run counterclockwise to the eye (its front)
    // has a negative area
    let front = area < 0;
    if front {
        v.swap(1, 2);
        at.swap(1, 2);
        area = -area;
    }
    let iw = v.map(|v| 1.0 / v.clip.w);
    Some(Triangle {
        x: at.map(|p| p.0),
        y: at.map(|p| p.1),
        area,
        front,
        z: Plane::new([0, 1, 2].map(|i| v[i].clip.z * iw[i])),
        inv_w: Plane::new(iw),
        world: Plane::new([0, 1, 2].map(|i| v[i].world * iw[i])),
        normal: Plane::new([0, 1, 2].map(|i| v[i].normal * iw[i])),
        uv: Plane::new([0, 1, 2].map(|i| v[i].uv * iw[i])),
        base,
        texture,
    })
}

/// Draws the triangles, in order, into rows of pixels: bands of rows on several threads
/// when there is enough to do.
fn draw(batch: &[Triangle], px: &mut [u32], depth: &mut [f32], width: usize, lamps: &Lamps) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let rows = px.len() / width;
        // (the area is twice the triangle's, in subpixels)
        let screen = (px.len() as i64) * 2 * SUBPIXEL * SUBPIXEL;
        let area: u64 = batch.iter().map(|t| t.area.min(screen) as u64 / (2 * SUBPIXEL * SUBPIXEL) as u64 + 1).sum();
        let threads = std::thread::available_parallelism().map_or(1, usize::from).min(MAX_THREADS);
        if threads > 1 && area > THREADED_AREA {
            let band = rows.div_ceil(threads * 4).max(1);
            let bands = std::sync::Mutex::new(px.chunks_mut(band * width).zip(depth.chunks_mut(band * width)).enumerate());
            let work = || {
                loop {
                    let next = bands.lock().unwrap_or_else(|e| e.into_inner()).next();
                    let Some((i, (px, depth))) = next else { break };
                    draw_band(batch, px, depth, width, i * band, lamps);
                }
            };
            std::thread::scope(|s| {
                for _ in 1..threads {
                    // a thread that cannot be made leaves its bands to the others
                    let _ = std::thread::Builder::new().spawn_scoped(s, work);
                }
                work();
            });
            return;
        }
    }
    draw_band(batch, px, depth, width, 0, lamps);
}

/// Draws the triangles into the rows from `top` that `px` holds.
fn draw_band(batch: &[Triangle], px: &mut [u32], depth: &mut [f32], width: usize, top: usize, lamps: &Lamps) {
    let rows = px.len() / width;
    for t in batch {
        let (lo, hi) = t.y.iter().fold((i64::MAX, i64::MIN), |(lo, hi), &y| (lo.min(y), hi.max(y)));
        // rows whose centre is between the lowest and the highest corner
        let first = centre_from(lo).max(top as i64);
        let end = centre_from(hi + 1).min((top + rows) as i64);
        for y in first..end {
            let at = (y as usize - top) * width;
            t.row(y, &mut px[at..at + width], &mut depth[at..at + width], lamps);
        }
    }
}

/// The first pixel whose centre is at `v` (in subpixels) or after it.
fn centre_from(v: i64) -> i64 {
    (v - SUBPIXEL / 2 + SUBPIXEL - 1).div_euclid(SUBPIXEL)
}

impl Triangle<'_> {
    /// The edge function of the edge from corner `a` to `b` at the centre of pixel 0 of row
    /// `y`, its step to the next pixel, and what it must reach there: pixels on a top or a
    /// left edge belong to the triangle, those on another edge to its neighbour.
    fn edge(&self, a: usize, b: usize, y: i64) -> (i64, i64, i64) {
        let (dx, dy) = (self.x[b] - self.x[a], self.y[b] - self.y[a]);
        let e = dx * (y * SUBPIXEL + SUBPIXEL / 2 - self.y[a]) - dy * (SUBPIXEL / 2 - self.x[a]);
        let owns = dy < 0 || (dy == 0 && dx > 0);
        (e, -dy * SUBPIXEL, i64::from(!owns))
    }

    fn row(&self, y: i64, px: &mut [u32], depth: &mut [f32], lamps: &Lamps) {
        let edges = [self.edge(1, 2, y), self.edge(2, 0, y), self.edge(0, 1, y)];
        let (mut first, mut end) = (0, px.len() as i64);
        for (e, step, least) in edges {
            let need = least - e; // step * x >= need
            match step.cmp(&0) {
                std::cmp::Ordering::Greater => first = first.max(-(-need).div_euclid(step)),
                std::cmp::Ordering::Less => end = end.min((-need).div_euclid(-step) + 1),
                std::cmp::Ordering::Equal if need > 0 => return,
                std::cmp::Ordering::Equal => {}
            }
        }
        if first >= end {
            return;
        }
        let per_area = 1.0 / self.area as f64;
        // the weights of the second and the third corner along the row
        let [_, (e1, s1, _), (e2, s2, _)] = edges;
        let (b1, d1) = (((e1 + s1 * first) as f64 * per_area) as f32, (s1 as f64 * per_area) as f32);
        let (b2, d2) = (((e2 + s2 * first) as f64 * per_area) as f32, (s2 as f64 * per_area) as f32);
        let span = first as usize..end as usize;
        for (i, (p, d)) in px[span.clone()].iter_mut().zip(&mut depth[span]).enumerate() {
            let (b1, b2) = (b1 + d1 * i as f32, b2 + d2 * i as f32);
            let z = self.z.eval(b1, b2).clamp(0.0, 1.0);
            if z < *d {
                *d = z;
                *p = over(*p, self.shade(b1, b2, lamps));
            }
        }
    }

    fn shade(&self, b1: f32, b2: f32, lamps: &Lamps) -> Vec4 {
        let w = 1.0 / self.inv_w.eval(b1, b2);
        let normal = (self.normal.eval(b1, b2) * w).normalize_or_zero();
        let light = lamps.at(if self.front { normal } else { -normal }, || self.world.eval(b1, b2) * w);
        let mut base = self.base;
        if let Some(image) = self.texture {
            base *= sample(image, self.uv.eval(b1, b2) * w);
        }
        (base.truncate() * light).extend(base.w).clamp(Vec4::ZERO, Vec4::ONE)
    }
}

/// The bilinear texture value at `uv`; the texture repeats.
fn sample(image: &Image, uv: Vec2) -> Vec4 {
    let axis = |t: f32, size: u32| {
        let t = (t - t.floor()) * size as f32 - 0.5;
        let low = t.floor();
        let wrap = |i: i64| i.rem_euclid(i64::from(size)) as usize;
        (wrap(low as i64), wrap(low as i64 + 1), t - low)
    };
    let (x0, x1, fx) = axis(uv.x, image.width);
    let (y0, y1, fy) = axis(uv.y, image.height);
    let texels = image.rgba.as_chunks::<4>().0;
    let at = |x: usize, y: usize| texels.get(y * image.width as usize + x).map_or(Vec4::ZERO, |t| Vec4::from(t.map(f32::from)));
    let top = at(x0, y0).lerp(at(x1, y0), fx);
    let bottom = at(x0, y1).lerp(at(x1, y1), fx);
    top.lerp(bottom, fy) * (1.0 / 255.0)
}

/// `src` (not multiplied by its alpha) blended over a pixel of the picture.
fn over(under: u32, src: Vec4) -> u32 {
    let color = src.truncate() * src.w;
    if src.w >= 1.0 {
        return pack(color.extend(1.0));
    }
    let [b, g, r, a] = under.to_le_bytes().map(|c| f32::from(c) / 255.0);
    pack(color.extend(src.w) + Vec4::new(r, g, b, a) * (1.0 - src.w))
}

fn pack(c: Vec4) -> u32 {
    let [r, g, b, a] = (c.clamp(Vec4::ZERO, Vec4::ONE) * 255.0 + 0.5).to_array().map(|v| v as u8);
    u32::from_le_bytes([b, g, r, a])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Projection;
    use crate::{Material, transform};

    const DARK: Lighting = Lighting { ambient: [0.0; 3], lights: Vec::new() };

    fn lit() -> Lighting {
        Lighting { ambient: [1.0; 3], ..DARK }
    }

    fn from_front(height: f32) -> Camera {
        Camera::orthographic(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, height)
    }

    fn picture(w: u32, h: u32, camera: &Camera, lighting: &Lighting, instances: &[Instance]) -> Vec<u32> {
        let mut px = vec![0; (w * h) as usize];
        Renderer::default().render(&mut px, w, h, camera, lighting, [0.0; 4], instances);
        px
    }

    fn still(model: &Model) -> Instance<'_> {
        Instance { model, transform: Mat4::IDENTITY }
    }

    fn color(c: [f32; 4]) -> Material {
        Material { base_color: c, texture: None }
    }

    /// Triangles that share edges: every pixel of the square belongs to one of them, none to
    /// two, for any place of the square between the pixels.
    #[test]
    fn neighbours_share_no_pixel_and_leave_no_gap() {
        let corners = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0], [0.1, 0.2, 0.0]];
        let fan = [0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4];
        let mesh = |idx: &[u32]| Model::from_arrays(&corners, &[], &[], idx, color([1.0; 4]), None).unwrap();
        for k in 0..32 {
            let turn = Mat4::from_rotation_z(k as f32 * 0.21) * Mat4::from_translation(Vec3::splat(k as f32 * 0.013));
            let covered = |m: &Model| -> Vec<bool> { picture(64, 64, &from_front(4.0), &lit(), &[Instance { model: m, transform: turn }]).iter().map(|&p| p != 0).collect() };
            let whole = covered(&mesh(&[0, 1, 2, 0, 2, 3]));
            let mut times = vec![0; whole.len()];
            for t in fan.as_chunks::<3>().0 {
                for (n, c) in times.iter_mut().zip(covered(&mesh(t))) {
                    *n += u32::from(c);
                }
            }
            assert!(times.iter().zip(&whole).all(|(&n, &w)| n == u32::from(w)), "turn {k}");
            assert!((1000..=1050).contains(&times.iter().sum::<u32>()), "turn {k}: about 32x32 pixels");
        }
    }

    #[test]
    fn the_nearer_part_is_in_front() {
        let (red, blue) = (Model::cube(1.0, color([1.0, 0.0, 0.0, 1.0])), Model::cube(2.0, color([0.0, 0.0, 1.0, 1.0])));
        let near = Instance { model: &red, transform: Mat4::from_translation(Vec3::new(0.0, 0.0, 2.0)) };
        for order in [[near, still(&blue)], [still(&blue), near]] {
            let px = picture(32, 32, &from_front(4.0), &lit(), &order);
            assert_eq!(px[16 * 32 + 16], 0xFFFF_0000);
            assert_eq!(px[16 * 32 + 9], 0xFF00_00FF);
            assert_eq!(px[0], 0);
        }
    }

    /// The light of a sun at an angle, of the back of a surface, and of a point light.
    #[test]
    fn light_falls_as_in_the_shader() {
        let sun = |z: f32, x: f32| Lighting { ambient: [0.1; 3], lights: vec![Light::Directional { direction: Vec3::new(x, 0.0, z), color: [1.0; 3], intensity: 0.8 }] };
        let m = Model::from_arrays(&[[-9.0, -9.0, 0.0], [9.0, -9.0, 0.0], [0.0, 9.0, 0.0]], &[], &[], &[], color([1.0; 4]), None).unwrap();
        let middle = |l: &Lighting, t: Mat4| picture(9, 9, &from_front(2.0), l, &[Instance { model: &m, transform: t }])[40] & 255;
        assert_eq!(middle(&sun(-1.0, 0.0), Mat4::IDENTITY), 230); // 0.1 + 0.8
        assert_eq!(middle(&sun(1.0, 0.0), Mat4::IDENTITY), 26); // from behind: ambient only
        assert_eq!(middle(&sun(-1.0, 1.0), Mat4::IDENTITY), 170); // 45 degrees
        // the back, and a mirrored model, face the eye with their light side
        assert_eq!(middle(&sun(-1.0, 0.0), Mat4::from_rotation_y(std::f32::consts::PI)), 230);
        assert_eq!(middle(&sun(-1.0, 0.0), Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))), 230);
        let lamp = |range: f32| Lighting { ambient: [0.0; 3], lights: vec![Light::Point { position: Vec3::new(0.0, 0.0, 2.0), color: [1.0; 3], intensity: 1.0, range }] };
        assert_eq!(middle(&lamp(2.0), Mat4::IDENTITY), 128); // 1 / (1 + 1)
        assert_eq!(middle(&lamp(0.0), Mat4::IDENTITY), 64); // 1 / 2^2
    }

    /// A floor that runs from behind the eye to the horizon: cut at the near plane, with
    /// the texture in perspective.
    #[test]
    fn a_floor_under_the_eye_is_cut_and_in_perspective() {
        let mut floor = Model::plane(40.0, 40.0, color([1.0; 4]));
        // left half black, right half white
        floor.set_texture(Image { width: 2, height: 1, rgba: vec![0, 0, 0, 255, 255, 255, 255, 255] });
        let cam = Camera { eye: Vec3::new(0.0, 1.0, 0.0), target: Vec3::new(0.0, 1.0, -1.0), up: Vec3::Y, projection: Projection::Perspective { fov_y: 1.5, near: 0.1, far: 100.0 } };
        let px = picture(64, 64, &cam, &lit(), &[still(&floor)]);
        assert!(px[..31 * 64].iter().all(|&p| p == 0), "nothing above the horizon");
        for y in 36..64 {
            assert!(px[y * 64..(y + 1) * 64].iter().all(|&p| p >> 24 == 255), "row {y} is filled");
            let edge = (px[y * 64 + 31] & 255, px[y * 64 + 32] & 255);
            assert!(edge.0 < 128 && edge.1 > 127, "row {y}: the edge of the texture is in the middle: {edge:?}");
        }
    }

    #[test]
    fn textures_are_filtered_and_repeat() {
        let img = Image { width: 2, height: 1, rgba: vec![0, 0, 0, 255, 255, 255, 255, 255] };
        let grey = |u: f32| (sample(&img, Vec2::new(u, 0.5)).x * 100.0).round();
        assert_eq!([0.25, 0.5, 0.75, 1.0, 1.25, -0.25].map(grey), [0.0, 50.0, 100.0, 50.0, 0.0, 100.0]);
    }

    #[test]
    fn half_transparent_over_the_clear_colour() {
        let m = Model::cube(9.0, color([1.0, 0.0, 0.0, 0.5]));
        let mut px = vec![0; 4];
        Renderer::default().render(&mut px, 2, 2, &from_front(2.0), &lit(), [0.0, 0.0, 1.0, 1.0], &[still(&m)]);
        assert_eq!(px, [0xFF80_0080; 4]);
        Renderer::default().render(&mut px, 2, 2, &from_front(2.0), &lit(), [0.0, 0.0, 1.0, 0.5], &[]);
        assert_eq!(px, [0x8000_0080; 4], "multiplied by its alpha");
    }

    /// Flat, far, huge, not finite: nothing to draw is no reason to stop.
    #[test]
    fn odd_transforms_draw_nothing_or_something_but_end() {
        let m = Model::cube(1.0, color([1.0; 4]));
        let cam = Camera::perspective(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, 1.0);
        for s in [Vec3::ZERO, Vec3::new(1.0, 0.0, 1.0), Vec3::splat(1e30), Vec3::splat(1e-30), Vec3::splat(f32::NAN), Vec3::splat(1e6)] {
            for at in [Vec3::ZERO, Vec3::splat(1e20), Vec3::new(0.0, 0.0, 5.0)] {
                picture(16, 16, &cam, &Lighting::default(), &[Instance { model: &m, transform: transform(at, Vec3::splat(30.0), s) }]);
            }
        }
        picture(1, 1, &cam, &Lighting::default(), &[still(&m)]);
        Renderer::default().render(&mut [], 0, 0, &cam, &Lighting::default(), [0.0; 4], &[still(&m)]);
    }

    /// The bands of the threads join without a seam, and give what one thread draws.
    #[test]
    fn threads_draw_what_one_does() {
        let m = Model::cube(1.0, color([0.9, 0.5, 0.2, 1.0]));
        let cam = Camera::perspective(Vec3::new(1.0, 2.0, 4.0), Vec3::ZERO, 1.0);
        let all: Vec<Instance> = (0..200).map(|k| Instance { model: &m, transform: transform(Vec3::new((k % 20) as f32 * 0.4 - 4.0, (k / 20) as f32 * 0.4 - 2.0, 0.0), Vec3::splat(k as f32 * 7.0), Vec3::splat(0.6)) }).collect();
        let (w, h) = (320u32, 200u32);
        let many = picture(w, h, &cam, &Lighting::default(), &all);
        let mut one = vec![0; many.len()];
        let mut depth = vec![1.0; many.len()];
        let vp = cam.view_proj(w as f32 / h as f32);
        let mut batch = Vec::new();
        for inst in &all {
            let (m, nm) = (inst.transform, normal_matrix(inst.transform));
            let part = &inst.model.parts[0];
            for t in part.idx.as_chunks::<3>().0 {
                let v = t.map(|i| {
                    let v = part.verts[i as usize];
                    let p = Vec3::from(v.pos);
                    Vertex { clip: vp * m * p.extend(1.0), world: m.transform_point3(p), normal: nm * Vec3::from(v.normal), uv: Vec2::ZERO }
                });
                clip(v, |c| batch.extend(setup(c, w, h, Vec4::from(part.material.base_color), None)));
            }
        }
        draw_band(&batch, &mut one, &mut depth, w as usize, 0, &Lamps::new(&Lighting::default()));
        let differ = many.iter().zip(&one).filter(|(a, b)| (0..4).any(|k| ((**a >> (k * 8)) & 255).abs_diff((**b >> (k * 8)) & 255) > 1)).count();
        assert_eq!(differ, 0);
    }
}
