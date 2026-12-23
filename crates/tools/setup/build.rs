//! Gives the Windows installer the QBNex icon (Explorer, the taskbar, the
//! download list) and its version information (the Details tab of the file's
//! properties: description, versions, product name, copyright, language).
//! Both are made by `qb_payload::resources`, as for a compiled program, and go into a
//! Windows resource file (`.res`), which the linker takes as an input: the Windows
//! linker (`link.exe`) and `lld-link` read `.res` files, so no resource compiler is needed.

use qb_payload::resources::{icon_resources, version_resource, ResId, VersionInfo, LANG_EN_US, RT_ICON, RT_VERSION};
use std::path::Path;

/// MOVEABLE | DISCARDABLE (| PURE for the group), as `rc.exe` writes them.
const FLAGS_ICON: u16 = 0x1010;
const FLAGS_GROUP: u16 = 0x1030;
/// MOVEABLE | PURE.
const FLAGS_VERSION: u16 = 0x0030;

const PRODUCT: &str = "QBNex";
const DESCRIPTION: &str = "QBNex Setup";
/// As in NOTICE.txt.
const COPYRIGHT: &str = "Copyright (C) 2026 Thirawat Sinlapasomsak";

fn main() {
    // read when the script runs: `env!` would keep the folder of the checkout that
    // compiled this script, which a target folder shared by several checkouts reuses
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let ico_path = Path::new(&manifest_dir).join("../../../assets/icons/windows/QBNex.ico");
    println!("cargo:rerun-if-changed={}", ico_path.display());
    println!("cargo:rerun-if-changed=build.rs");
    // the GNU linker does not read .res files; the releases are `*-windows-msvc` builds
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let ico = std::fs::read(&ico_path).unwrap_or_else(|e| panic!("cannot read {}: {e}", ico_path.display()));
    let mut res = res_from_ico(&ico).unwrap_or_else(|e| panic!("{}: {e}", ico_path.display()));
    let version = std::env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    entry(&mut res, RT_VERSION, 1, FLAGS_VERSION, &version_info(&version));
    let out = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("qbnex-setup.res");
    std::fs::write(&out, res).unwrap_or_else(|e| panic!("cannot write {}: {e}", out.display()));
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

/// One resource entry: header (numeric type and name), then the data padded to 4 bytes.
fn entry(out: &mut Vec<u8>, kind: u16, id: u16, flags: u16, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes()); // DataSize
    out.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize
    out.extend_from_slice(&[0xFF, 0xFF]);
    out.extend_from_slice(&kind.to_le_bytes()); // TYPE
    out.extend_from_slice(&[0xFF, 0xFF]);
    out.extend_from_slice(&id.to_le_bytes()); // NAME
    out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    out.extend_from_slice(&flags.to_le_bytes()); // MemoryFlags
    out.extend_from_slice(&LANG_EN_US.to_le_bytes()); // LanguageId
    out.extend_from_slice(&0u32.to_le_bytes()); // Version
    out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    out.extend_from_slice(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

/// A `.res` file holding the images of the `.ico` and the icon group 1 that lists them,
/// the first icon Explorer shows.
fn res_from_ico(ico: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    // the empty first entry that marks a 32-bit resource file
    out.extend_from_slice(&[0, 0, 0, 0, 32, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]);
    out.extend_from_slice(&[0; 16]);
    for r in icon_resources(ico, 1)? {
        let (ResId::Id(kind), ResId::Id(id)) = (r.kind, r.name) else { unreachable!("icons have numbers") };
        entry(&mut out, kind, id, if kind == RT_ICON { FLAGS_ICON } else { FLAGS_GROUP }, &r.data);
    }
    Ok(out)
}

/// VS_VERSIONINFO for `version` ("2.0.0-preview.2"): the numeric version is
/// 2.0.0.2 (the last number of a pre-release suffix, else 0), the text one
/// is the full version, and a pre-release is flagged as one.
fn version_info(version: &str) -> Vec<u8> {
    let (core, pre) = version.split_once('-').map_or((version, None), |(c, p)| (c, Some(p)));
    let mut n = core.split('.').map(|x| x.parse::<u16>().unwrap_or(0)).chain(std::iter::repeat(0));
    let (major, minor, patch) = (n.next().unwrap_or(0), n.next().unwrap_or(0), n.next().unwrap_or(0));
    let build = pre.and_then(|p| p.rsplit('.').next()).and_then(|x| x.parse::<u16>().ok()).unwrap_or(0);
    let numeric = Some([major, minor, patch, build]);
    let strings = [
        ("CompanyName", "Thirawat Sinlapasomsak"),
        ("FileDescription", DESCRIPTION),
        ("FileVersion", &format!("{major}.{minor}.{patch}.{build}")),
        ("InternalName", "qbnex-setup"),
        ("LegalCopyright", COPYRIGHT),
        ("OriginalFilename", "qbnex-setup.exe"),
        ("ProductName", PRODUCT),
        ("ProductVersion", version),
    ];
    version_resource(&VersionInfo {
        file_version: numeric,
        product_version: numeric,
        prerelease: pre.is_some(),
        strings: strings.map(|(k, v)| (k.to_string(), v.to_string())).into(),
    })
}
