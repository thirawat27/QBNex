//! Windows resources of a compiled program: the icon (`$EXEICON`) and the version
//! information (`$VERSIONINFO`) Explorer shows.
//!
//! They are written straight into the PE file as its resource section, in Rust, so
//! no resource compiler and no linker is needed, and a Windows executable can be
//! given them on any system. The bytes after the last section (the packed runner
//! and the program, both found from the end of the file) are kept as they are.

/// Resource types.
pub const RT_ICON: u16 = 3;
pub const RT_GROUP_ICON: u16 = 14;
pub const RT_VERSION: u16 = 16;
/// English (United States), the language `rc.exe` uses by default.
pub const LANG_EN_US: u16 = 0x0409;
/// The code page of the version strings: UTF-16 (1200).
const CODEPAGE_UNICODE: u16 = 1200;

/// The type or the name of a resource: a number or a string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResId {
    Id(u16),
    Name(String),
}

/// One resource: type, name, language and its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    pub kind: ResId,
    pub name: ResId,
    pub lang: u16,
    pub data: Vec<u8>,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn put_u16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn align(v: usize, to: usize) -> usize {
    if to <= 1 { v } else { v.div_ceil(to) * to }
}

/// True when `ico` starts like an `.ico` file (reserved 0, type 1, at least one image).
pub fn is_ico(ico: &[u8]) -> bool {
    u16_at(ico, 0) == Some(0) && u16_at(ico, 2) == Some(1) && u16_at(ico, 4).is_some_and(|n| n > 0)
}

/// The resources of an `.ico` file: every image as an RT_ICON (ids 1..n) and the
/// icon group `group` that lists them, which Explorer shows for the file.
pub fn icon_resources(ico: &[u8], group: u16) -> Result<Vec<Resource>, String> {
    let bad = || "not an .ico file".to_string();
    if u16_at(ico, 0) != Some(0) || u16_at(ico, 2) != Some(1) {
        return Err(bad());
    }
    let count = u16_at(ico, 4).ok_or_else(bad)?;
    if count == 0 {
        return Err("the .ico file has no images".into());
    }
    let mut out = Vec::new();
    let mut dir = Vec::new();
    dir.extend_from_slice(&0u16.to_le_bytes());
    dir.extend_from_slice(&1u16.to_le_bytes());
    dir.extend_from_slice(&count.to_le_bytes());
    for i in 0..count {
        let d = 6 + 16 * usize::from(i);
        // width, height, colours, reserved, planes, bit count
        let head = ico.get(d..d + 8).ok_or_else(bad)?;
        let size = u32_at(ico, d + 8).ok_or_else(bad)? as usize;
        let offset = u32_at(ico, d + 12).ok_or_else(bad)? as usize;
        let image = ico.get(offset..offset.checked_add(size).ok_or_else(bad)?).ok_or_else(bad)?;
        let id = i + 1;
        out.push(Resource { kind: ResId::Id(RT_ICON), name: ResId::Id(id), lang: LANG_EN_US, data: image.to_vec() });
        dir.extend_from_slice(head);
        dir.extend_from_slice(&(size as u32).to_le_bytes());
        dir.extend_from_slice(&id.to_le_bytes());
    }
    out.push(Resource { kind: ResId::Id(RT_GROUP_ICON), name: ResId::Id(group), lang: LANG_EN_US, data: dir });
    Ok(out)
}

/// What `$VERSIONINFO` gives: the numeric versions (FILEVERSION#, PRODUCTVERSION#)
/// and the text fields (CompanyName, FileDescription, ...) in the order given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VersionInfo {
    pub file_version: Option<[u16; 4]>,
    pub product_version: Option<[u16; 4]>,
    /// The file is a pre-release (VS_FF_PRERELEASE; `$VERSIONINFO` does not set it).
    pub prerelease: bool,
    pub strings: Vec<(String, String)>,
}

/// `"1,2,3,4"` (or `1.2.3.4`) as four numbers of 0 to 65535.
pub fn parse_version_numbers(s: &str) -> Result<[u16; 4], String> {
    let parts: Vec<&str> = s.split([',', '.']).map(str::trim).collect();
    let err = || format!("'{s}' is not four numbers of 0 to 65535 (major,minor,revision,build)");
    if parts.len() != 4 {
        return Err(err());
    }
    let mut v = [0u16; 4];
    for (slot, p) in v.iter_mut().zip(&parts) {
        *slot = p.parse::<u16>().map_err(|_| err())?;
    }
    Ok(v)
}

/// UTF-16LE with the terminating 0.
fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn pad4(b: &mut Vec<u8>) {
    while !b.len().is_multiple_of(4) {
        b.push(0);
    }
}

/// One block of a version resource: length, value length, type (1 text, 0
/// binary), key, the value and the child blocks, each on a 4-byte boundary.
fn block(key: &str, value: &[u8], value_len: u16, text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0, 0];
    b.extend_from_slice(&value_len.to_le_bytes());
    b.extend_from_slice(&u16::from(text).to_le_bytes());
    b.extend_from_slice(&wide(key));
    pad4(&mut b);
    b.extend_from_slice(value);
    for c in children {
        pad4(&mut b);
        b.extend_from_slice(c);
    }
    // A length that does not fit is written as the largest one, never wrapped around to a
    // small number: the outermost length then differs from the size of the resource,
    // which `set_resources` refuses (see `version_fits`).
    let len = u16::try_from(b.len()).unwrap_or(u16::MAX);
    b[..2].copy_from_slice(&len.to_le_bytes());
    b
}

/// True when every length in a VS_VERSIONINFO block fits its 16-bit field. Each block
/// holds the ones inside it, so the outermost length matches the size exactly then.
fn version_fits(res: &[u8]) -> bool {
    u16_at(res, 0).is_some_and(|len| usize::from(len) == res.len())
}

fn dotted(v: [u16; 4]) -> String {
    format!("{}.{}.{}.{}", v[0], v[1], v[2], v[3])
}

/// The VS_VERSIONINFO resource. A missing numeric version is 0.0.0.0; a missing
/// FileVersion or ProductVersion text is the numeric version, when that is given.
/// The format counts every block in 16 bits, so all of it must stay under 64 KB;
/// [`set_resources`] refuses one that does not.
pub fn version_resource(info: &VersionInfo) -> Vec<u8> {
    let file = info.file_version.unwrap_or_default();
    let product = info.product_version.unwrap_or_default();
    let ms = |v: [u16; 4]| (u32::from(v[0]) << 16) | u32::from(v[1]);
    let ls = |v: [u16; 4]| (u32::from(v[2]) << 16) | u32::from(v[3]);
    const VOS_NT_WINDOWS32: u32 = 0x0004_0004;
    const VFT_APP: u32 = 0x1;
    const VS_FF_PRERELEASE: u32 = 0x2;
    let fixed: Vec<u8> = [
        0xFEEF_04BD, // signature
        0x0001_0000, // structure version
        ms(file),
        ls(file),
        ms(product),
        ls(product),
        0x3F, // valid flags
        if info.prerelease { VS_FF_PRERELEASE } else { 0 }, // flags
        VOS_NT_WINDOWS32,
        VFT_APP,
        0,
        0,
        0,
    ]
    .iter()
    .flat_map(|v: &u32| v.to_le_bytes())
    .collect();
    let mut fields = info.strings.clone();
    let has = |f: &[(String, String)], k: &str| f.iter().any(|(key, _)| key.eq_ignore_ascii_case(k));
    if let Some(v) = info.file_version.filter(|_| !has(&fields, "FileVersion")) {
        fields.push(("FileVersion".into(), dotted(v)));
    }
    if let Some(v) = info.product_version.filter(|_| !has(&fields, "ProductVersion")) {
        fields.push(("ProductVersion".into(), dotted(v)));
    }
    let strings: Vec<Vec<u8>> = fields
        .iter()
        .map(|(k, v)| {
            let w = wide(v);
            block(k, &w, u16::try_from(w.len() / 2).unwrap_or(u16::MAX), true, &[])
        })
        .collect();
    let table = block(&format!("{LANG_EN_US:04X}{CODEPAGE_UNICODE:04X}"), &[], 0, true, &strings);
    let string_info = block("StringFileInfo", &[], 0, true, &[table]);
    let translation: Vec<u8> = [LANG_EN_US, CODEPAGE_UNICODE].iter().flat_map(|v| v.to_le_bytes()).collect();
    let var = block("Translation", &translation, 4, false, &[]);
    let var_info = block("VarFileInfo", &[], 0, true, &[var]);
    block("VS_VERSION_INFO", &fixed, fixed.len() as u16, false, &[string_info, var_info])
}

/// Where the parts of a PE file are.
struct Pe {
    /// Offset of the optional header.
    opt: usize,
    /// Offset of the data directories.
    dirs: usize,
    dir_count: usize,
    sections: usize,
    section_count: usize,
    file_align: usize,
    section_align: usize,
    size_of_headers: usize,
}

impl Pe {
    fn parse(exe: &[u8]) -> Result<Pe, String> {
        let bad = || "not a Windows executable".to_string();
        if exe.get(..2) != Some(b"MZ") {
            return Err(bad());
        }
        let pe = u32_at(exe, 0x3C).ok_or_else(bad)? as usize;
        if exe.get(pe..pe + 4) != Some(b"PE\0\0") {
            return Err(bad());
        }
        let section_count = usize::from(u16_at(exe, pe + 6).ok_or_else(bad)?);
        let opt_size = usize::from(u16_at(exe, pe + 20).ok_or_else(bad)?);
        let opt = pe + 24;
        let (count_at, dirs) = match u16_at(exe, opt).ok_or_else(bad)? {
            0x10B => (opt + 92, opt + 96),
            0x20B => (opt + 108, opt + 112),
            _ => return Err(bad()),
        };
        let dir_count = u32_at(exe, count_at).ok_or_else(bad)? as usize;
        let sections = opt + opt_size;
        if dir_count < 3 || dirs + 8 * dir_count > sections || sections + 40 * section_count > exe.len() {
            return Err(bad());
        }
        Ok(Pe {
            opt,
            dirs,
            dir_count,
            sections,
            section_count,
            file_align: u32_at(exe, opt + 36).ok_or_else(bad)? as usize,
            section_align: u32_at(exe, opt + 32).ok_or_else(bad)? as usize,
            size_of_headers: u32_at(exe, opt + 60).ok_or_else(bad)? as usize,
        })
    }

    fn section(&self, exe: &[u8], i: usize) -> Section {
        let h = self.sections + 40 * i;
        Section {
            header: h,
            name: exe[h..h + 8].to_vec(),
            vsize: u32_at(exe, h + 8).unwrap_or(0) as usize,
            va: u32_at(exe, h + 12).unwrap_or(0) as usize,
            raw_size: u32_at(exe, h + 16).unwrap_or(0) as usize,
            raw_ptr: u32_at(exe, h + 20).unwrap_or(0) as usize,
        }
    }

    fn dir(&self, exe: &[u8], i: usize) -> (usize, usize) {
        if i >= self.dir_count {
            return (0, 0);
        }
        (u32_at(exe, self.dirs + 8 * i).unwrap_or(0) as usize, u32_at(exe, self.dirs + 8 * i + 4).unwrap_or(0) as usize)
    }
}

struct Section {
    header: usize,
    name: Vec<u8>,
    vsize: usize,
    va: usize,
    raw_size: usize,
    raw_ptr: usize,
}

const DIR_RESOURCE: usize = 2;
const DIR_SECURITY: usize = 4;
/// Directory entries [`read_resources`] walks at most, over all levels. A program's
/// resources (an icon in a few sizes, the version) need a few dozen.
const MAX_RESOURCE_ENTRIES: usize = 65_536;

/// The resources of a PE file (none when it has no resource section).
pub fn read_resources(exe: &[u8]) -> Result<Vec<Resource>, String> {
    let pe = Pe::parse(exe)?;
    let (rva, size) = pe.dir(exe, DIR_RESOURCE);
    if rva == 0 || size == 0 {
        return Ok(Vec::new());
    }
    let secs: Vec<Section> = (0..pe.section_count).map(|i| pe.section(exe, i)).collect();
    let to_file = |rva: usize| -> Option<usize> {
        secs.iter().find(|s| rva >= s.va && rva < s.va + s.vsize.max(s.raw_size)).map(|s| rva - s.va + s.raw_ptr)
    };
    let damaged = || "the resource section is damaged".to_string();
    let base = to_file(rva).ok_or_else(damaged)?;
    let id_at = |entry: usize| -> Option<ResId> {
        let n = u32_at(exe, entry)?;
        if n & 0x8000_0000 == 0 {
            return Some(ResId::Id(n as u16));
        }
        let at = base + (n & 0x7FFF_FFFF) as usize;
        let len = usize::from(u16_at(exe, at)?);
        let units: Vec<u16> = (0..len).map(|i| u16_at(exe, at + 2 + 2 * i)).collect::<Option<_>>()?;
        Some(ResId::Name(String::from_utf16_lossy(&units)))
    };
    // A damaged or hostile file can point many entries at one directory or one block of
    // data, so the work and the copies would multiply level by level. Real resource
    // trees are small and never share data: cap the entries walked in all, and the bytes
    // copied at the size of the file itself.
    let walked = std::cell::Cell::new(0usize);
    let mut copied = 0usize;
    // (entry offset, child offset relative to the section, is a directory)
    let entries = |dir: usize| -> Option<Vec<(usize, usize, bool)>> {
        let at = base + dir;
        let n = usize::from(u16_at(exe, at + 12)?) + usize::from(u16_at(exe, at + 14)?);
        walked.set(walked.get() + n);
        if walked.get() > MAX_RESOURCE_ENTRIES {
            return None;
        }
        (0..n)
            .map(|i| {
                let e = at + 16 + 8 * i;
                let child = u32_at(exe, e + 4)?;
                Some((e, (child & 0x7FFF_FFFF) as usize, child & 0x8000_0000 != 0))
            })
            .collect()
    };
    let mut out = Vec::new();
    for (te, tdir, tsub) in entries(0).ok_or_else(damaged)? {
        let kind = id_at(te).ok_or_else(damaged)?;
        if !tsub {
            return Err(damaged());
        }
        for (ne, ndir, nsub) in entries(tdir).ok_or_else(damaged)? {
            let name = id_at(ne).ok_or_else(damaged)?;
            if !nsub {
                return Err(damaged());
            }
            for (le, data, lsub) in entries(ndir).ok_or_else(damaged)? {
                let lang = u32_at(exe, le).ok_or_else(damaged)? as u16;
                if lsub {
                    return Err(damaged());
                }
                let d = base + data;
                let (drva, dsize) = (u32_at(exe, d).ok_or_else(damaged)? as usize, u32_at(exe, d + 4).ok_or_else(damaged)? as usize);
                let at = to_file(drva).ok_or_else(damaged)?;
                let bytes = exe.get(at..at.checked_add(dsize).ok_or_else(damaged)?).ok_or_else(damaged)?;
                copied += dsize;
                if copied > exe.len() {
                    return Err(damaged());
                }
                out.push(Resource { kind: kind.clone(), name: name.clone(), lang, data: bytes.to_vec() });
            }
        }
    }
    Ok(out)
}

/// Order of entries in a resource directory: names first (by name), then numbers.
fn id_order(a: &ResId, b: &ResId) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (ResId::Name(x), ResId::Name(y)) => {
            let up = |s: &str| s.encode_utf16().map(|u| if (0x61..=0x7A).contains(&u) { u - 32 } else { u }).collect::<Vec<u16>>();
            up(x).cmp(&up(y))
        }
        (ResId::Name(_), ResId::Id(_)) => Ordering::Less,
        (ResId::Id(_), ResId::Name(_)) => Ordering::Greater,
        (ResId::Id(x), ResId::Id(y)) => x.cmp(y),
    }
}

/// The bytes of a resource section at `rva` holding `res`.
pub fn build_resource_section(res: &[Resource], rva: u32) -> Vec<u8> {
    // type -> name -> (lang, data index)
    // (language, index into `res`) per name, names per type
    type Names = Vec<(ResId, Vec<(u16, usize)>)>;
    let mut tree: Vec<(ResId, Names)> = Vec::new();
    for (i, r) in res.iter().enumerate() {
        let t = match tree.iter().position(|(k, _)| *k == r.kind) {
            Some(t) => t,
            None => {
                tree.push((r.kind.clone(), Vec::new()));
                tree.len() - 1
            }
        };
        let names = &mut tree[t].1;
        let n = match names.iter().position(|(k, _)| *k == r.name) {
            Some(n) => n,
            None => {
                names.push((r.name.clone(), Vec::new()));
                names.len() - 1
            }
        };
        names[n].1.push((r.lang, i));
    }
    tree.sort_by(|a, b| id_order(&a.0, &b.0));
    for (_, names) in &mut tree {
        names.sort_by(|a, b| id_order(&a.0, &b.0));
        for (_, langs) in names.iter_mut() {
            langs.sort_by_key(|l| l.0);
        }
    }
    let dir_size = |n: usize| 16 + 8 * n;
    // layout: every directory, then the data entries, then the names, then the data
    let mut dirs_len = dir_size(tree.len());
    for (_, names) in &tree {
        dirs_len += dir_size(names.len());
        for (_, langs) in names {
            dirs_len += dir_size(langs.len());
        }
    }
    let entries_at = dirs_len;
    let names_at = entries_at + 16 * res.len();
    let mut names_blob: Vec<u8> = Vec::new();
    let mut name_offsets: Vec<(String, usize)> = Vec::new();
    let mut name_offset = |s: &str, blob: &mut Vec<u8>| -> usize {
        if let Some((_, o)) = name_offsets.iter().find(|(n, _)| n == s) {
            return *o;
        }
        let o = names_at + blob.len();
        let units: Vec<u16> = s.encode_utf16().collect();
        blob.extend_from_slice(&(units.len() as u16).to_le_bytes());
        blob.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        name_offsets.push((s.to_string(), o));
        o
    };
    let mut out = vec![0u8; dirs_len + 16 * res.len()];
    let mut next_dir = 0usize;
    let mut next_entry = entries_at;
    let mut write_dir = |out: &mut Vec<u8>, ids: &[&ResId], blob: &mut Vec<u8>| -> (usize, Vec<usize>) {
        let at = next_dir;
        next_dir += dir_size(ids.len());
        let named = ids.iter().filter(|i| matches!(i, ResId::Name(_))).count();
        put_u16(out, at + 12, named as u16);
        put_u16(out, at + 14, (ids.len() - named) as u16);
        let mut slots = Vec::new();
        for (k, id) in ids.iter().enumerate() {
            let e = at + 16 + 8 * k;
            let v = match id {
                ResId::Id(n) => u32::from(*n),
                ResId::Name(s) => 0x8000_0000 | name_offset(s, blob) as u32,
            };
            put_u32(out, e, v);
            slots.push(e + 4);
        }
        (at, slots)
    };
    let mut data_order: Vec<(usize, usize)> = Vec::new(); // (data entry offset, resource index)
    let type_ids: Vec<&ResId> = tree.iter().map(|(k, _)| k).collect();
    let (_, type_slots) = write_dir(&mut out, &type_ids, &mut names_blob);
    for ((_, names), tslot) in tree.iter().zip(type_slots) {
        let name_ids: Vec<&ResId> = names.iter().map(|(k, _)| k).collect();
        let (nat, name_slots) = write_dir(&mut out, &name_ids, &mut names_blob);
        put_u32(&mut out, tslot, 0x8000_0000 | nat as u32);
        for ((_, langs), nslot) in names.iter().zip(name_slots) {
            let lang_ids: Vec<ResId> = langs.iter().map(|(l, _)| ResId::Id(*l)).collect();
            let lang_refs: Vec<&ResId> = lang_ids.iter().collect();
            let (lat, lang_slots) = write_dir(&mut out, &lang_refs, &mut names_blob);
            put_u32(&mut out, nslot, 0x8000_0000 | lat as u32);
            for ((_, idx), lslot) in langs.iter().zip(lang_slots) {
                put_u32(&mut out, lslot, next_entry as u32);
                data_order.push((next_entry, *idx));
                next_entry += 16;
            }
        }
    }
    out.extend_from_slice(&names_blob);
    for (entry, idx) in data_order {
        while !out.len().is_multiple_of(8) {
            out.push(0);
        }
        let data = &res[idx].data;
        let at = rva + out.len() as u32;
        put_u32(&mut out, entry, at);
        put_u32(&mut out, entry + 4, data.len() as u32);
        out.extend_from_slice(data);
    }
    out
}

/// `exe` with `add` in its resources: each one replaces the resources of the same
/// type and name, the others stay. The resource section is rewritten in place when
/// it is the last section, else a new one is added after the last section; the
/// bytes after the sections (a packed runner, the program) follow it unchanged.
pub fn set_resources(exe: &[u8], add: &[Resource]) -> Result<Vec<u8>, String> {
    let pe = Pe::parse(exe)?;
    let (sec_rva, sec_size) = pe.dir(exe, DIR_SECURITY);
    if sec_rva != 0 || sec_size != 0 {
        return Err("the executable is signed; a signature would no longer match".into());
    }
    if add.iter().any(|r| r.kind == ResId::Id(RT_VERSION) && !version_fits(&r.data)) {
        return Err("the version information is too long (a version resource holds at most 65535 bytes; shorten its text fields)".into());
    }
    let mut res: Vec<Resource> =
        read_resources(exe)?.into_iter().filter(|r| !add.iter().any(|a| a.kind == r.kind && a.name == r.name)).collect();
    res.extend_from_slice(add);

    let secs: Vec<Section> = (0..pe.section_count).map(|i| pe.section(exe, i)).collect();
    let image_end = secs.iter().map(|s| s.raw_ptr + s.raw_size).max().unwrap_or(pe.size_of_headers);
    if image_end > exe.len() {
        return Err("the executable is damaged (a section lies past its end)".into());
    }
    let overlay = &exe[image_end..];
    let (old_rva, _) = pe.dir(exe, DIR_RESOURCE);
    // the last section by address and in the file: it may grow without moving others
    let last = secs.iter().enumerate().max_by_key(|(_, s)| s.va).map(|(i, _)| i);
    let reuse = last.filter(|&i| {
        let s = &secs[i];
        old_rva != 0 && s.va == old_rva && s.raw_ptr + s.raw_size == image_end && s.name.starts_with(b".rsrc")
    });

    let mut out;
    let (header, va, raw_ptr) = match reuse {
        Some(i) => {
            let s = &secs[i];
            out = exe[..s.raw_ptr].to_vec();
            (s.header, s.va, s.raw_ptr)
        }
        None => {
            let header = pe.sections + 40 * pe.section_count;
            let first_raw = secs.iter().filter(|s| s.raw_size > 0).map(|s| s.raw_ptr).min().unwrap_or(usize::MAX);
            if header + 40 > pe.size_of_headers.min(first_raw) {
                return Err("the executable has no room for another section".into());
            }
            let va = align(secs.iter().map(|s| s.va + s.vsize.max(s.raw_size)).max().unwrap_or(pe.size_of_headers), pe.section_align);
            let raw_ptr = align(image_end, pe.file_align);
            out = exe[..image_end].to_vec();
            out.resize(raw_ptr, 0);
            (header, va, raw_ptr)
        }
    };
    let data = build_resource_section(&res, va as u32);
    let raw_size = align(data.len(), pe.file_align);
    out.extend_from_slice(&data);
    out.resize(raw_ptr + raw_size, 0);
    out.extend_from_slice(overlay);

    // the section header
    let mut h = [0u8; 40];
    h[..8].copy_from_slice(b".rsrc\0\0\0");
    put_u32(&mut h, 8, data.len() as u32);
    put_u32(&mut h, 12, va as u32);
    put_u32(&mut h, 16, raw_size as u32);
    put_u32(&mut h, 20, raw_ptr as u32);
    // initialized data, readable
    put_u32(&mut h, 36, 0x4000_0040);
    out[header..header + 40].copy_from_slice(&h);
    if reuse.is_none() {
        let pe_at = pe.opt - 24;
        put_u16(&mut out, pe_at + 6, (pe.section_count + 1) as u16);
    }
    // the image size, the resource directory; the checksum is not checked for programs
    let image_size = align(
        (0..pe.section_count + usize::from(reuse.is_none()))
            .map(|i| {
                let hh = pe.sections + 40 * i;
                u32_at(&out, hh + 12).unwrap_or(0) as usize + (u32_at(&out, hh + 8).unwrap_or(0) as usize).max(u32_at(&out, hh + 16).unwrap_or(0) as usize)
            })
            .max()
            .unwrap_or(0),
        pe.section_align,
    );
    put_u32(&mut out, pe.opt + 56, image_size as u32);
    put_u32(&mut out, pe.dirs + 8 * DIR_RESOURCE, va as u32);
    put_u32(&mut out, pe.dirs + 8 * DIR_RESOURCE + 4, data.len() as u32);
    put_u32(&mut out, pe.opt + 64, 0);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text fields of a VS_VERSIONINFO resource (key, value): reads back what
    /// `version_resource` wrote.
    fn version_strings(res: &[u8]) -> Vec<(String, String)> {
        // a block: u16 length, u16 value length, u16 type, key (UTF-16, 0-ended), padding
        fn key_end(b: &[u8], at: usize) -> Option<(String, usize)> {
            let mut units = Vec::new();
            let mut p = at + 6;
            loop {
                let u = u16_at(b, p)?;
                p += 2;
                if u == 0 {
                    break;
                }
                units.push(u);
            }
            Some((String::from_utf16_lossy(&units), align(p, 4)))
        }
        fn walk(b: &[u8], at: usize, end: usize, depth: u32, out: &mut Vec<(String, String)>) -> Option<()> {
            let mut p = at;
            while p + 6 <= end {
                let len = usize::from(u16_at(b, p)?);
                if len == 0 {
                    break;
                }
                let value_len = usize::from(u16_at(b, p + 2)?);
                let text = u16_at(b, p + 4)? == 1;
                let (key, value_at) = key_end(b, p)?;
                let next = (p + len).min(end);
                if depth == 3 && text {
                    let units: Vec<u16> = (0..value_len).filter_map(|i| u16_at(b, value_at + 2 * i)).take_while(|&u| u != 0).collect();
                    out.push((key, String::from_utf16_lossy(&units)));
                } else if depth == 1 && key == "StringFileInfo" || depth == 2 {
                    walk(b, value_at, next, depth + 1, out)?;
                }
                p = align(next, 4);
            }
            Some(())
        }
        let mut out = Vec::new();
        if let Some((_, value_at)) = key_end(res, 0) {
            let fixed = usize::from(u16_at(res, 2).unwrap_or(0));
            let end = usize::from(u16_at(res, 0).unwrap_or(0)).min(res.len());
            let _ = walk(res, align(value_at + fixed, 4), end, 1, &mut out);
        }
        out
    }

    /// A small PE32+ file: headers, one code section, then `overlay`.
    fn tiny_pe(overlay: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        b[..2].copy_from_slice(b"MZ");
        put_u32(&mut b, 0x3C, 0x80);
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        put_u16(&mut b, 0x84, 0x8664);
        put_u16(&mut b, 0x86, 1); // sections
        put_u16(&mut b, 0x94, 240); // optional header size
        let opt = 0x98;
        put_u16(&mut b, opt, 0x20B);
        put_u32(&mut b, opt + 32, 0x1000); // section alignment
        put_u32(&mut b, opt + 36, 0x200); // file alignment
        put_u32(&mut b, opt + 56, 0x2000); // image size
        put_u32(&mut b, opt + 60, 0x400); // headers size
        put_u32(&mut b, opt + 108, 16); // data directories
        let s = opt + 240;
        b[s..s + 8].copy_from_slice(b".text\0\0\0");
        put_u32(&mut b, s + 8, 0x10);
        put_u32(&mut b, s + 12, 0x1000);
        put_u32(&mut b, s + 16, 0x200);
        put_u32(&mut b, s + 20, 0x400);
        put_u32(&mut b, s + 36, 0x6000_0020);
        b.extend_from_slice(&[0xC3; 0x200]);
        b.extend_from_slice(overlay);
        b
    }

    fn sample_ico() -> Vec<u8> {
        // two "images" of 5 and 3 bytes
        let mut ico = vec![0, 0, 1, 0, 2, 0];
        let entries = [(16u8, 5u32, 38u32), (32u8, 3u32, 43u32)];
        for (w, size, off) in entries {
            ico.extend_from_slice(&[w, w, 0, 0, 1, 0, 32, 0]);
            ico.extend_from_slice(&size.to_le_bytes());
            ico.extend_from_slice(&off.to_le_bytes());
        }
        ico.extend_from_slice(b"AAAAABBB");
        ico
    }

    fn sample_version() -> VersionInfo {
        VersionInfo {
            file_version: Some([1, 2, 3, 4]),
            product_version: None,
            prerelease: false,
            strings: vec![("CompanyName".into(), "Acme Ltd".into()), ("ProductName".into(), "Rocket \u{0E01}".into())],
        }
    }

    #[test]
    fn icon_and_version_resources_read_back() {
        let program = {
            let mut p = b"zlibstream".to_vec();
            p.extend_from_slice(&10u64.to_le_bytes());
            p.extend_from_slice(&40u64.to_le_bytes());
            p.extend_from_slice(crate::MAGIC_IR_ZLIB);
            p
        };
        let exe = tiny_pe(&program);
        let mut add = icon_resources(&sample_ico(), 1).unwrap();
        add.push(Resource { kind: ResId::Id(RT_VERSION), name: ResId::Id(1), lang: LANG_EN_US, data: version_resource(&sample_version()) });
        let out = set_resources(&exe, &add).unwrap();
        // the program is still found from the end of the file
        let (p, _) = crate::program(&out).unwrap();
        assert_eq!(p, crate::Program::IrZlib { stream: b"zlibstream", len: 40 });
        let back = read_resources(&out).unwrap();
        let find = |k: u16, n: u16| back.iter().find(|r| r.kind == ResId::Id(k) && r.name == ResId::Id(n)).map(|r| r.data.clone());
        assert_eq!(find(RT_ICON, 1).unwrap(), b"AAAAA");
        assert_eq!(find(RT_ICON, 2).unwrap(), b"BBB");
        let group = find(RT_GROUP_ICON, 1).unwrap();
        assert_eq!(u16_at(&group, 4), Some(2));
        assert_eq!(u16_at(&group, 6 + 12), Some(1)); // first entry names icon 1
        let strings = version_strings(&find(RT_VERSION, 1).unwrap());
        assert!(strings.contains(&("CompanyName".into(), "Acme Ltd".into())));
        assert!(strings.contains(&("ProductName".into(), "Rocket \u{0E01}".into())));
        assert!(strings.contains(&("FileVersion".into(), "1.2.3.4".into())));
        // one new section, the image size covers it
        let pe = Pe::parse(&out).unwrap();
        assert_eq!(pe.section_count, 2);
        let rsrc = pe.section(&out, 1);
        assert_eq!(rsrc.name, b".rsrc\0\0\0");
        assert_eq!(rsrc.va, 0x2000);
        assert_eq!(u32_at(&out, pe.opt + 56), Some(0x3000));
    }

    #[test]
    fn a_second_edit_replaces_the_resource_section() {
        let exe = tiny_pe(b"OVERLAY");
        let once = set_resources(&exe, &icon_resources(&sample_ico(), 1).unwrap()).unwrap();
        let v = Resource { kind: ResId::Id(RT_VERSION), name: ResId::Id(1), lang: LANG_EN_US, data: version_resource(&sample_version()) };
        let twice = set_resources(&once, std::slice::from_ref(&v)).unwrap();
        assert!(twice.ends_with(b"OVERLAY"));
        assert_eq!(Pe::parse(&twice).unwrap().section_count, 2);
        let back = read_resources(&twice).unwrap();
        // the icons stay, the version is added
        assert_eq!(back.len(), 4);
        assert!(back.contains(&v));
    }

    #[test]
    fn named_resources_round_trip() {
        let res = vec![
            Resource { kind: ResId::Name("DATA".into()), name: ResId::Name("one".into()), lang: 0, data: vec![1, 2, 3] },
            Resource { kind: ResId::Id(10), name: ResId::Id(7), lang: 0x0407, data: vec![4] },
        ];
        let out = set_resources(&tiny_pe(b""), &res).unwrap();
        let back = read_resources(&out).unwrap();
        assert_eq!(back, res);
    }

    #[test]
    fn version_text_too_long_for_16_bit_lengths_is_refused() {
        let mut info = sample_version();
        info.strings.push(("Comments".into(), "x".repeat(40_000)));
        let data = version_resource(&info);
        assert!(!version_fits(&data));
        let v = Resource { kind: ResId::Id(RT_VERSION), name: ResId::Id(1), lang: LANG_EN_US, data };
        let e = set_resources(&tiny_pe(b""), &[v]).unwrap_err();
        assert!(e.contains("too long"), "{e}");
        // just under the limit is fine
        let mut info = sample_version();
        info.strings.push(("Comments".into(), "x".repeat(30_000)));
        assert!(version_fits(&version_resource(&info)));
    }

    /// Entries that all point at one directory or one block of data cannot make the
    /// reader walk or copy without end.
    #[test]
    fn shared_resource_entries_are_bounded() {
        // one type -> one name -> one language -> 4 KB of data, then every directory
        // widened to 4096 entries that all point to the same child
        let res = vec![Resource { kind: ResId::Id(10), name: ResId::Id(1), lang: 0, data: vec![7; 4096] }];
        let mut exe = set_resources(&tiny_pe(b""), &res).unwrap();
        let pe = Pe::parse(&exe).unwrap();
        let rsrc = pe.section(&exe, 1);
        let (base, va, old_len) = (rsrc.raw_ptr, rsrc.va, rsrc.raw_size);
        // the one data entry (type -> name -> language -> data), each child in the
        // directory's first entry
        let child = |exe: &[u8], d: usize| (u32_at(exe, base + d + 20).unwrap() & 0x7FFF_FFFF) as usize;
        let old_entry = child(&exe, child(&exe, child(&exe, 0)));
        let entry: Vec<u8> = exe[base + old_entry..base + old_entry + 16].to_vec();
        // a new tree after the old one: three directories of 4096 entries, each entry
        // pointing at the next directory, the last ones all at the same data entry
        let n = 4096usize;
        let dir_len = 16 + 8 * n;
        let size = 3 * dir_len + 16;
        exe.extend(std::iter::repeat_n(0u8, size));
        let tree = base + old_len;
        for level in 0..3 {
            let d = tree + level * dir_len;
            put_u16(&mut exe, d + 14, n as u16);
            for i in 0..n {
                let e = d + 16 + 8 * i;
                put_u32(&mut exe, e, 1);
                // offsets are from the start of the tree the data directory names
                let to = if level < 2 { 0x8000_0000 | ((level + 1) * dir_len) as u32 } else { (3 * dir_len) as u32 };
                put_u32(&mut exe, e + 4, to);
            }
        }
        exe[tree + 3 * dir_len..tree + 3 * dir_len + 16].copy_from_slice(&entry);
        // the section grows to hold the tree, and the data directory points at it
        let s = pe.sections + 40;
        for at in [s + 8, s + 16] {
            put_u32(&mut exe, at, (old_len + size) as u32);
        }
        put_u32(&mut exe, pe.dirs + 8 * DIR_RESOURCE, (va + old_len) as u32);
        let t = std::time::Instant::now();
        assert!(read_resources(&exe).is_err());
        assert!(t.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn rejects_what_it_cannot_change() {
        assert!(icon_resources(b"not an icon", 1).is_err());
        assert!(!is_ico(b"not an icon"));
        assert!(is_ico(&sample_ico()));
        assert!(set_resources(b"\x7fELF", &[]).is_err());
        assert_eq!(parse_version_numbers("1,2,3,4"), Ok([1, 2, 3, 4]));
        assert!(parse_version_numbers("1,2,3").is_err());
        assert!(parse_version_numbers("1,2,3,70000").is_err());
    }

    /// The test program itself is a real Windows executable.
    #[cfg(windows)]
    #[test]
    fn real_executable_keeps_its_overlay() {
        let mut exe = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        exe.extend_from_slice(b"TAIL-BYTES");
        let v = Resource { kind: ResId::Id(RT_VERSION), name: ResId::Id(1), lang: LANG_EN_US, data: version_resource(&sample_version()) };
        let out = set_resources(&exe, std::slice::from_ref(&v)).unwrap();
        assert!(out.ends_with(b"TAIL-BYTES"));
        assert!(read_resources(&out).unwrap().contains(&v));
    }

    /// `$EXEICON` takes any file: one that is cut short, or whose images lie outside it,
    /// is an error of the program being compiled, not a crash of the compiler.
    #[test]
    fn damaged_icon_files_are_errors() {
        let ico = sample_ico();
        assert!(icon_resources(&ico, 1).is_ok());
        for n in 0..ico.len() {
            assert!(icon_resources(&ico[..n], 1).is_err(), "the first {n} bytes");
        }
        // the size and the place of the second image
        for (at, v) in [(6 + 16 + 8, 4u32), (6 + 16 + 8, u32::MAX), (6 + 16 + 12, 44), (6 + 16 + 12, u32::MAX)] {
            let mut bad = ico.clone();
            put_u32(&mut bad, at, v);
            assert!(icon_resources(&bad, 1).is_err(), "{v} at {at}");
        }
        let mut none = ico.clone();
        put_u16(&mut none, 4, 0);
        assert!(icon_resources(&none, 1).unwrap_err().contains("no images"));
        assert!(!is_ico(&none));
        let mut cursor = ico;
        put_u16(&mut cursor, 2, 2);
        assert!(icon_resources(&cursor, 1).is_err() && !is_ico(&cursor), "a .cur file");
    }

    #[test]
    fn version_numbers_in_either_notation() {
        assert_eq!(parse_version_numbers(" 1 , 2 , 3 , 65535 "), Ok([1, 2, 3, 65535]));
        assert_eq!(parse_version_numbers("1.2.3.4"), Ok([1, 2, 3, 4]));
        for bad in ["", "1.2.3.4.5", "1.2.3.", "1.2.3.x", "1.2.3.-4", "1.2.3.65536"] {
            let e = parse_version_numbers(bad).unwrap_err();
            assert!(e.contains(&format!("'{bad}'")), "{e}");
        }
    }

    /// A text the program gives itself wins over the number, whatever the case of its key.
    #[test]
    fn a_version_text_is_not_written_twice() {
        let info = VersionInfo { file_version: Some([1, 2, 3, 4]), product_version: Some([5, 6, 7, 8]), prerelease: false, strings: vec![("fileversion".into(), "1.2 beta".into())] };
        let strings = version_strings(&version_resource(&info));
        assert_eq!(strings, [("fileversion".to_string(), "1.2 beta".to_string()), ("ProductVersion".to_string(), "5.6.7.8".to_string())]);
    }
}
