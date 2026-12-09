//! `_SCREENIMAGE`, `_SCREENCLICK` and `_SCREENPRINT` on a Linux Wayland desktop that no
//! X server reaches: the desktop portal (xdg-desktop-portal) over the session D-Bus.
//!
//! - `_SCREENIMAGE` asks `org.freedesktop.portal.Screenshot` for a non-interactive
//!   screenshot, reads the PNG file it names and deletes it.
//! - `_SCREENCLICK` and `_SCREENPRINT` go through one `org.freedesktop.portal.RemoteDesktop`
//!   session (keyboard and pointer, with a ScreenCast stream of one monitor for absolute
//!   pointer positions), made on first use and kept for the life of the program. The
//!   desktop asks the user once to allow it.
//!
//! Without a portal, or when the user refuses, nothing changes from before: a blank
//! `_SCREENIMAGE` and no clicks or keys. A refused or failed RemoteDesktop session is not
//! asked for again in the same run, so the user is not asked over and over.
//!
//! The pure parts (request paths, `file://` URIs, the capture rectangle) are compiled on
//! every system for the tests.

#![cfg_attr(not(all(unix, not(target_os = "macos"), not(target_arch = "wasm32"))), allow(dead_code))]

#[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
pub use bus::{remote_click, remote_keys, screenshot};

/// Object path of the `org.freedesktop.portal.Request` a call with `handle_token` `token`
/// answers on, for the connection with unique name `unique` (`:1.42` gives `1_42`).
pub(crate) fn request_path(unique: &str, token: &str) -> String {
    let sender = unique.trim_start_matches(':').replace('.', "_");
    format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
}

/// The local file of a `file://` URI, with `%XX` escapes decoded; None for any other URI.
pub(crate) fn file_uri_path(uri: &str) -> Option<Vec<u8>> {
    let rest = uri.strip_prefix("file://")?;
    // an empty host or `localhost` only
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let b = rest.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = b.get(i + 1..i + 3).filter(|h| h.iter().all(u8::is_ascii_hexdigit))?;
            let v = u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    Some(out)
}

/// The `w` x `h` rectangle at (`x`, `y`) of a `sw` x `sh` image, as opaque pixels; parts
/// outside the image are black.
pub(crate) fn crop(px: &[u32], sw: i32, sh: i32, x: i32, y: i32, w: i32, h: i32) -> Vec<u32> {
    let mut out = Vec::with_capacity(w.max(0) as usize * h.max(0) as usize);
    for row in y..y.saturating_add(h.max(0)) {
        for col in x..x.saturating_add(w.max(0)) {
            let inside = (0..sw).contains(&col) && (0..sh).contains(&row);
            let p = if inside { px[row as usize * sw as usize + col as usize] } else { 0 };
            out.push(p | 0xFF00_0000);
        }
    }
    out
}

/// The evdev button code of an X button number (1 left, 2 middle, 3 right).
pub(crate) fn evdev_button(x_button: u32) -> Option<i32> {
    const BTN_LEFT: i32 = 0x110;
    const BTN_RIGHT: i32 = 0x111;
    const BTN_MIDDLE: i32 = 0x112;
    match x_button {
        1 => Some(BTN_LEFT),
        2 => Some(BTN_MIDDLE),
        3 => Some(BTN_RIGHT),
        _ => None,
    }
}

#[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
mod bus {
    use std::collections::HashMap;
    use std::future::poll_fn;
    use std::pin::{Pin, pin};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::task::{Context, Poll, Waker};
    use std::time::{Duration, Instant};
    // zbus hands out the Stream trait its MessageStream implements here; the futures-core crate
    // it comes from is not a dependency of this crate
    use zbus::export::futures_core::Stream;
    use zbus::message::Type;
    use zbus::{Array, Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant};

    const DEST: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const SCREENSHOT: &str = "org.freedesktop.portal.Screenshot";
    const REMOTE: &str = "org.freedesktop.portal.RemoteDesktop";
    const SCREENCAST: &str = "org.freedesktop.portal.ScreenCast";
    /// How long the desktop may take to answer, including a question to the user.
    const ANSWER: Duration = Duration::from_secs(120);

    type Results = HashMap<String, OwnedVariant>;
    type Options = HashMap<&'static str, Variant<'static>>;

    /// Runs `f` to completion on this thread (the D-Bus connection's work runs here too).
    fn run<T>(f: impl Future<Output = Option<T>>) -> Option<T> {
        zbus::block_on(f)
    }

    /// The session bus, connected once; None without a Wayland session or a session bus.
    fn connection() -> Option<Connection> {
        static CONN: OnceLock<Option<Connection>> = OnceLock::new();
        CONN.get_or_init(|| {
            std::env::var_os("WAYLAND_DISPLAY")?;
            run(async { zbus::connection::Builder::session().method_timeout(Duration::from_secs(5)).build().await.ok() })
        })
        .clone()
    }

    /// A new `handle_token`.
    fn token() -> String {
        static N: AtomicU32 = AtomicU32::new(0);
        format!("qbnex{}_{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
    }

    /// Options holding `handle_token` `t`.
    fn options(t: &str) -> Options {
        HashMap::from([("handle_token", Variant::from(t.to_owned()))])
    }

    /// Ready once `ANSWER` has passed since the first poll. A thread of its own wakes the
    /// task then; it ends early when the deadline is dropped.
    struct Deadline {
        shared: Arc<(AtomicBool, Mutex<Option<Waker>>)>,
        timer: Option<std::thread::Thread>,
    }

    impl Deadline {
        fn new() -> Self {
            Self { shared: Arc::new((AtomicBool::new(false), Mutex::new(None))), timer: None }
        }

        fn poll(&mut self, cx: &mut Context<'_>) -> Poll<()> {
            let (passed, waker) = &*self.shared;
            *waker.lock().unwrap_or_else(|e| e.into_inner()) = Some(cx.waker().clone());
            if passed.load(Ordering::Acquire) {
                return Poll::Ready(());
            }
            if self.timer.is_none() {
                let shared = Arc::clone(&self.shared);
                let end = Instant::now() + ANSWER;
                let spawned = std::thread::Builder::new().name("portal deadline".into()).spawn(move || {
                    // the last reference: the deadline was dropped
                    while Arc::strong_count(&shared) > 1 {
                        let now = Instant::now();
                        if now >= end {
                            shared.0.store(true, Ordering::Release);
                            if let Some(w) = shared.1.lock().unwrap_or_else(|e| e.into_inner()).take() {
                                w.wake();
                            }
                            return;
                        }
                        std::thread::park_timeout(end - now);
                    }
                });
                match spawned {
                    Ok(h) => self.timer = Some(h.thread().clone()),
                    // no thread: no wait at all
                    Err(_) => return Poll::Ready(()),
                }
            }
            Poll::Pending
        }
    }

    impl Drop for Deadline {
        fn drop(&mut self) {
            if let Some(t) = self.timer.take() {
                // let go of the reference before the wake, so the thread sees it gone
                self.shared = Arc::new((AtomicBool::new(false), Mutex::new(None)));
                t.unpark();
            }
        }
    }

    /// Makes a portal call that answers through a Request object, and waits for that
    /// answer: its results when the user and the desktop allowed it.
    async fn request(conn: &Connection, token: &str, call: impl Future<Output = zbus::Result<zbus::Message>>) -> Option<Results> {
        let path = super::request_path(conn.unique_name()?, token);
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("org.freedesktop.portal.Request")
            .member("Response")
            .path(path.as_str())
            .build()
            .ok()?;
        // listening before the call: the answer can come before the call returns
        let stream = MessageStream::for_match_rule(rule, conn, None).await.ok()?;
        call.await.ok()?;
        let mut stream = pin!(stream);
        let mut deadline = Deadline::new();
        let msg = poll_fn(|cx| match Pin::as_mut(&mut stream).poll_next(cx) {
            Poll::Ready(m) => Poll::Ready(m),
            Poll::Pending => deadline.poll(cx).map(|()| None),
        })
        .await?
        .ok()?;
        let (code, results): (u32, Results) = msg.body().deserialize().ok()?;
        (code == 0).then_some(results)
    }

    /// `_SCREENIMAGE`: the whole desktop as (width, height, opaque BGRA pixels).
    pub fn screenshot() -> Option<(i32, i32, Vec<u32>)> {
        let conn = connection()?;
        let results = run(async {
            let t = token();
            let mut o = options(&t);
            o.insert("interactive", Variant::from(false));
            request(&conn, &t, conn.call_method(Some(DEST), PATH, Some(SCREENSHOT), "Screenshot", &("", o))).await
        })?;
        let uri = <&str>::try_from(results.get("uri")?).ok()?;
        let file = std::path::PathBuf::from(<std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(&super::file_uri_path(uri)?));
        let data = std::fs::read(&file);
        // the portal leaves the picture in the user's folder: it is this program's to remove
        let _ = std::fs::remove_file(&file);
        let img = crate::image::decode(&data.ok()?)?;
        let px = img.px.as_chunks::<4>().0.iter().map(|p| 0xFF00_0000 | u32::from_le_bytes(*p)).collect();
        Some((i32::try_from(img.w).ok()?, i32::try_from(img.h).ok()?, px))
    }

    /// One RemoteDesktop session of the program.
    struct Session {
        conn: Connection,
        handle: OwnedObjectPath,
        /// The ScreenCast stream that absolute pointer positions refer to.
        stream: Option<u32>,
    }

    /// Runs `f` with the program's session: made on first use, or None for the rest of the
    /// run when the portal is missing or the user refused it.
    fn with_session(f: impl FnOnce(&Session)) {
        static SESSION: Mutex<Option<Option<Session>>> = Mutex::new(None);
        let mut s = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let session = s.get_or_insert_with(|| connection().and_then(|conn| run(open_session(conn))));
        if let Some(session) = session {
            f(session);
        }
    }

    async fn open_session(conn: Connection) -> Option<Session> {
        let t = token();
        let mut o = options(&t);
        o.insert("session_handle_token", Variant::from(token()));
        let r = request(&conn, &t, conn.call_method(Some(DEST), PATH, Some(REMOTE), "CreateSession", &(o,))).await?;
        let handle = OwnedObjectPath::try_from(<&str>::try_from(r.get("session_handle")?).ok()?.to_owned()).ok()?;
        // keyboard (1) and pointer (2)
        let t = token();
        let mut o = options(&t);
        o.insert("types", Variant::from(3u32));
        request(&conn, &t, conn.call_method(Some(DEST), PATH, Some(REMOTE), "SelectDevices", &(&handle, o))).await?;
        // one monitor (1), which positions are on; keys work without it
        let t = token();
        let mut o = options(&t);
        o.insert("types", Variant::from(1u32));
        o.insert("multiple", Variant::from(false));
        let cast = request(&conn, &t, conn.call_method(Some(DEST), PATH, Some(SCREENCAST), "SelectSources", &(&handle, o))).await.is_some();
        let t = token();
        let r = request(&conn, &t, conn.call_method(Some(DEST), PATH, Some(REMOTE), "Start", &(&handle, "", options(&t)))).await?;
        let stream = if cast { r.get("streams").and_then(first_stream) } else { None };
        Some(Session { conn, handle, stream })
    }

    /// The node id of the first entry of a `streams` result (`a(ua{sv})`).
    fn first_stream(v: &OwnedVariant) -> Option<u32> {
        let Variant::Structure(s) = <&Array>::try_from(v).ok()?.inner().first()? else { return None };
        match s.fields().first()? {
            Variant::U32(id) => Some(*id),
            _ => None,
        }
    }

    /// `_SCREENCLICK`: the pointer to (`x`, `y`) of the shared monitor, then a click of X
    /// button `button` (none: only the move).
    pub fn remote_click(x: i32, y: i32, button: Option<u32>) {
        with_session(|s| {
            let Some(stream) = s.stream else { return };
            let none: Options = HashMap::new();
            run(async {
                let motion = (&s.handle, &none, stream, f64::from(x), f64::from(y));
                s.conn.call_method(Some(DEST), PATH, Some(REMOTE), "NotifyPointerMotionAbsolute", &motion).await.ok()?;
                if let Some(code) = button.and_then(super::evdev_button) {
                    for state in [1u32, 0] {
                        s.conn.call_method(Some(DEST), PATH, Some(REMOTE), "NotifyPointerButton", &(&s.handle, &none, code, state)).await.ok()?;
                    }
                }
                Some(())
            });
        });
    }

    /// `_SCREENPRINT`: key presses and releases by keysym; the desktop picks the keys
    /// (and the SHIFT a keysym needs) on its keyboard layout.
    pub fn remote_keys(keys: &[crate::screen::XKey<u32>]) {
        if keys.is_empty() {
            return;
        }
        with_session(|s| {
            let none: Options = HashMap::new();
            run(async {
                for k in keys {
                    let key = (&s.handle, &none, i32::try_from(k.code).ok()?, u32::from(k.down));
                    s.conn.call_method(Some(DEST), PATH, Some(REMOTE), "NotifyKeyboardKeysym", &key).await.ok()?;
                }
                Some(())
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_paths_follow_the_portal_rule() {
        assert_eq!(request_path(":1.42", "qbnex7_0"), "/org/freedesktop/portal/desktop/request/1_42/qbnex7_0");
    }

    #[test]
    fn file_uris_become_paths() {
        assert_eq!(file_uri_path("file:///home/u/Pictures/Screenshot%20from%202026.png").unwrap(), b"/home/u/Pictures/Screenshot from 2026.png");
        assert_eq!(file_uri_path("file://localhost/tmp/a.png").unwrap(), b"/tmp/a.png");
        assert_eq!(file_uri_path("file:///tmp/%E0%B8%81.png").unwrap(), "/tmp/ก.png".as_bytes());
        for bad in ["http://x/a.png", "file://host/a.png", "file:///a%2", "file:///a%zz", "file:///a%+1"] {
            assert_eq!(file_uri_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn crop_keeps_inside_pixels_and_blackens_the_rest() {
        let px: Vec<u32> = (0..6).collect(); // 3 x 2
        assert_eq!(crop(&px, 3, 2, 1, 0, 2, 2), [1, 2, 4, 5].map(|p| p | 0xFF00_0000));
        assert_eq!(crop(&px, 3, 2, 2, 1, 2, 2), [5, 0, 0, 0].map(|p| p | 0xFF00_0000));
        assert!(crop(&px, 3, 2, 0, 0, -1, 2).is_empty());
    }

    #[test]
    fn x_buttons_map_to_evdev_codes() {
        assert_eq!((evdev_button(1), evdev_button(2), evdev_button(3), evdev_button(4)), (Some(0x110), Some(0x112), Some(0x111), None));
    }
}
