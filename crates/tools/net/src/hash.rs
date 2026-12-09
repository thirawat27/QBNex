//! SHA-256 as lower-case hex, a copy that hashes what passes through it, and the
//! `sha256sum` lists releases carry.

use std::collections::HashMap;
use std::io::{Read, Write};

use sha2::{Digest, Sha256};

/// The size of one read while copying a download.
const COPY_BUFFER: usize = 64 * 1024;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

/// 64 hex digits (either case).
pub fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Copies `reader` into `out`, at most `limit` bytes; returns (SHA-256 hex, bytes).
/// `progress` gets the bytes copied so far.
pub fn copy_hashed(reader: &mut dyn Read, out: &mut dyn Write, limit: u64, progress: &mut dyn FnMut(u64)) -> Result<(String, u64), String> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; COPY_BUFFER];
    let mut done = 0u64;
    progress(0);
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("the download broke off: {e}"))?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > limit {
            return Err(format!("the download is larger than the {limit} bytes expected"));
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| format!("cannot write the download: {e}"))?;
        progress(done);
    }
    Ok((hex(&hasher.finalize()), done))
}

/// `sha256sum` output: `<64 hex digits>  <name>` (`*` before the name marks binary mode).
/// Digits come back in lower case.
pub fn parse_sums(text: &str) -> HashMap<String, String> {
    let mut sums = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((hash, name)) = line.split_once(char::is_whitespace) else { continue };
        let name = name.trim_start().trim_start_matches('*');
        if is_sha256(hash) && !name.is_empty() {
            sums.insert(name.to_string(), hash.to_ascii_lowercase());
        }
    }
    sums
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_of_a_known_string() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(is_sha256(&"A".repeat(64)) && !is_sha256("abc") && !is_sha256(&"g".repeat(64)));
    }

    #[test]
    fn a_copy_stops_at_the_limit() {
        let mut out = Vec::new();
        assert!(copy_hashed(&mut &b"abcdef"[..], &mut out, 3, &mut |_| {}).unwrap_err().contains("larger"));
        let mut out = Vec::new();
        let (sum, n) = copy_hashed(&mut &b"abc"[..], &mut out, 3, &mut |_| {}).unwrap();
        assert_eq!((sum.as_str(), n), ("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", 3));
        assert_eq!(out, b"abc");
    }

    #[test]
    fn reads_sha256sum_output() {
        let h1 = "a".repeat(64);
        let h2 = "B".repeat(64);
        let text = format!("{h1}  qbnex_v2.0.1_lnx-setup\n{h2} *qbit-1.0.0-linux-x64.zip\n\nshort  x\n{h1}\n");
        let sums = parse_sums(&text);
        assert_eq!(sums.len(), 2);
        assert_eq!(sums["qbnex_v2.0.1_lnx-setup"], h1);
        assert_eq!(sums["qbit-1.0.0-linux-x64.zip"], "b".repeat(64), "digits are lower-cased");
    }
}
