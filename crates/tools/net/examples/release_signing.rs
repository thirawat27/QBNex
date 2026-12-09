//! The release signing key: make a key pair, or sign a release's `SHA256SUMS.txt`.
//!
//! ```text
//! cargo run -p qb-net --example release_signing -- keygen <dir>
//! cargo run -p qb-net --example release_signing -- sign <file> <tag>
//! ```
//!
//! `keygen` writes `<dir>/qbnex-release.key` (the secret key: the 32-byte Ed25519 seed as
//! 64 hex digits, no password: it is protected by where it is kept) and
//! `<dir>/qbnex-release.pub` (the public key, for `crates/tools/net/release-signing.pub`).
//! It never prints the secret key and never overwrites a key file.
//!
//! `sign` reads the secret key from the environment variable `QBNEX_RELEASE_SIGNING_KEY`
//! (the text of `qbnex-release.key`), writes `<file>.sig` for the release `<tag>`, and
//! checks the new signature against the public key pinned in qb-net, so a release is never
//! signed with a key the updaters do not accept.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use ed25519_dalek::{Signer, SigningKey};
use qb_net::sign;

const KEY_ENV: &str = "QBNEX_RELEASE_SIGNING_KEY";

fn write_new(path: &Path, text: &str) -> Result<(), String> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(path).map_err(|e| format!("cannot create {} (a key is never overwritten): {e}", path.display()))?;
    f.write_all(text.as_bytes()).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn keygen(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| format!("no random bytes from the system: {e}"))?;
    let sk = SigningKey::from_bytes(&seed);
    let public = qb_net::hex(sk.verifying_key().as_bytes());
    write_new(&dir.join("qbnex-release.key"), &format!("{}\n", qb_net::hex(&seed)))?;
    write_new(&dir.join("qbnex-release.pub"), &format!("{public}\n"))?;
    println!("secret key: {} (keep it secret, keep a backup)", dir.join("qbnex-release.key").display());
    println!("public key: {}", dir.join("qbnex-release.pub").display());
    Ok(())
}

fn sign_file(file: &Path, tag: &str) -> Result<(), String> {
    let text = std::env::var(KEY_ENV).map_err(|_| format!("{KEY_ENV} is not set"))?;
    let seed = sign::from_hex::<32>(&text).ok_or(format!("{KEY_ENV} is not 64 hex digits (the text of qbnex-release.key)"))?;
    let sk = SigningKey::from_bytes(&seed);
    let data = std::fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let sig = qb_net::hex(&sk.sign(&sign::signed_message(tag, &data)).to_bytes());
    sign::verify(tag, &data, &sig).map_err(|e| format!("the new signature does not verify with the public key built into qb-net ({e}); is {KEY_ENV} the right key?"))?;
    let name = file.file_name().and_then(|n| n.to_str()).ok_or("the file has no name")?;
    let out = file.with_file_name(sign::signature_name(name));
    std::fs::write(&out, format!("{sig}\n")).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    println!("signed {} for {tag} -> {}", file.display(), out.display());
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["keygen", dir] => keygen(Path::new(dir)),
        ["sign", file, tag] => sign_file(Path::new(file), tag),
        _ => Err("usage: release_signing keygen <dir> | sign <file> <tag>".into()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("release_signing: {e}");
            ExitCode::FAILURE
        }
    }
}
