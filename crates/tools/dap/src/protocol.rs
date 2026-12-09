//! DAP base protocol: `Content-Length: n\r\n\r\n<json>` messages.

use std::io::{self, BufRead, Write};

use serde_json::Value;

pub use qb_syntax::framing::{MAX_MESSAGE, read_frame};

/// Reads one message; `Ok(None)` at end of input.
pub fn read_message(r: &mut impl BufRead) -> io::Result<Option<Value>> {
    match read_frame(r)? {
        Some(body) => serde_json::from_slice(&body).map(Some).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        None => Ok(None),
    }
}

/// Writes one message.
pub fn write_message(w: &mut impl Write, msg: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(msg)?;
    write!(w, "Content-Length: {}\r\n\r\n", body.len())?;
    w.write_all(&body)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut buf = Vec::new();
        write_message(&mut buf, &serde_json::json!({"a": 1})).unwrap();
        write_message(&mut buf, &serde_json::json!({"b": "é"})).unwrap();
        let mut r = io::BufReader::new(&buf[..]);
        assert_eq!(read_message(&mut r).unwrap().unwrap()["a"], 1);
        assert_eq!(read_message(&mut r).unwrap().unwrap()["b"], "é");
        assert!(read_message(&mut r).unwrap().is_none());
    }

    /// An absurd Content-Length is an error, not a huge allocation.
    #[test]
    fn huge_content_length_is_rejected() {
        let mut r = io::BufReader::new(&b"Content-Length: 1000000000000\r\n\r\n{}"[..]);
        let e = read_message(&mut r).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
    }

    /// A Content-Length that is not a number is broken framing: an error, as in
    /// the language server. Ignoring it read the body as header lines, and every
    /// later message was lost in them.
    #[test]
    fn bad_content_length_is_an_error() {
        let mut buf = b"Content-Length: abc\r\n\r\n{}".to_vec();
        write_message(&mut buf, &serde_json::json!({"a": 3})).unwrap();
        let mut r = io::BufReader::new(&buf[..]);
        assert_eq!(read_frame(&mut r).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }

    /// A body that is not JSON is still one whole frame: the next message is
    /// read normally after it.
    #[test]
    fn bad_body_keeps_the_framing() {
        let mut buf = b"Content-Length: 5\r\n\r\n{nope".to_vec();
        write_message(&mut buf, &serde_json::json!({"a": 2})).unwrap();
        let mut r = io::BufReader::new(&buf[..]);
        let body = read_frame(&mut r).unwrap().unwrap();
        assert!(serde_json::from_slice::<Value>(&body).is_err());
        assert_eq!(read_message(&mut r).unwrap().unwrap()["a"], 2);
        assert!(read_frame(&mut r).unwrap().is_none());
    }
}
