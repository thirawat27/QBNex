//! Game controllers on Linux, read straight from the kernel's event devices
//! (`/dev/input/event*`) with no libudev: a program needs nothing but the kernel
//! to see a controller, and starts on a system without libudev.
//!
//! Buttons and axes follow the kernel's gamepad layout
//! (Documentation/input/gamepad.rst), which the drivers of current controllers
//! (xpad, hid-playstation, hid-nintendo, hid-steam, ...) report. A joystick that
//! has none of the gamepad buttons reports its buttons in driver order. A d-pad
//! sent as a hat also presses the d-pad buttons, and an analog trigger with no
//! digital button presses the trigger button past half way.
//!
//! The directory is looked at again once a second for controllers plugged in; one
//! that is unplugged is reported when its device stops reading.

use super::{Callbacks, AXES, BUTTONS};
use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::{c_long, c_ulong};
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;
const SYN_REPORT: u16 = 0;
const SYN_DROPPED: u16 = 3;

const BTN_JOYSTICK: u16 = 0x120;
const BTN_SOUTH: u16 = 0x130;
const BTN_TL2: u16 = 0x138;
const BTN_TR2: u16 = 0x139;
const BTN_THUMBR: u16 = 0x13e;
const BTN_DPAD_UP: u16 = 0x220;
const BTN_DPAD_RIGHT: u16 = 0x223;
const KEY_MAX: usize = 0x2ff;

const ABS_Z: u16 = 0x02;
const ABS_RZ: u16 = 0x05;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;
const ABS_MAX: usize = 0x3f;

/// Indices of the d-pad and analog trigger buttons in [`button_index`]'s layout.
const DPAD_UP: i32 = 13;
const DPAD_DOWN: i32 = 14;
const DPAD_LEFT: i32 = 15;
const DPAD_RIGHT: i32 = 16;
const TRIGGER_LEFT: i32 = 6;
const TRIGGER_RIGHT: i32 = 7;

/// How often `/dev/input` is listed for controllers plugged in.
const RESCAN: Duration = Duration::from_secs(1);

/// Fixed 0-based button index of a kernel gamepad button: the same layout as on
/// Windows and macOS (south, east, north, west, shoulders, triggers, select,
/// start, mode, thumbs, d-pad, C, Z).
pub(super) fn button_index(code: u16) -> Option<i32> {
    Some(match code {
        0x130 => 0,         // BTN_SOUTH
        0x131 => 1,         // BTN_EAST
        0x133 => 2,         // BTN_NORTH
        0x134 => 3,         // BTN_WEST
        0x136 => 4,         // BTN_TL
        0x137 => 5,         // BTN_TR
        0x138 => 6,         // BTN_TL2
        0x139 => 7,         // BTN_TR2
        0x13a => 8,         // BTN_SELECT
        0x13b => 9,         // BTN_START
        0x13c => 10,        // BTN_MODE
        0x13d => 11,        // BTN_THUMBL
        0x13e => 12,        // BTN_THUMBR
        0x220 => DPAD_UP,   // BTN_DPAD_UP
        0x221 => DPAD_DOWN, // BTN_DPAD_DOWN
        0x222 => DPAD_LEFT, // BTN_DPAD_LEFT
        0x223 => DPAD_RIGHT,
        0x132 => 17, // BTN_C
        0x135 => 18, // BTN_Z
        _ => return None,
    })
}

/// A joystick's buttons (BTN_TRIGGER, BTN_THUMB, ... BTN_DEAD) in driver order.
fn joystick_button_index(code: u16) -> Option<i32> {
    let i = i32::from(code.checked_sub(BTN_JOYSTICK)?);
    (i < 16).then_some(i)
}

/// Fixed 0-based axis index of a kernel axis: left stick, right stick, the two
/// triggers, the d-pad hat. Down and right are positive, as the kernel reports them.
pub(super) fn axis_index(code: u16) -> Option<i32> {
    Some(match code {
        0x00 => 0, // ABS_X
        0x01 => 1, // ABS_Y
        0x03 => 2, // ABS_RX
        0x04 => 3, // ABS_RY
        ABS_Z => 4,
        ABS_RZ => 5,
        ABS_HAT0X => 6,
        ABS_HAT0Y => 7,
        _ => return None,
    })
}

/// Range of an axis (struct input_absinfo).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct AbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

/// `v` on the axis as -1..1, with the dead zone around the centre the driver gives.
fn normalize(v: i32, a: &AbsInfo) -> f32 {
    let (lo, hi) = (f64::from(a.minimum), f64::from(a.maximum));
    if hi <= lo {
        return 0.0;
    }
    let half = (hi - lo) / 2.0;
    let d = f64::from(v) - (lo + half);
    if d.abs() <= f64::from(a.flat) {
        return 0.0;
    }
    (d / half).clamp(-1.0, 1.0) as f32
}

/// How far `v` is along the axis, 0..1 (a trigger's travel).
fn travel(v: i32, a: &AbsInfo) -> f32 {
    let (lo, hi) = (f64::from(a.minimum), f64::from(a.maximum));
    if hi <= lo { 0.0 } else { ((f64::from(v) - lo) / (hi - lo)).clamp(0.0, 1.0) as f32 }
}

/// One record read from an event device (struct input_event: the time is two
/// longs in the kernel's ABI on 32- and 64-bit systems alike).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Event {
    time: [c_long; 2],
    kind: u16,
    code: u16,
    value: i32,
}

/// `_IOC(_IOC_READ, 'E', nr, size)`, the request number of an evdev query.
fn eviocg(nr: u32, size: usize) -> c_ulong {
    #[cfg(any(target_arch = "powerpc", target_arch = "powerpc64", target_arch = "mips", target_arch = "mips64", target_arch = "sparc64"))]
    let (dir_shift, size_mask) = (29, 0x1fff);
    #[cfg(not(any(target_arch = "powerpc", target_arch = "powerpc64", target_arch = "mips", target_arch = "mips64", target_arch = "sparc64")))]
    let (dir_shift, size_mask) = (30, 0x3fff);
    (2 << dir_shift) | ((size as c_ulong & size_mask) << 16) | (c_ulong::from(b'E') << 8) | c_ulong::from(nr)
}

/// Runs an evdev query that fills `buf`; false on an error.
fn query<T>(f: &File, nr: u32, buf: &mut T) -> bool {
    // SAFETY: the request reads at most size_of::<T>() bytes into `buf`, as its
    // encoded size says, on an open descriptor.
    unsafe { libc::ioctl(f.as_raw_fd(), eviocg(nr, size_of::<T>()) as _, std::ptr::from_mut(buf).cast::<libc::c_void>()) >= 0 }
}

fn bit(bits: &[u8], n: usize) -> bool {
    bits.get(n / 8).is_some_and(|b| b & (1 << (n % 8)) != 0)
}

/// An open controller and what has been reported of it.
struct Pad {
    path: PathBuf,
    file: File,
    id: u32,
    /// The buttons are the joystick ones (no gamepad button at all).
    joystick: bool,
    /// The analog triggers press buttons 6/7 (no BTN_TL2 / BTN_TR2).
    trigger_buttons: bool,
    abs: Box<[AbsInfo; ABS_MAX + 1]>,
    buttons: [bool; BUTTONS as usize],
    axes: [f32; AXES as usize],
    /// Events were lost: what arrives up to the next SYN_REPORT is dropped and the
    /// state read back from the device.
    dropped: bool,
}

impl Pad {
    /// Opens `path` when it is a controller: Ok(None) for another kind of device.
    fn open(path: &Path, id: u32) -> std::io::Result<Option<(Pad, String, i32, i32)>> {
        let file = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC).open(path)?;
        let mut types = [0u8; 4];
        let mut keys = [0u8; KEY_MAX / 8 + 1];
        let mut axes = [0u8; ABS_MAX / 8 + 1];
        if !query(&file, 0x20, &mut types) || !bit(&types, usize::from(EV_KEY)) || !query(&file, 0x20 + u32::from(EV_KEY), &mut keys) {
            return Ok(None);
        }
        let gamepad = (BTN_SOUTH..=BTN_THUMBR).chain(BTN_DPAD_UP..=BTN_DPAD_RIGHT).any(|k| bit(&keys, usize::from(k)));
        let joystick = !gamepad && (BTN_JOYSTICK..BTN_JOYSTICK + 16).any(|k| bit(&keys, usize::from(k)));
        if !gamepad && !joystick {
            return Ok(None);
        }
        let mut abs = Box::new([AbsInfo::default(); ABS_MAX + 1]);
        if bit(&types, usize::from(EV_ABS)) && query(&file, 0x20 + u32::from(EV_ABS), &mut axes) {
            for code in 0..=ABS_MAX {
                if bit(&axes, code) && axis_index(code as u16).is_some() {
                    query(&file, 0x40 + code as u32, &mut abs[code]);
                }
            }
        }
        let mut name = [0u8; 256];
        query(&file, 0x06, &mut name);
        let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
        let name = String::from_utf8_lossy(&name[..end]).into_owned();
        let mut ident = [0u16; 4];
        query(&file, 0x02, &mut ident);
        let trigger_buttons = !bit(&keys, usize::from(BTN_TL2)) && !bit(&keys, usize::from(BTN_TR2));
        let mut pad = Pad {
            path: path.to_path_buf(),
            file,
            id,
            joystick,
            trigger_buttons,
            abs,
            buttons: [false; BUTTONS as usize],
            axes: [0.0; AXES as usize],
            dropped: false,
        };
        for code in 0..=ABS_MAX as u16 {
            if let Some(i) = axis_index(code) {
                pad.axes[i as usize] = normalize(pad.abs[usize::from(code)].value, &pad.abs[usize::from(code)]);
            }
        }
        Ok(Some((pad, name, i32::from(ident[1]), i32::from(ident[2]))))
    }

    fn button_of(&self, code: u16) -> Option<i32> {
        if self.joystick { joystick_button_index(code) } else { button_index(code) }
    }

    fn set_button(&mut self, cb: &Callbacks, i: i32, down: bool) {
        let slot = &mut self.buttons[i as usize];
        if *slot != down {
            *slot = down;
            if let Some(f) = cb.button {
                f(self.id, i, down);
            }
        }
    }

    fn key(&mut self, cb: &Callbacks, code: u16, down: bool) {
        if let Some(i) = self.button_of(code) {
            self.set_button(cb, i, down);
        }
    }

    fn axis(&mut self, cb: &Callbacks, code: u16, value: i32) {
        let Some(i) = axis_index(code) else { return };
        let info = self.abs[usize::from(code)];
        let v = normalize(value, &info);
        if (v - self.axes[i as usize]).abs() > 1e-3 || (v == 0.0) != (self.axes[i as usize] == 0.0) {
            self.axes[i as usize] = v;
            if let Some(f) = cb.axis {
                f(self.id, i, v);
            }
        }
        match code {
            ABS_HAT0X => {
                self.set_button(cb, DPAD_LEFT, value < 0);
                self.set_button(cb, DPAD_RIGHT, value > 0);
            }
            ABS_HAT0Y => {
                self.set_button(cb, DPAD_UP, value < 0);
                self.set_button(cb, DPAD_DOWN, value > 0);
            }
            ABS_Z | ABS_RZ if self.trigger_buttons && !self.joystick => {
                let b = if code == ABS_Z { TRIGGER_LEFT } else { TRIGGER_RIGHT };
                let t = travel(value, &info);
                // a little hysteresis, so a trigger held at half way does not chatter
                let down = if self.buttons[b as usize] { t > 0.4 } else { t > 0.5 };
                self.set_button(cb, b, down);
            }
            _ => {}
        }
    }

    /// After lost events: reads the buttons and axes back from the device.
    fn resync(&mut self, cb: &Callbacks) {
        let mut keys = [0u8; KEY_MAX / 8 + 1];
        if query(&self.file, 0x18, &mut keys) {
            for code in (BTN_JOYSTICK..=BTN_THUMBR).chain(BTN_DPAD_UP..=BTN_DPAD_RIGHT) {
                self.key(cb, code, bit(&keys, usize::from(code)));
            }
        }
        for code in 0..=ABS_MAX as u16 {
            if axis_index(code).is_some() {
                let mut info = self.abs[usize::from(code)];
                if query(&self.file, 0x40 + u32::from(code), &mut info) {
                    self.axis(cb, code, info.value);
                }
            }
        }
    }

    /// Reports what the device has sent; false once it is gone (unplugged).
    fn read(&mut self, cb: &Callbacks) -> bool {
        let mut buf = [Event::default(); 64];
        loop {
            // SAFETY: reads whole events into `buf` from an open descriptor.
            let n = unsafe { libc::read(self.file.as_raw_fd(), buf.as_mut_ptr().cast(), size_of_val(&buf)) };
            if n < 0 {
                let e = std::io::Error::last_os_error();
                return matches!(e.raw_os_error(), Some(libc::EAGAIN) | Some(libc::EINTR));
            }
            if n == 0 {
                return false;
            }
            for ev in &buf[..n as usize / size_of::<Event>()] {
                match (ev.kind, ev.code) {
                    (EV_SYN, SYN_DROPPED) => self.dropped = true,
                    (EV_SYN, SYN_REPORT) if self.dropped => {
                        self.dropped = false;
                        self.resync(cb);
                    }
                    _ if self.dropped => {}
                    (EV_KEY, code) if ev.value != 2 => self.key(cb, code, ev.value != 0),
                    (EV_ABS, code) => self.axis(cb, code, ev.value),
                    _ => {}
                }
            }
        }
    }
}

#[derive(Default)]
struct State {
    pads: Vec<Pad>,
    /// Event devices that opened and are not controllers (keyboards, mice), not opened again.
    other: HashSet<PathBuf>,
    scanned: Option<Instant>,
    next_id: u32,
}

impl State {
    fn scan(&mut self, cb: &Callbacks) {
        self.scanned = Some(Instant::now());
        let Ok(dir) = std::fs::read_dir("/dev/input") else { return };
        let mut seen = HashSet::new();
        for entry in dir.flatten() {
            let path = entry.path();
            if !path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("event")) {
                continue;
            }
            seen.insert(path.clone());
            if self.other.contains(&path) || self.pads.iter().any(|p| p.path == path) {
                continue;
            }
            match Pad::open(&path, self.next_id) {
                Ok(Some((pad, name, vendor, product))) => {
                    self.next_id += 1;
                    if let Some(f) = cb.attached {
                        f(pad.id, &name, vendor, product, AXES, BUTTONS);
                    }
                    self.pads.push(pad);
                }
                Ok(None) => {
                    self.other.insert(path);
                }
                // no permission yet (or gone again): looked at on the next scan
                Err(_) => {}
            }
        }
        self.other.retain(|p| seen.contains(p));
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Reports controllers attached and removed and the input of each.
pub(super) fn poll(cb: &Callbacks) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.scanned.is_none_or(|t| t.elapsed() >= RESCAN) {
            s.scan(cb);
        }
        let mut gone = Vec::new();
        for (k, pad) in s.pads.iter_mut().enumerate() {
            if !pad.read(cb) {
                gone.push(k);
            }
        }
        for k in gone.into_iter().rev() {
            let pad = s.pads.remove(k);
            if let Some(f) = cb.removed {
                f(pad.id);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_layout_indices() {
        assert_eq!(button_index(BTN_SOUTH), Some(0));
        assert_eq!(button_index(0x131), Some(1));
        assert_eq!(button_index(0x13b), Some(9));
        assert_eq!(button_index(BTN_DPAD_RIGHT), Some(16));
        assert_eq!(button_index(0x135), Some(BUTTONS - 1));
        assert_eq!(button_index(0x110), None); // BTN_LEFT, a mouse button
        assert_eq!(joystick_button_index(BTN_JOYSTICK), Some(0));
        assert_eq!(joystick_button_index(BTN_JOYSTICK + 15), Some(15));
        assert_eq!(joystick_button_index(BTN_JOYSTICK + 16), None);
        assert_eq!(axis_index(0x00), Some(0));
        assert_eq!(axis_index(0x04), Some(3));
        assert_eq!(axis_index(ABS_HAT0Y), Some(AXES - 1));
        assert_eq!(axis_index(0x28), None); // ABS_MISC
    }

    /// The request numbers are the kernel's (linux/input.h) on the common layout.
    #[test]
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64", target_arch = "x86", target_arch = "arm", target_arch = "riscv64"))]
    fn request_numbers_match_the_kernel() {
        assert_eq!(eviocg(0x06, 256), 0x8100_4506); // EVIOCGNAME(256)
        assert_eq!(eviocg(0x02, 8), 0x8008_4502); // EVIOCGID
        assert_eq!(eviocg(0x40, size_of::<AbsInfo>()), 0x8018_4540); // EVIOCGABS(ABS_X)
        assert_eq!(size_of::<AbsInfo>(), 24);
        assert_eq!(size_of::<Event>(), 2 * size_of::<c_long>() + 8);
    }

    #[test]
    fn axes_are_scaled_with_the_dead_zone() {
        let stick = AbsInfo { minimum: -32768, maximum: 32767, flat: 128, ..AbsInfo::default() };
        assert_eq!(normalize(0, &stick), 0.0);
        assert_eq!(normalize(100, &stick), 0.0);
        assert!((normalize(32767, &stick) - 1.0).abs() < 1e-4);
        assert!((normalize(-32768, &stick) + 1.0).abs() < 1e-4);
        let hat = AbsInfo { minimum: -1, maximum: 1, ..AbsInfo::default() };
        assert_eq!((normalize(-1, &hat), normalize(0, &hat), normalize(1, &hat)), (-1.0, 0.0, 1.0));
        let trigger = AbsInfo { minimum: 0, maximum: 1023, ..AbsInfo::default() };
        assert_eq!(travel(0, &trigger), 0.0);
        assert_eq!(travel(1023, &trigger), 1.0);
        assert_eq!(normalize(0, &AbsInfo::default()), 0.0); // a range the driver left empty
    }

    /// A virtual controller made through /dev/uinput is found, and its buttons,
    /// stick and hat are reported; it is reported removed when destroyed. Needs
    /// write access to /dev/uinput (root), so it does nothing elsewhere.
    #[test]
    fn a_virtual_controller_is_seen() {
        let Ok(mut dev) = uinput::Pad::create() else { return };
        std::thread::sleep(Duration::from_millis(300));
        use std::sync::Mutex;
        static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let cb = Callbacks {
            attached: Some(|id, name, v, p, _, _| LOG.lock().unwrap().push(format!("attach {id} {name} {v:04x}:{p:04x}"))),
            removed: Some(|id| LOG.lock().unwrap().push(format!("remove {id}"))),
            button: Some(|id, i, d| LOG.lock().unwrap().push(format!("button {id} {i} {d}"))),
            axis: Some(|id, i, v| LOG.lock().unwrap().push(format!("axis {id} {i} {v:.2}"))),
        };
        poll(&cb);
        dev.send(&[(EV_KEY, BTN_SOUTH, 1), (EV_ABS, 0x00, 32767), (EV_ABS, ABS_HAT0Y, -1), (EV_ABS, ABS_Z, 1023)]);
        dev.send(&[(EV_KEY, BTN_SOUTH, 0)]);
        std::thread::sleep(Duration::from_millis(100));
        poll(&cb);
        drop(dev);
        std::thread::sleep(Duration::from_millis(300));
        poll(&cb);
        let log = LOG.lock().unwrap().join("\n");
        let id = log.lines().find_map(|l| l.strip_prefix("attach ")).and_then(|l| l.split(' ').next()).expect(&log).to_string();
        for want in [
            format!("button {id} 0 true"),
            format!("axis {id} 0 1.00"),
            format!("axis {id} 7 -1.00"),
            format!("button {id} {DPAD_UP} true"),
            format!("button {id} {TRIGGER_LEFT} true"),
            format!("button {id} 0 false"),
            format!("remove {id}"),
        ] {
            assert!(log.lines().any(|l| l == want), "no `{want}` in\n{log}");
        }
        assert!(log.contains("QBNex test pad 045e:028e"), "{log}");
    }

    /// Just enough of uinput to make a gamepad for the test above.
    mod uinput {
        use super::super::{EV_ABS, EV_KEY, EV_SYN, SYN_REPORT};
        use super::super::{BTN_SOUTH, BTN_THUMBR, ABS_HAT0X, ABS_HAT0Y, ABS_RZ};
        use std::ffi::c_ulong;
        use std::fs::{File, OpenOptions};
        use std::io::Write;
        use std::os::fd::AsRawFd;

        fn ioc(dir: c_ulong, nr: c_ulong, size: usize) -> c_ulong {
            (dir << 30) | ((size as c_ulong) << 16) | (c_ulong::from(b'U') << 8) | nr
        }

        #[repr(C)]
        struct Setup {
            id: [u16; 4],
            name: [u8; 80],
            ff_effects_max: u32,
        }

        #[repr(C)]
        struct AbsSetup {
            code: u16,
            info: super::super::AbsInfo,
        }

        pub struct Pad(File);

        impl Pad {
            pub fn create() -> std::io::Result<Pad> {
                let f = OpenOptions::new().write(true).open("/dev/uinput")?;
                let fd = f.as_raw_fd();
                let set = |nr: c_ulong, v: u16| {
                    // SAFETY: UI_SET_*BIT with an int argument on an open uinput descriptor.
                    if unsafe { libc::ioctl(fd, ioc(1, nr, size_of::<i32>()) as _, libc::c_int::from(v)) } < 0 {
                        Err(std::io::Error::last_os_error())
                    } else {
                        Ok(())
                    }
                };
                set(100, EV_KEY)?; // UI_SET_EVBIT
                set(100, EV_ABS)?;
                // no BTN_TL2/BTN_TR2: the analog triggers press those buttons
                for k in (BTN_SOUTH..=BTN_THUMBR).filter(|&k| k != 0x138 && k != 0x139) {
                    set(101, k)?; // UI_SET_KEYBIT
                }
                let axes = [(0x00, -32768, 32767, 128), (0x01, -32768, 32767, 128), (0x02, 0, 1023, 0), (0x03, -32768, 32767, 128), (0x04, -32768, 32767, 128), (ABS_RZ, 0, 1023, 0), (ABS_HAT0X, -1, 1, 0), (ABS_HAT0Y, -1, 1, 0)];
                for (code, minimum, maximum, flat) in axes {
                    set(103, code)?; // UI_SET_ABSBIT
                    let a = AbsSetup { code, info: super::super::AbsInfo { minimum, maximum, flat, ..Default::default() } };
                    // SAFETY: UI_ABS_SETUP with a struct uinput_abs_setup.
                    if unsafe { libc::ioctl(fd, ioc(1, 4, size_of::<AbsSetup>()) as _, &a) } < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                let mut s = Setup { id: [3, 0x045e, 0x028e, 1], name: [0; 80], ff_effects_max: 0 };
                s.name[..14].copy_from_slice(b"QBNex test pad");
                // SAFETY: UI_DEV_SETUP with a struct uinput_setup, then UI_DEV_CREATE.
                unsafe {
                    if libc::ioctl(fd, ioc(1, 3, size_of::<Setup>()) as _, &s) < 0 || libc::ioctl(fd, ioc(0, 1, 0) as _) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                Ok(Pad(f))
            }

            pub fn send(&mut self, events: &[(u16, u16, i32)]) {
                let mut bytes = Vec::new();
                for &(kind, code, value) in events.iter().chain(&[(EV_SYN, SYN_REPORT, 0)]) {
                    let e = super::super::Event { time: [0; 2], kind, code, value };
                    // SAFETY: Event is plain data with no padding.
                    bytes.extend_from_slice(unsafe { std::slice::from_raw_parts(std::ptr::from_ref(&e).cast::<u8>(), size_of_val(&e)) });
                }
                self.0.write_all(&bytes).unwrap();
            }
        }

        impl Drop for Pad {
            fn drop(&mut self) {
                // SAFETY: UI_DEV_DESTROY on the descriptor that created the device.
                unsafe { libc::ioctl(self.0.as_raw_fd(), ioc(0, 2, 0) as _) };
            }
        }
    }
}
