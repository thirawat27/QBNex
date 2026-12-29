//! The signature of a release's checksum list.
//!
//! `SHA256SUMS.txt` says what every file of a release should hash to, but it comes from
//! the same place as the files: whoever can change a release can change its list too. So
//! from QBNex 2.3.0 on, `release.yml` signs the list with the project's Ed25519 key and
//! publishes the signature next to it (`SHA256SUMS.txt.sig`), and qb-update and qbit check
//! it against the public key below before they believe the list. The secret key lives
//! only with the project owner and in the release workflow's secrets.
//!
//! What is signed is `SIGNED_PREFIX`, the release tag, a line end, then the list's bytes:
//! a list signed for one release cannot be passed off as another release's.
//!
//! The signature file is the 64-byte Ed25519 signature as 128 hex digits (a line end
//! after them is allowed).
//!
//! Releases from before 2.3.0 carry no signature; they are still installed (checked by
//! their SHA-256 only, which the tools say). A release from 2.3.0 on without a valid
//! signature is refused.

use ed25519_dalek::{Signature, VerifyingKey};

use crate::version::{Version, precedence};

/// The project's release signing key (Ed25519, 32 bytes as hex), made with
/// `examples/release_signing.rs keygen`.
pub const RELEASE_PUBLIC_KEY: &str = include_str!("../release-signing.pub").trim_ascii();

/// The signature of `<file>` is the asset `<file>.sig`.
pub const SIGNATURE_SUFFIX: &str = ".sig";

/// What every signed message starts with, so a signature made with this key for
/// anything else can never pass as a release's.
pub const SIGNED_PREFIX: &[u8] = b"QBNex release checksums v1\n";

/// The first version whose release is signed.
pub const FIRST_SIGNED: (u64, u64, u64) = (2, 3, 0);

/// The asset that holds the signature of `file`.
pub fn signature_name(file: &str) -> String {
    format!("{file}{SIGNATURE_SUFFIX}")
}

/// The bytes that are signed for the checksum list `sums` of the release tagged `tag`.
pub fn signed_message(tag: &str, sums: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(SIGNED_PREFIX.len() + tag.len() + 1 + sums.len());
    m.extend_from_slice(SIGNED_PREFIX);
    m.extend_from_slice(tag.as_bytes());
    m.push(b'\n');
    m.extend_from_slice(sums);
    m
}

/// True when a release of `version` must carry a valid signature: 2.3.0 and later (its
/// pre-releases came before signing began).
pub fn must_be_signed(version: &Version) -> bool {
    let (major, minor, patch) = FIRST_SIGNED;
    precedence(version, &Version::new(major, minor, patch)).is_ge()
}

/// `N` bytes from exactly `2 * N` hex digits.
pub fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let t = text.trim_ascii().as_bytes();
    // from_str_radix alone would take a sign (+1) as a digit
    if t.len() != 2 * N || !t.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut out = [0u8; N];
    for (i, pair) in t.as_chunks::<2>().0.iter().enumerate() {
        let s = std::str::from_utf8(pair).ok()?;
        out[i] = u8::from_str_radix(s, 16).ok()?;
    }
    Some(out)
}

/// The public key `hex` (64 hex digits).
pub fn public_key(hex: &str) -> Result<VerifyingKey, String> {
    let bytes = from_hex::<32>(hex).ok_or("the public key is not 64 hex digits")?;
    VerifyingKey::from_bytes(&bytes).map_err(|_| "the public key is not an Ed25519 key".to_string())
}

/// Checks `signature` (the text of a `.sig` file) of `sums` of the release `tag` against
/// `key` (64 hex digits).
pub fn verify_with(key: &str, tag: &str, sums: &[u8], signature: &str) -> Result<(), String> {
    let key = public_key(key)?;
    let sig = from_hex::<64>(signature).ok_or("the signature is not 128 hex digits")?;
    // strict: refuses the malleable and small-order forms plain Ed25519 lets through
    key.verify_strict(&signed_message(tag, sums), &Signature::from_bytes(&sig)).map_err(|_| "the signature does not match".to_string())
}

/// Checks `signature` against the project's release key.
pub fn verify(tag: &str, sums: &[u8], signature: &str) -> Result<(), String> {
    verify_with(RELEASE_PUBLIC_KEY, tag, sums, signature)
}

/// The rule both updaters follow for the checksum list `sums_name` of the release tagged
/// `tag`, of `version`: with a signature, it must verify; without one, the release must
/// be older than 2.3.0. Returns whether the list was signed.
pub fn check_sums(version: &Version, tag: &str, sums_name: &str, sums: &[u8], signature: Option<&str>) -> Result<bool, String> {
    check_sums_with(RELEASE_PUBLIC_KEY, version, tag, sums_name, sums, signature)
}

fn check_sums_with(key: &str, version: &Version, tag: &str, sums_name: &str, sums: &[u8], signature: Option<&str>) -> Result<bool, String> {
    let sig_name = signature_name(sums_name);
    match signature {
        Some(sig) => verify_with(key, tag, sums, sig)
            .map(|()| true)
            .map_err(|e| format!("{sums_name} of release {version} is not signed by the QBNex release key ({sig_name}: {e}); nothing was installed")),
        None if must_be_signed(version) => {
            let (a, b, c) = FIRST_SIGNED;
            Err(format!("release {version} has no {sig_name}: releases from {a}.{b}.{c} on are signed, so this one cannot be trusted and nothing was installed"))
        }
        None => Ok(false),
    }
}

/// The note to show when a release from before signing began is installed.
pub fn unsigned_note(version: &Version) -> String {
    let (a, b, c) = FIRST_SIGNED;
    format!("release {version} is from before {a}.{b}.{c} and carries no signature: it is checked by its SHA-256 only")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    /// A key pair made for the test from `seed`, and the signature of `sums` of `tag`.
    fn signed(seed: u8, tag: &str, sums: &[u8]) -> (String, String) {
        let sk = SigningKey::from_bytes(&[seed; 32]);
        let sig = sk.sign(&signed_message(tag, sums));
        (crate::hex(sk.verifying_key().as_bytes()), crate::hex(&sig.to_bytes()))
    }

    fn v(s: &str) -> Version {
        crate::version::parse_tag(s).unwrap()
    }

    #[test]
    fn the_pinned_key_can_be_read() {
        assert!(public_key(RELEASE_PUBLIC_KEY).is_ok(), "{RELEASE_PUBLIC_KEY}");
    }

    /// The registry's workflows check releases with their own copy of the key
    /// (registry/.github/scripts/get-release.sh); it must be this one.
    #[test]
    fn the_registry_checks_with_the_same_key() {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../registry/.github/scripts/get-release.sh");
        let Ok(text) = std::fs::read_to_string(script) else {
            return; // a source package without the registry folder
        };
        let line = text.lines().find_map(|l| l.strip_prefix("RELEASE_PUBLIC_KEY=")).expect("the script names the key");
        assert_eq!(line.trim(), RELEASE_PUBLIC_KEY);
        // it asks for the newest release only: an old tag is no reason to go without
        assert!(!text.contains("SHA-256 only"), "a release without a signature is refused");
    }

    #[test]
    fn a_good_signature_and_a_forged_list() {
        let sums = b"aaaa  qbnex_v2.3.0_lnx-setup\n";
        let (key, sig) = signed(1, "v2.3.0", sums);
        assert!(verify_with(&key, "v2.3.0", sums, &sig).is_ok());
        assert!(verify_with(&key, "v2.3.0", sums, &format!("{sig}\n")).is_ok(), "a line end after it");
        assert!(verify_with(&key, "v2.3.0", b"bbbb  qbnex_v2.3.0_lnx-setup\n", &sig).is_err(), "a changed list");
        assert!(verify_with(&key, "v2.4.0", sums, &sig).is_err(), "another release's tag");
        let (other, _) = signed(2, "v2.3.0", sums);
        assert!(verify_with(&other, "v2.3.0", sums, &sig).is_err(), "another key");
        assert!(verify_with(&key, "v2.3.0", sums, "not a signature").is_err());
        assert!(verify_with(&key, "v2.3.0", sums, &sig[..126]).is_err(), "too short");
        assert!(verify("v2.3.0", sums, &sig).is_err(), "a test key is not the release key");
    }

    #[test]
    fn hex_input() {
        assert_eq!(from_hex::<2>(" 0aFf\n"), Some([0x0a, 0xff]));
        assert_eq!(from_hex::<2>("0aF"), None);
        assert_eq!(from_hex::<2>("0aFg"), None);
        assert_eq!(from_hex::<1>("+1"), None, "a sign is no hex digit");
    }

    #[test]
    fn which_releases_must_be_signed() {
        assert!(must_be_signed(&v("2.3.0")));
        assert!(must_be_signed(&v("2.4.0-rc.1")));
        assert!(must_be_signed(&v("3.0.0")));
        assert!(!must_be_signed(&v("2.2.0")));
        assert!(!must_be_signed(&v("2.3.0-preview.1")), "came before signing began");
    }

    #[test]
    fn the_rule_for_a_checksum_list() {
        let sums = b"x  y\n";
        let (key, sig) = signed(3, "v2.3.0", sums);
        assert_eq!(check_sums_with(&key, &v("2.3.0"), "v2.3.0", "SHA256SUMS.txt", sums, Some(&sig)), Ok(true));
        assert_eq!(check_sums_with(&key, &v("2.2.0"), "v2.2.0", "SHA256SUMS.txt", sums, None), Ok(false), "an old release");
        let e = check_sums_with(&key, &v("2.3.1"), "v2.3.1", "SHA256SUMS.txt", sums, None).unwrap_err();
        assert!(e.contains("SHA256SUMS.txt.sig") && e.contains("cannot be trusted"), "{e}");
        let e = check_sums_with(&key, &v("2.2.0"), "v2.3.0", "SHA256SUMS.txt", b"changed", Some(&sig)).unwrap_err();
        assert!(e.contains("not signed by the QBNex release key"), "a bad signature fails even on an old release: {e}");
        assert!(unsigned_note(&v("2.2.0")).contains("SHA-256 only"));
    }
}
