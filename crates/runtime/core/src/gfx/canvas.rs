//! Hardware images (`_COPYIMAGE(image, 33)`, `_NEWIMAGE(w, h, 33)`) that the GPU draws.
//!
//! A hardware image is a 32-bit image like any other, with its pixels in
//! memory. While the window shows its frames through the GPU, drawing on such an
//! image is written down as a [`List`] instead of being done: a list starts at the
//! first thing that covers the whole image with opaque pixels, so what the image
//! held before no longer matters. `_DISPLAY` hands the list of the shown page to
//! the window, and the GPU draws it (`qb_gpu::canvas`); the pixels in memory are
//! never touched.
//!
//! LINE, PSET, CIRCLE and `_PUTIMAGE` can be written down. Anything else that
//! reads or changes the image calls [`settle`] first, which draws the list into the
//! pixels with the same software routines that would have drawn it in the first
//! place. So a program sees the same pixels either way, and without a GPU (or
//! headless, as in tests) no list is ever started.
//!
//! Program thread only, as the image registry.

use super::putimage::{plan, PutCoords};
use super::registry::img;
use super::{ImgStruct, IMG_HARDWARE};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The pixels of a source image as they were when it was put.
pub struct Shot {
    /// Never used twice: the GPU keeps textures by it.
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub px: Vec<u32>,
    /// Every pixel has alpha 255.
    pub opaque: bool,
}

impl PartialEq for Shot {
    fn eq(&self, o: &Shot) -> bool {
        self.id == o.id
    }
}

/// One thing drawn. Corners are inclusive pixels, as in LINE and `_PUTIMAGE`.
#[derive(Clone, PartialEq)]
pub enum Op {
    /// A filled rectangle inside the image, ordered.
    Fill { x1: i32, y1: i32, x2: i32, y2: i32, col: u32, blend: bool },
    /// Corners `s` of a source put at corners `d` (in any order: turned over).
    Image { shot: Arc<Shot>, d: [i32; 4], s: [i32; 4], blend: bool },
}

/// What was drawn on an image since it was last covered.
#[derive(Clone, PartialEq)]
pub struct List {
    pub w: u32,
    pub h: u32,
    pub ops: Vec<Op>,
    /// Every pixel it gives has alpha 255.
    opaque: bool,
    /// Bytes of the copies of pictures that were made for it.
    bytes: usize,
}

impl List {
    /// Too long to go on with (a program that never covers its image): it is drawn at once.
    fn is_full(&self) -> bool {
        self.ops.len() > MAX_OPS || self.bytes > MAX_BYTES
    }
}

/// Most things in a list.
const MAX_OPS: usize = 1 << 18;
/// Most memory for the copies a list holds. A source that changes between two `_PUTIMAGE`
/// is copied each time: 8 MB for a full HD picture.
const MAX_BYTES: usize = if cfg!(test) { 1 << 20 } else { 256 << 20 };
/// Largest side of a hardware image: every GPU takes textures of this size.
const MAX_SIDE: u16 = 8192;

#[derive(Default)]
struct State {
    lists: HashMap<u32, Arc<List>>,
    shots: HashMap<u32, Arc<Shot>>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// Some image has a list.
static PENDING: AtomicBool = AtomicBool::new(false);
/// The window shows its frames through the GPU.
static READY: AtomicBool = AtomicBool::new(false);
/// The program has made a hardware image: the window should have a GPU.
static WANTED: AtomicBool = AtomicBool::new(false);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let s = g.get_or_insert_with(State::default);
    let r = f(s);
    PENDING.store(!s.lists.is_empty(), Ordering::Relaxed);
    r
}

/// The window tells whether it can draw lists (its GPU presenter works).
pub fn set_ready(on: bool) {
    READY.store(on, Ordering::SeqCst);
}

/// Whether the program has made a hardware image. A window without one shows its frames
/// in software: a GPU device costs some 150 MB of driver memory and threads.
pub fn wanted() -> bool {
    WANTED.load(Ordering::Relaxed)
}

/// Some image has drawing that is not in its pixels yet.
#[inline]
pub fn pending() -> bool {
    PENDING.load(Ordering::Relaxed)
}

fn slot(i: u32) -> *mut ImgStruct {
    // SAFETY: callers pass indexes of the registry; `img` is its base.
    unsafe { img.add(i as usize) }
}

/// Registry index of a surface with [`IMG_HARDWARE`] (only those are registry entries for sure).
fn index(im: &ImgStruct) -> u32 {
    // SAFETY: the flag is only set on registry entries, so both point into the registry.
    unsafe { core::ptr::from_ref(im).offset_from(img) as u32 }
}

/// Marks image `i` as a hardware image; nothing for one that is not 32-bit or is too large.
///
/// # Safety
/// `i` must be a valid registry index.
pub unsafe fn mark(i: u32) {
    // SAFETY: guaranteed by the caller.
    let im = unsafe { &mut *slot(i) };
    if im.bytes_per_pixel == 4 && im.width <= MAX_SIDE && im.height <= MAX_SIDE {
        im.flags |= IMG_HARDWARE;
        WANTED.store(true, Ordering::Relaxed);
    }
}

fn push(s: &mut State, i: u32, op: Op, covers: bool, opaque: bool, size: (u32, u32)) -> bool {
    if covers && opaque {
        s.lists.insert(i, Arc::new(List { w: size.0, h: size.1, ops: vec![op], opaque: true, bytes: 0 }));
        return true;
    }
    let Some(l) = s.lists.get_mut(&i) else { return false };
    let l = Arc::make_mut(l);
    l.ops.push(op);
    true
}

/// LINE BF and PSET on a hardware image: a filled rectangle that lies inside it.
/// `false`: not written down, draw it.
pub(super) fn fill(im: &ImgStruct, x1: i32, y1: i32, x2: i32, y2: i32, col: u32) -> bool {
    let covers = x1 == 0 && y1 == 0 && x2 == i32::from(im.width) - 1 && y2 == i32::from(im.height) - 1;
    let opaque = col >> 24 == 255;
    let starts = covers && opaque && READY.load(Ordering::Relaxed);
    if !pending() && !starts {
        return false;
    }
    let i = index(im);
    let blend = im.alpha_disabled == 0;
    let full = with(|s| {
        if !starts && !s.lists.contains_key(&i) {
            return None;
        }
        if blend && col >> 24 == 0 {
            return Some(false);
        }
        if !push(s, i, Op::Fill { x1, y1, x2, y2, col, blend }, covers, opaque, (im.width.into(), im.height.into())) {
            return None;
        }
        let l = Arc::make_mut(s.lists.get_mut(&i)?);
        l.opaque &= blend || opaque;
        Some(l.is_full())
    });
    if full == Some(true) {
        // SAFETY: a registry entry (see `index`).
        unsafe { settle(i) };
    }
    full.is_some()
}

/// Whether the part with the corners `part` (in any order) of two pictures `w` wide is the same.
fn same_part(a: &[u32], b: &[u32], w: usize, part: [i32; 4]) -> bool {
    if w == 0 || a.len() != b.len() {
        return a.len() == b.len();
    }
    let h = a.len() / w;
    // (a corner outside the picture: what is drawn is clipped to it)
    let range = |p: i32, q: i32, most: usize| {
        let end = usize::try_from(p.max(q).saturating_add(1)).unwrap_or(0).min(most);
        usize::try_from(p.min(q)).unwrap_or(0).min(end)..end
    };
    let (xs, ys) = (range(part[0], part[2], w), range(part[1], part[3], h));
    if xs.len() == w {
        return a[ys.start * w..ys.end * w] == b[ys.start * w..ys.end * w];
    }
    ys.into_iter().all(|y| a[y * w..][xs.clone()] == b[y * w..][xs.clone()])
}

/// A picture of image `i` that has the pixels it has now in `part`, the corners of what
/// is drawn: the last copy while that still fits. (Comparing the whole image for each
/// tile of a large picture took most of a frame.) Also the bytes a new copy took.
///
/// # Safety
/// `i` must be a valid 32-bit image without a list.
unsafe fn shot(s: &mut State, i: u32, part: [i32; 4]) -> (Arc<Shot>, usize) {
    // SAFETY: guaranteed by the caller.
    let im = unsafe { &*slot(i) };
    let (w, h) = (u32::from(im.width), u32::from(im.height));
    // SAFETY: a 32-bit surface holds w*h pixels.
    let px = unsafe { core::slice::from_raw_parts(im.offset32(), w as usize * h as usize) };
    if let Some(old) = s.shots.get(&i)
        && (old.w, old.h) == (w, h)
        && same_part(&old.px, px, w as usize, part)
    {
        return (old.clone(), 0);
    }
    let new = Arc::new(Shot { id: NEXT_ID.fetch_add(1, Ordering::Relaxed), w, h, px: px.to_vec(), opaque: px.iter().all(|p| p >> 24 == 255) });
    s.shots.insert(i, new.clone());
    (new, size_of_val(px))
}

/// `_PUTIMAGE` from image `si` onto image `di`: the error code when it was
/// written down, `None` when the caller has to [`settle`] both and draw it.
///
/// # Safety
/// Both must be valid registry indexes of graphics surfaces.
pub unsafe fn put(si: u32, di: u32, c: PutCoords, passed: i32) -> Option<i32> {
    // SAFETY: guaranteed by the caller; copies, so that nothing changes when it returns None.
    let (mut s, mut d) = unsafe { (*slot(si), *slot(di)) };
    if d.flags & IMG_HARDWARE == 0
        || si == di
        || !READY.load(Ordering::Relaxed)
        || s.bytes_per_pixel != 4
        || s.width > MAX_SIDE
        || s.height > MAX_SIDE
        || s.offset.is_null()
        || s.clipping_or_scaling != 0
        || d.clipping_or_scaling != 0
    {
        return None;
    }
    let at = match plan(&mut s, &mut d, c, passed) {
        Ok((_, at)) => at,
        Err(e) => return Some(e),
    };
    // far outside: left to the software routine, which clips in 64 bits
    if at.iter().any(|v| v.abs() > 1 << 16) {
        return None;
    }
    let at = at.map(|v| v as i32);
    let (dr, sr) = ([at[0], at[1], at[2], at[3]], [at[4], at[5], at[6], at[7]]);
    let (sw, sh, dw, dh) = (i32::from(s.width), i32::from(s.height), i32::from(d.width), i32::from(d.height));
    let inside = sr[0].min(sr[2]) >= 0 && sr[1].min(sr[3]) >= 0 && sr[0].max(sr[2]) < sw && sr[1].max(sr[3]) < sh;
    let covers = inside && dr[0].min(dr[2]) <= 0 && dr[1].min(dr[3]) <= 0 && dr[0].max(dr[2]) >= dw - 1 && dr[1].max(dr[3]) >= dh - 1;
    // a stretched part that reaches out of the source: clipped by the software routine
    let same = (dr[2] - dr[0]).abs() == (sr[2] - sr[0]).abs() && (dr[3] - dr[1]).abs() == (sr[3] - sr[1]).abs();
    if !inside && !same {
        return None;
    }
    let blend = s.alpha_disabled == 0 && d.alpha_disabled == 0;
    let recorded = with(|st| {
        if !covers && !st.lists.contains_key(&di) {
            return None;
        }
        if let Some(l) = st.lists.get(&si) {
            // one whole image onto another: the second now has what is on the first
            if (!blend || l.opaque) && dr == [0, 0, dw - 1, dh - 1] && sr == dr && (sw, sh) == (dw, dh) {
                let l = l.clone();
                st.lists.insert(di, l);
                return Some(false);
            }
            return None;
        }
        // SAFETY: a 32-bit surface without a list.
        let (shot, copied) = unsafe { shot(st, si, sr) };
        let opaque = shot.opaque;
        if !push(st, di, Op::Image { shot, d: dr, s: sr, blend }, covers, opaque, (dw as u32, dh as u32)) {
            return None;
        }
        let l = Arc::make_mut(st.lists.get_mut(&di)?);
        l.opaque &= blend || opaque;
        l.bytes += copied;
        Some(l.is_full())
    })?;
    // SAFETY: as above. The graphics cursors move as the software routine moves them.
    unsafe {
        ((*slot(si)).x, (*slot(si)).y) = (s.x, s.y);
        ((*slot(di)).x, (*slot(di)).y) = (d.x, d.y);
        if recorded {
            settle(di);
        }
    }
    Some(0)
}

/// Draws what is written down for image `i` into its pixels.
///
/// # Safety
/// `i` must be a valid registry index.
pub unsafe fn settle(i: u32) {
    if !pending() {
        return;
    }
    if let Some(l) = with(|s| s.lists.remove(&i)) {
        // SAFETY: guaranteed by the caller; a list's image is a 32-bit surface of its size.
        unsafe { l.draw(&mut *slot(i)) };
    }
}

/// [`settle`] for every image.
pub fn settle_all() {
    if !pending() {
        return;
    }
    let all: Vec<u32> = with(|s| s.lists.keys().copied().collect());
    for i in all {
        // SAFETY: lists belong to live images (`forget` runs when one is freed).
        unsafe { settle(i) };
    }
}

/// What is drawn on image `i`, when it is written down.
pub fn list(i: u32) -> Option<Arc<List>> {
    if !pending() {
        return None;
    }
    with(|s| s.lists.get(&i).cloned())
}

/// `_COPYIMAGE`: image `to` gets what is drawn on image `from`. `false`: copy the pixels.
pub fn copy(from: u32, to: u32) -> bool {
    pending()
        && with(|s| {
            let l = s.lists.get(&from).cloned();
            l.map(|l| s.lists.insert(to, l)).is_some()
        })
}

/// Image `i` is freed: its index may be used again.
pub(super) fn forget(i: u32) {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = g.as_mut() {
        s.lists.remove(&i);
        s.shots.remove(&i);
        PENDING.store(!s.lists.is_empty(), Ordering::Relaxed);
    }
}

/// `_MEMIMAGE` of image `i`: from now on it is an ordinary image (its pixels can
/// be read and written without a call).
///
/// # Safety
/// `i` must be a valid registry index.
pub unsafe fn expose(i: u32) {
    // SAFETY: guaranteed by the caller.
    unsafe {
        settle(i);
        (*slot(i)).flags &= !IMG_HARDWARE;
    }
}

impl List {
    /// Draws the list into surface `im` in software.
    ///
    /// # Safety
    /// `im` must be a 32-bit surface of the list's size.
    unsafe fn draw(&self, im: &mut ImgStruct) {
        let keep = *im;
        im.flags &= !IMG_HARDWARE;
        im.clipping_or_scaling = 0;
        for op in &self.ops {
            match op {
                Op::Fill { x1, y1, x2, y2, col, blend } => {
                    im.alpha_disabled = u8::from(!blend);
                    // SAFETY: fills lie inside the image.
                    unsafe { super::line::fast_boxfill(im, *x1, *y1, *x2, *y2, *col) };
                }
                Op::Image { shot, d, s, blend } => {
                    im.alpha_disabled = u8::from(!blend);
                    let mut src = ImgStruct {
                        valid: 1,
                        width: shot.w as u16,
                        height: shot.h as u16,
                        bytes_per_pixel: 4,
                        bits_per_pixel: 32,
                        compatible_mode: 32,
                        // (only read)
                        offset: shot.px.as_ptr().cast_mut().cast(),
                        ..ImgStruct::default()
                    };
                    let f = |v: i32| f64::from(v);
                    let c = PutCoords { dx1: f(d[0]), dy1: f(d[1]), dx2: f(d[2]), dy2: f(d[3]), sx1: f(s[0]), sy1: f(s[1]), sx2: f(s[2]), sy2: f(s[3]) };
                    // SAFETY: two distinct 32-bit surfaces; all four corners are given.
                    unsafe { super::putimage::putimage(&mut src, im, c, 1 | 4 | 64 | 512) };
                }
            }
        }
        *im = keep;
    }

    /// The picture the list gives, drawn in software (a window that lost its GPU).
    pub fn pixels(&self) -> Vec<u32> {
        let mut px = vec![0u32; self.w as usize * self.h as usize];
        let mut im = ImgStruct {
            valid: 1,
            width: self.w as u16,
            height: self.h as u16,
            bytes_per_pixel: 4,
            bits_per_pixel: 32,
            compatible_mode: 32,
            offset: px.as_mut_ptr().cast(),
            ..ImgStruct::default()
        };
        // SAFETY: a surface of the list's size over `px`.
        unsafe { self.draw(&mut im) };
        px
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A list with every kind of drawing, for the tests here and those of the GPU.
    pub(crate) fn sample() -> List {
        let shot = |w: u32, h: u32, f: &dyn Fn(u32, u32) -> u32| {
            let px: Vec<u32> = (0..w * h).map(|i| f(i % w, i / w)).collect();
            Arc::new(Shot { id: NEXT_ID.fetch_add(1, Ordering::Relaxed), w, h, opaque: px.iter().all(|p| p >> 24 == 255), px })
        };
        let a = shot(9, 7, &|x, y| 0xFF00_0000 | (x * 28) << 16 | (y * 36) << 8 | 90);
        let b = shot(16, 12, &|x, y| (x * 17) << 24 | 0x20_80F0 ^ (y * 9) << 8);
        let fill = |x1, y1, x2, y2, col, blend| Op::Fill { x1, y1, x2, y2, col, blend };
        let put = |shot: &Arc<Shot>, d, s, blend| Op::Image { shot: shot.clone(), d, s, blend };
        List {
            w: 80,
            h: 60,
            opaque: true,
            bytes: 0,
            ops: vec![
                fill(0, 0, 79, 59, 0xFF10_2030, true),
                fill(5, 5, 40, 30, 0xFFE0_8040, true),
                fill(20, 10, 70, 50, 0x6000_FF00, true),
                fill(3, 56, 3, 56, 0xFFFF_FFFF, true),
                put(&a, [2, 2, 10, 8], [0, 0, 8, 6], true),
                put(&a, [30, 2, 22, 8], [0, 0, 8, 6], true),
                put(&b, [40, 8, 55, 19], [0, 0, 15, 11], true),
                put(&b, [40, 22, 55, 33], [0, 0, 15, 11], false),
                put(&b, [-6, 40, 9, 51], [0, 0, 15, 11], true),
                put(&a, [50, 34, 76, 54], [0, 0, 8, 6], true),
                put(&b, [12, 57, 19, 40], [3, 2, 10, 9], true),
                // the middle row is right between two source rows
                put(&b, [22, 56, 29, 40], [3, 2, 10, 9], true),
                put(&a, [33, 40, 47, 55], [1, 0, 8, 5], false),
                // more than there is in the source
                put(&a, [62, 14, 74, 24], [-2, -2, 10, 8], true),
                // one pixel high, and a small picture of a large one
                put(&a, [60, 28, 70, 28], [0, 1, 8, 6], true),
                put(&b, [60, 31, 62, 32], [0, 0, 15, 11], true),
                fill(60, 0, 79, 9, 0x80FF_FFFF, true),
            ],
        }
    }

    #[test]
    fn only_the_drawn_part_is_compared() {
        let a: Vec<u32> = (0..12).collect(); // 4 x 3
        let mut b = a.clone();
        b[5] = 99; // column 1, row 1
        assert!(same_part(&a, &a, 4, [0, 0, 3, 2]));
        assert!(!same_part(&a, &b, 4, [0, 0, 3, 2]));
        assert!(!same_part(&a, &b, 4, [1, 1, 1, 1]));
        assert!(!same_part(&a, &b, 4, [2, 2, 0, 0]), "corners the other way round");
        assert!(!same_part(&a, &b, 4, [-3, -3, 9, 9]), "corners outside");
        assert!(same_part(&a, &b, 4, [2, 0, 3, 2]));
        assert!(same_part(&a, &b, 4, [0, 2, 3, 2]));
        assert!(same_part(&a, &b, 4, [7, 7, 9, 9]) && same_part(&a, &b, 4, [-5, -5, -1, -1]));
        assert!(same_part(&[], &[], 0, [0, 0, 0, 0]));
    }

    /// A picture that is changed and put again and again on an image that is never covered:
    /// the list kept every copy, 8 MB for each frame of a full HD picture.
    #[test]
    fn the_copies_of_a_list_are_bounded() {
        use crate::gfx::registry::{qb_img_free, qb_imgnew, tests};
        let _g = tests::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        tests::init();
        const SIDE: usize = 128; // 64 KB for each copy
        let mut e = 0;
        let mut new = || unsafe { qb_imgnew(SIDE as i32, SIDE as i32, 32, &mut e) as u32 };
        let (src, dst) = (new(), new());
        assert_eq!(e, 0);
        // SAFETY: fresh registry images of SIDE x SIDE pixels.
        unsafe {
            let pixels = |i: u32| core::slice::from_raw_parts_mut((*slot(i)).offset32(), SIDE * SIDE);
            mark(dst);
            set_ready(true);
            pixels(src).fill(0xFF00_0001);
            assert!(fill(&*slot(dst), 0, 0, SIDE as i32 - 1, SIDE as i32 - 1, 0xFF00_0000), "starts a list");
            let at = PutCoords { dx1: 4.0, dy1: 0.0, dx2: 0.0, dy2: 0.0, sx1: 0.0, sy1: 0.0, sx2: 0.0, sy2: 0.0 };
            let mut puts = 0;
            while put(src, dst, at, 1) == Some(0) {
                puts += 1;
                assert!(list(dst).is_none_or(|l| l.bytes <= MAX_BYTES));
                assert!(puts < 100, "the list only grows");
                pixels(src).fill(0xFF00_0001 + puts);
            }
            assert_eq!(puts as usize, MAX_BYTES / (SIDE * SIDE * 4) + 1);
            // nothing is written down any more, and the pixels hold the last picture put
            assert!(list(dst).is_none());
            assert_eq!((pixels(dst)[3], pixels(dst)[4]), (0xFF00_0000, 0xFF00_0000 + puts));
            set_ready(false);
        }
        qb_img_free(src);
        qb_img_free(dst);
    }

    #[test]
    fn a_list_draws_what_the_statements_draw() {
        let l = sample();
        let px = l.pixels();
        let at = |x: usize, y: usize| px[y * 80 + x];
        assert_eq!(at(0, 0), 0xFF10_2030);
        assert_eq!(at(3, 56), 0xFFFF_FFFF);
        assert_eq!(at(2, 2), 0xFF00_005A);
        // turned over: the last source column comes first
        assert_eq!((at(22, 2), at(30, 2)), (0xFF00_005A | (8 * 28) << 16, 0xFF00_005A));
        // without blending the source's alpha is stored too
        assert_eq!(at(41, 22) >> 24, 17);
    }
}
