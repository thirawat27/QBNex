//! `Content-Length: n\r\n\r\n<body>` framing, the base protocol shared by the
//! language server and the debug adapter.

use std::io::{self, BufRead, Read};

/// Largest message body accepted (requests are small JSON objects, a whole
/// source file at most).
pub const MAX_MESSAGE: usize = 64 * 1024 * 1024;

/// Longest header line accepted: a peer that never sends a line end must not make
/// the reader hold everything it sends.
const MAX_HEADER_LINE: u64 = 4096;

/// Reads the body of one message without parsing it; `Ok(None)` at end of
/// input. An error here means the framing itself is broken (the next message
/// cannot be found); a body that is not JSON is the caller's to report.
pub fn read_frame(r: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let invalid = |m: String| io::Error::new(io::ErrorKind::InvalidData, m);
    let mut len: Option<usize> = None;
    loop {
        let mut line = String::new();
        if r.by_ref().take(MAX_HEADER_LINE).read_line(&mut line)? == 0 {
            return Ok(None);
        }
        if !line.ends_with('\n') && line.len() as u64 == MAX_HEADER_LINE {
            return Err(invalid(format!("header line longer than {MAX_HEADER_LINE} bytes")));
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            if len.is_some() {
                break;
            }
            continue;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("Content-Length")
        {
            let v = v.trim();
            len = Some(v.parse().map_err(|_| invalid(format!("bad Content-Length `{v}`")))?);
        }
    }
    let len = len.unwrap_or(0);
    // A client-supplied length is not trusted with an allocation.
    if len > MAX_MESSAGE {
        return Err(invalid(format!("message of {len} bytes is too large")));
    }
    let mut buf = vec![0; len];
    r.read_exact(&mut buf)?;
    Ok(Some(buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_message() {
        let mut r = io::Cursor::new(b"Content-Length: 2\r\n\r\n{}".to_vec());
        assert_eq!(read_frame(&mut r).unwrap(), Some(b"{}".to_vec()));
        assert_eq!(read_frame(&mut r).unwrap(), None);
    }

    #[test]
    fn a_header_without_a_line_end_is_refused() {
        let mut r = io::Cursor::new(vec![b'x'; 10_000]);
        assert!(read_frame(&mut r).is_err());
    }
}
