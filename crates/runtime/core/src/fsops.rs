//! File-system helpers: the FILES listing and `_DIR$`.
//!
//! On Windows the same Win32 calls are made as in QB64, through the Unicode ("W")
//! entry points: names are the runtime's UTF-8 bytes (the ANSI ones failed in a
//! folder with a Thai name, and gave ? for a Thai user name).
//! KILL, NAME, CHDIR, MKDIR, RMDIR, `_FILEEXISTS`, `_DIREXISTS` and `_CWD$`
//! are implemented by the runner (`engine/exec/src/rt/builtins.rs`).

#[cfg(windows)]
use crate::gfs::fixdir;

/// A folder `_DIR$` can name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UserFolder {
    Documents,
    Music,
    Pictures,
    Videos,
    Downloads,
    Desktop,
    AppData,
    LocalAppData,
    ProgramFiles,
    ProgramFilesX86,
    Temp,
}

/// The folder a `_DIR$` name stands for (compared without case); `None` for any other text.
fn user_folder(context: &[u8]) -> Option<UserFolder> {
    use UserFolder::*;
    Some(match context.to_ascii_uppercase().as_slice() {
        b"TEXT" | b"DOCUMENT" | b"DOCUMENTS" | b"MY DOCUMENTS" => Documents,
        b"MUSIC" | b"AUDIO" | b"SOUND" | b"SOUNDS" | b"MY MUSIC" => Music,
        b"PICTURE" | b"PICTURES" | b"IMAGE" | b"IMAGES" | b"MY PICTURES" => Pictures,
        b"DCIM" | b"CAMERA" | b"CAMERA ROLL" | b"PHOTO" | b"PHOTOS" => Pictures,
        b"MOVIE" | b"MOVIES" | b"VIDEO" | b"VIDEOS" | b"MY VIDEOS" => Videos,
        b"DOWNLOAD" | b"DOWNLOADS" => Downloads,
        b"DESKTOP" => Desktop,
        b"APPDATA" | b"APPLICATION DATA" | b"PROGRAM DATA" | b"DATA" => AppData,
        b"LOCALAPPDATA" | b"LOCAL APPLICATION DATA" | b"LOCAL PROGRAM DATA" | b"LOCAL DATA" => LocalAppData,
        b"PROGRAMFILES" | b"PROGRAM FILES" => ProgramFiles,
        b"PROGRAMFILESX86" | b"PROGRAMFILES X86" | b"PROGRAM FILES X86" | b"PROGRAM FILES 86" => ProgramFilesX86,
        b"PROGRAM FILES (X86)" | b"PROGRAMFILES (X86)" | b"PROGRAM FILES(X86)" => ProgramFilesX86,
        b"TEMP" | b"TEMP FILES" => Temp,
        _ => return None,
    })
}

/// `_DIR$(context)`: the user's folder of that name with a trailing `\`
/// (QB64's `func__dir`). A name that is not known, or a folder Windows
/// cannot report, gives the desktop folder, and `.\` when that fails too.
/// "DOWNLOADS" is the profile folder's `Downloads`, created when missing.
#[cfg(windows)]
pub fn special_dir(context: &[u8]) -> Vec<u8> {
    use crate::win32::{MAX_PATH, SHGetFolderPathW, utf8_name};
    const CSIDL_DESKTOP: i32 = 0x00;
    const CSIDL_PERSONAL: i32 = 0x05;
    const CSIDL_MYMUSIC: i32 = 0x0d;
    const CSIDL_MYVIDEO: i32 = 0x0e;
    const CSIDL_APPDATA: i32 = 0x1a;
    const CSIDL_LOCAL_APPDATA: i32 = 0x1c;
    const CSIDL_PROGRAM_FILES: i32 = 0x26;
    const CSIDL_MYPICTURES: i32 = 0x27;
    const CSIDL_PROFILE: i32 = 0x28;
    const CSIDL_PROGRAM_FILESX86: i32 = 0x2a;
    let shell = |csidl: i32| -> Option<Vec<u8>> {
        let mut buf = [0u16; MAX_PATH];
        // SAFETY: the API writes at most MAX_PATH units including the NUL.
        let hr = unsafe { SHGetFolderPathW(std::ptr::null_mut(), csidl, std::ptr::null_mut(), 0, buf.as_mut_ptr()) };
        (hr >= 0).then(|| utf8_name(&buf))
    };
    let with_sep = |mut p: Vec<u8>| {
        p.push(b'\\');
        p
    };
    use UserFolder::*;
    let found = match user_folder(context) {
        Some(Downloads) => shell(CSIDL_PROFILE).map(|mut p| {
            p.extend_from_slice(b"\\Downloads");
            let _ = std::fs::create_dir(String::from_utf8_lossy(&p).as_ref());
            with_sep(p)
        }),
        Some(Temp) => {
            let mut p = std::env::temp_dir().to_string_lossy().into_owned().into_bytes();
            if p.last().is_some_and(|&c| c != b'\\') {
                p.push(b'\\');
            }
            (!p.is_empty()).then_some(p)
        }
        Some(f) => shell(match f {
            Documents => CSIDL_PERSONAL,
            Music => CSIDL_MYMUSIC,
            Pictures => CSIDL_MYPICTURES,
            Videos => CSIDL_MYVIDEO,
            AppData => CSIDL_APPDATA,
            LocalAppData => CSIDL_LOCAL_APPDATA,
            ProgramFiles => CSIDL_PROGRAM_FILES,
            ProgramFilesX86 => CSIDL_PROGRAM_FILESX86,
            Desktop | Downloads | Temp => CSIDL_DESKTOP,
        })
        .map(with_sep),
        None => None,
    };
    found.or_else(|| shell(CSIDL_DESKTOP).map(with_sep)).unwrap_or_else(|| b".\\".to_vec())
}

/// `_DIR$(context)` on Linux and macOS: the same folders as on Windows, found the
/// way each system names them (the XDG user folders on Linux, `~/Library` on macOS),
/// with a trailing `/`. As on Windows, a name that is not known, or a folder that
/// does not exist, gives the desktop, then the home folder, then `./`; "DOWNLOADS"
/// is created when missing.
#[cfg(all(not(windows), not(target_arch = "wasm32")))]
pub fn special_dir(context: &[u8]) -> Vec<u8> {
    use std::path::PathBuf;
    use UserFolder::*;
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from);
    let found = match user_folder(context) {
        Some(Temp) => Some(std::env::temp_dir()),
        Some(Downloads) => user_dir(home.as_deref(), "DOWNLOAD", "Downloads").inspect(|p| {
            let _ = std::fs::create_dir(p);
        }),
        Some(f) => folder_path(f, home.as_deref()),
        None => None,
    };
    let with_sep = |p: PathBuf| {
        let mut b = p.into_os_string().into_encoded_bytes();
        if b.last() != Some(&b'/') {
            b.push(b'/');
        }
        b
    };
    found
        .filter(|p| p.is_dir())
        .or_else(|| user_dir(home.as_deref(), "DESKTOP", "Desktop").filter(|p| p.is_dir()))
        .or(home.filter(|p| p.is_dir()))
        .map(with_sep)
        .unwrap_or_else(|| b"./".to_vec())
}

/// `_DIR$` in the browser build: the run's in-memory tree has no user folders.
#[cfg(target_arch = "wasm32")]
pub fn special_dir(context: &[u8]) -> Vec<u8> {
    let _ = user_folder(context);
    b"./".to_vec()
}

/// Where folder `f` lives on Linux or macOS (Temp and Downloads are handled by the caller).
#[cfg(all(not(windows), not(target_arch = "wasm32")))]
fn folder_path(f: UserFolder, home: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    use UserFolder::*;
    let env_dir = |key: &str| std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from);
    match f {
        Documents => user_dir(home, "DOCUMENTS", "Documents"),
        Music => user_dir(home, "MUSIC", "Music"),
        Pictures => user_dir(home, "PICTURES", "Pictures"),
        Videos => user_dir(home, "VIDEOS", if cfg!(target_os = "macos") { "Movies" } else { "Videos" }),
        Desktop | Downloads | Temp => user_dir(home, "DESKTOP", "Desktop"),
        AppData | LocalAppData if cfg!(target_os = "macos") => home.map(|h| h.join("Library/Application Support")),
        AppData => env_dir("XDG_CONFIG_HOME").or_else(|| home.map(|h| h.join(".config"))),
        LocalAppData => env_dir("XDG_DATA_HOME").or_else(|| home.map(|h| h.join(".local/share"))),
        // programs installed for every user: an app bundle folder on macOS, /opt on Linux
        ProgramFiles | ProgramFilesX86 => Some(PathBuf::from(if cfg!(target_os = "macos") { "/Applications" } else { "/opt" })),
    }
}

/// A user folder: on Linux the one `~/.config/user-dirs.dirs` names for `XDG_<key>_DIR`
/// (it is translated on non-English desktops), else `~/<default>`.
#[cfg(all(not(windows), not(target_arch = "wasm32")))]
fn user_dir(home: Option<&std::path::Path>, key: &str, default: &str) -> Option<std::path::PathBuf> {
    let home = home?;
    if cfg!(not(target_os = "macos")) {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        if let Ok(text) = std::fs::read_to_string(config.join("user-dirs.dirs"))
            && let Some(p) = xdg_user_dir(&text, key, home)
        {
            return Some(p);
        }
    }
    Some(home.join(default))
}

/// The `XDG_<key>_DIR="$HOME/..."` line of a `user-dirs.dirs` file, with `$HOME`
/// replaced. Only `$HOME/...` and absolute paths are allowed there.
#[cfg(all(not(windows), not(target_arch = "wasm32")))]
fn xdg_user_dir(text: &str, key: &str, home: &std::path::Path) -> Option<std::path::PathBuf> {
    let name = format!("XDG_{key}_DIR=");
    let value = text.lines().map(str::trim).find_map(|l| l.strip_prefix(name.as_str()))?;
    let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
    let path = match value.strip_prefix("$HOME") {
        Some("") | Some("/") => return None, // the home folder itself: the folder is turned off
        Some(rest) => home.join(rest.strip_prefix('/')?),
        None if value.starts_with('/') => std::path::PathBuf::from(value),
        None => return None,
    };
    Some(path)
}

/// One FILES entry: the name in upper case, padded in 8.3 style to 12 columns
/// (name, then the extension from column 9), then `<DIR> ` or six spaces.
fn entry_line(name: &[u8], dir: bool) -> Vec<u8> {
    let mut s = name.to_ascii_uppercase();
    if s.len() < 12 {
        s.resize(12, b' ');
        if let Some(i) = s[..12].iter().position(|&c| c == b'.') {
            // memmove(&s[8], &s[i], 4) reads past the 12 bytes for i > 8
            let mut src = [b' '; 4];
            for (k, slot) in src.iter_mut().enumerate() {
                *slot = s.get(i + k).copied().unwrap_or(0);
            }
            s[8..12].copy_from_slice(&src);
            for c in &mut s[i..8.max(i)] {
                *c = b' ';
            }
        }
    }
    s.extend_from_slice(if dir { b"<DIR> " } else { b"      " });
    s
}

/// The text a Win32 call writes into a buffer (`call(buf, len)` returns the length
/// written, 0 on failure, or the size it needs when the buffer is too small), in a
/// buffer as large as it asks for: a folder path may be longer than any fixed size.
#[cfg(windows)]
fn win_text(mut call: impl FnMut(*mut u16, u32) -> u32) -> Option<Vec<u16>> {
    let mut buf = vec![0u16; 512];
    for _ in 0..4 {
        let n = call(buf.as_mut_ptr(), buf.len() as u32) as usize;
        if n == 0 {
            return None;
        }
        if n < buf.len() {
            buf.truncate(n);
            return Some(buf);
        }
        buf = vec![0u16; n + 1];
    }
    None
}

/// FILES listing. Returns the error and the lines to print: the current
/// directory (short path, upper case), one 18-column entry per match, and
/// the "Bytes free" line. With error 53 only the directory line is printed
/// (legacy printed it before searching); with error 5 nothing.
#[cfg(windows)]
pub fn files(spec: Option<&[u8]>) -> (i32, Vec<Vec<u8>>) {
    use crate::win32::*;
    let mut strz: Vec<u8> = spec.map(|s| s.to_vec()).unwrap_or_default();
    strz.push(0);
    // a folder ends in `\` or `/` (both separate folders here, as in Linux and macOS
    // FILES); with `/` alone the folder itself was searched for, so "sub/" was not found
    let add_star = strz.len() < 2 || matches!(strz[strz.len() - 2], b'\\' | b'/');
    if add_star {
        let last = strz.len() - 1;
        strz[last] = b'*';
        strz.push(0);
    }
    // path part including the separator (searched on the original slashes)
    let body = &strz[..strz.len()];
    let path_len = body.iter().rposition(|&c| c == b'/' || c == b'\\').map_or(0, |p| p + 1);
    let strpath = strz[..path_len].to_vec();
    let mut lines = Vec::new();
    // SAFETY: Win32 calls with owned buffers.
    unsafe {
        let Some(mut curdir) = win_text(|buf, n| GetCurrentDirectoryW(n, buf)) else {
            return (5, lines);
        };
        curdir.push(0);
        let Some(short) = win_text(|buf, n| GetShortPathNameW(curdir.as_ptr(), buf, n)) else {
            return (5, lines);
        };
        lines.push(utf8_name(&short).to_ascii_uppercase());
        let mut pattern = strz.clone();
        fixdir(&mut pattern);
        let mut fd = WIN32_FIND_DATAW::zeroed();
        let h = FindFirstFileW(wide_name(&pattern).as_ptr(), &mut fd);
        if h == INVALID_HANDLE_VALUE {
            return (53, lines);
        }
        loop {
            let alt = utf8_name(&fd.cAlternateFileName);
            let name = if alt.is_empty() { utf8_name(&fd.cFileName) } else { alt };
            lines.push(entry_line(&name, fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0));
            if FindNextFileW(h, &mut fd) == 0 {
                break;
            }
        }
        FindClose(h);
        let p = wide_name(&strpath);
        let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
        let dir = if strpath.is_empty() { std::ptr::null() } else { p.as_ptr() };
        let bytes = if GetDiskFreeSpaceExW(dir, &mut avail, &mut total, &mut free) != 0 { avail as i64 } else { 0 };
        let mut last = crate::numfmt::str_i64(bytes);
        last.extend_from_slice(b" Bytes free");
        lines.push(last);
    }
    (0, lines)
}

/// FILES in the browser build: the run's in-memory tree, listed as Windows
/// lists a folder (the current folder, the entries, a nominal "Bytes free").
#[cfg(target_arch = "wasm32")]
pub fn files(spec: Option<&[u8]>) -> (i32, Vec<Vec<u8>>) {
    let mut pattern: Vec<u8> = spec.map(<[u8]>::to_vec).unwrap_or_default();
    if pattern.is_empty() || matches!(pattern.last(), Some(b'\\' | b'/')) {
        pattern.push(b'*');
    }
    let cut = pattern.iter().rposition(|&c| c == b'/' || c == b'\\').map_or(0, |p| p + 1);
    let (dir, pat) = pattern.split_at(cut);
    let fs = crate::vfs::fs();
    let mut lines = vec![fs.cwd().to_uppercase().into_bytes()];
    let Ok(list) = fs.list(if dir.is_empty() { b"." } else { dir }) else { return (53, lines) };
    let fold = |s: &str| -> Vec<char> { s.to_lowercase().chars().collect() };
    let pat = fold(&String::from_utf8_lossy(pat));
    // "name.*": the name alone too
    let bare = pat.strip_suffix(&['.', '*']).map(<[char]>::to_vec);
    for (name, is_dir) in list {
        let n = fold(&name);
        if dos_match(&pat, &n) || bare.as_ref().is_some_and(|b| !n.contains(&'.') && dos_match(b, &n)) {
            lines.push(entry_line(name.as_bytes(), is_dir));
        }
    }
    if lines.len() == 1 {
        return (53, lines);
    }
    let free = (i32::MAX as u64).saturating_sub(fs.used());
    let mut last = crate::numfmt::str_i64(free as i64);
    last.extend_from_slice(b" Bytes free");
    lines.push(last);
    (0, lines)
}

/// FILES on Linux and macOS, listed as Windows lists a folder: the current folder in
/// upper case, one 18-column entry per match (names compared without case, `.` and
/// `..` in any folder but the root), and the bytes free on that disk. Error 53 when
/// the folder cannot be read or nothing matches, with only the folder line printed.
#[cfg(all(not(windows), not(target_arch = "wasm32")))]
pub fn files(spec: Option<&[u8]>) -> (i32, Vec<Vec<u8>>) {
    use std::os::unix::ffi::OsStrExt;
    let mut pattern: Vec<u8> = spec.map(<[u8]>::to_vec).unwrap_or_default();
    // QBasic programs write `\`; it is the folder separator here too, as in OPEN
    crate::gfs::fixdir(&mut pattern);
    if pattern.is_empty() || pattern.last() == Some(&b'/') {
        pattern.push(b'*');
    }
    let cut = pattern.iter().rposition(|&c| c == b'/').map_or(0, |p| p + 1);
    let (dir, pat) = pattern.split_at(cut);
    let dir = std::path::Path::new(std::ffi::OsStr::from_bytes(if dir.is_empty() { b"." } else { dir }));
    let Ok(cwd) = std::env::current_dir() else { return (5, Vec::new()) };
    let mut lines = vec![cwd.as_os_str().as_bytes().to_ascii_uppercase()];
    let Ok(read) = std::fs::read_dir(dir) else { return (53, lines) };
    let fold = |s: &[u8]| -> Vec<char> { String::from_utf8_lossy(s).to_lowercase().chars().collect() };
    let pat = fold(pat);
    // "name.*": the name alone too, as Windows matches it
    let bare = pat.strip_suffix(&['.', '*']).map(<[char]>::to_vec);
    let matches = |name: &[u8]| {
        let n = fold(name);
        dos_match(&pat, &n) || bare.as_ref().is_some_and(|b| !n.contains(&'.') && dos_match(b, &n))
    };
    let mut entries: Vec<(Vec<u8>, bool)> = Vec::new();
    let at_root = dir.canonicalize().is_ok_and(|d| d.parent().is_none());
    if !at_root {
        entries.extend([(b".".to_vec(), true), (b"..".to_vec(), true)]);
    }
    let mut found: Vec<(Vec<u8>, bool)> = read
        .flatten()
        .map(|e| {
            // a link to a folder lists as a folder, as a junction does on Windows
            let is_dir = std::fs::metadata(e.path()).map(|m| m.is_dir()).unwrap_or(false);
            (e.file_name().as_bytes().to_vec(), is_dir)
        })
        .collect();
    found.sort();
    entries.extend(found);
    for (name, is_dir) in entries.into_iter().filter(|(n, _)| matches(n)) {
        lines.push(entry_line(&name, is_dir));
    }
    if lines.len() == 1 {
        return (53, lines);
    }
    let mut last = crate::numfmt::str_i64(free_bytes(dir));
    last.extend_from_slice(b" Bytes free");
    lines.push(last);
    (0, lines)
}

/// Bytes the user may still write on the disk holding `dir` (0 when not known).
#[cfg(all(not(windows), not(target_arch = "wasm32")))]
fn free_bytes(dir: &std::path::Path) -> i64 {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else { return 0 };
    // SAFETY: a NUL-terminated path and a zeroed structure the call fills.
    unsafe {
        let mut s: libc::statvfs = core::mem::zeroed();
        if libc::statvfs(c.as_ptr(), &mut s) != 0 {
            return 0;
        }
        i64::try_from(u128::from(s.f_bavail) * u128::from(s.f_frsize)).unwrap_or(i64::MAX)
    }
}

/// `*` any run of letters, `?` one letter, anything else itself (FILES, KILL and
/// NAME patterns).
///
/// Only the last `*` is ever retried: what an earlier one took can be given to the
/// later one instead, so time stays linear in name x pattern. Trying every split at
/// every `*` took exponential time (`KILL "*a*a*a*a*a*a*a*a*b"` never returned).
pub fn dos_match(p: &[char], t: &[char]) -> bool {
    let (mut pi, mut ti) = (0, 0);
    // the pattern after the last `*` seen, and the first letter it has not yet taken
    let mut retry: Option<(usize, usize)> = None;
    while ti < t.len() {
        match p.get(pi) {
            Some('*') => {
                pi += 1;
                retry = Some((pi, ti));
            }
            Some(&c) if c == '?' || c == t[ti] => {
                pi += 1;
                ti += 1;
            }
            _ => {
                let Some((after_star, taken)) = retry else { return false };
                // the `*` takes one more letter
                pi = after_star;
                ti = taken + 1;
                retry = Some((after_star, ti));
            }
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(target_arch = "wasm32"))]
    use crate::gfs::tests::{p, tmp};

    #[cfg(all(not(windows), not(target_arch = "wasm32")))]
    #[test]
    fn xdg_user_dirs_are_read() {
        let home = std::path::Path::new("/home/u");
        let text = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Escritorio\"\nXDG_MUSIC_DIR=\"/data/music\"\nXDG_VIDEOS_DIR=\"$HOME/\"\n";
        assert_eq!(xdg_user_dir(text, "DESKTOP", home), Some(home.join("Escritorio")));
        assert_eq!(xdg_user_dir(text, "MUSIC", home), Some("/data/music".into()));
        assert_eq!(xdg_user_dir(text, "VIDEOS", home), None);
        assert_eq!(xdg_user_dir(text, "PICTURES", home), None);
    }

    #[cfg(all(not(windows), not(target_arch = "wasm32")))]
    #[test]
    fn dir_names_give_real_folders_off_windows() {
        // a known folder is never the bare "./" while a home folder exists
        if std::env::var_os("HOME").is_some_and(|h| std::path::Path::new(&h).is_dir()) {
            assert_ne!(special_dir(b"desktop"), b"./".to_vec());
            let t = special_dir(b"temp");
            assert!(std::path::Path::new(String::from_utf8_lossy(&t).as_ref()).is_dir());
        }
    }

    #[test]
    fn dir_names_are_matched_without_case_and_unknown_ones_fall_back() {
        assert_eq!(user_folder(b"my documents"), Some(UserFolder::Documents));
        assert_eq!(user_folder(b"Camera Roll"), Some(UserFolder::Pictures));
        assert_eq!(user_folder(b"program files (x86)"), Some(UserFolder::ProgramFilesX86));
        assert_eq!(user_folder(b"nowhere"), None);
        let sep: &[u8] = if cfg!(windows) { b"\\" } else { b"/" };
        for name in [&b"nowhere"[..], b"desktop", b"temp", b"documents"] {
            let d = special_dir(name);
            assert!(d.ends_with(sep), "{}", String::from_utf8_lossy(&d));
        }
        // an unknown name is the desktop folder (the current folder off Windows)
        assert_eq!(special_dir(b"nowhere"), special_dir(b"DESKTOP"));
        if cfg!(windows) {
            let t = special_dir(b"Temp Files");
            assert!(std::path::Path::new(String::from_utf8_lossy(&t).as_ref()).is_dir());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn files_lists_short_names_padded() {
        let d = tmp("files");
        std::fs::write(d.join("ab.txt"), b"1").unwrap();
        std::fs::create_dir(d.join("sub")).unwrap();
        let mut spec = p(&d, "");
        spec.push(b'\\');
        let (e, lines) = files(Some(&spec));
        assert_eq!(e, 0);
        assert!(lines.contains(&b"AB      .TXT      ".to_vec()), "{:?}", lines);
        assert!(lines.contains(&b"SUB         <DIR> ".to_vec()));
        assert!(lines.last().unwrap().ends_with(b" Bytes free"));
        let (e, lines) = files(Some(&p(&d, "*.none")));
        assert_eq!((e, lines.len()), (53, 1));
        // a folder written with `/`, as Linux and macOS accept it, lists the folder too
        let mut spec = p(&d, "");
        spec.push(b'/');
        let (e, lines) = files(Some(&spec));
        assert_eq!(e, 0, "{:?}", lines);
        assert!(lines.contains(&b"AB      .TXT      ".to_vec()), "{:?}", lines);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn files_works_in_a_thai_folder() {
        // the ANSI calls failed here: FILES was "Illegal function call"
        let d = tmp("files_thai").join("โฟลเดอร์");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("ab.txt"), b"1").unwrap();
        let mut spec = p(&d, "");
        spec.push(b'\\');
        let (e, lines) = files(Some(&spec));
        assert_eq!(e, 0, "{:?}", lines);
        assert!(lines.contains(&b"AB      .TXT      ".to_vec()), "{:?}", lines);
        assert!(lines.last().unwrap().ends_with(b" Bytes free"));
    }
}
