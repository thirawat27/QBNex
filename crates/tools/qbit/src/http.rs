//! Network access behind a small trait, so the registry, its bot and `qbit self update`
//! can be tested with fake answers and in-memory zips.

use std::collections::HashMap;
use std::io::Write;
use std::time::Duration;

use crate::net;

pub trait Http {
    /// GET a text answer; `None` when the server says it does not exist (404).
    fn text(&self, url: &str) -> Result<Option<String>, String>;
    /// GET `url` into `out`, refusing more than `limit` bytes; returns (SHA-256, bytes).
    fn download(&self, url: &str, out: &mut dyn Write, limit: u64, progress: &mut dyn FnMut(u64)) -> Result<(String, u64), String>;
}

/// The real network: HTTPS only. Requests to api.github.com carry the API headers, and
/// `GITHUB_TOKEN` when it is set (only there: downloads never carry it).
pub struct Web;

/// The longest a registry file or a release list may take to arrive.
const TEXT_TIMEOUT: Duration = Duration::from_secs(60);

impl Http for Web {
    fn text(&self, url: &str) -> Result<Option<String>, String> {
        net::get_text(url, TEXT_TIMEOUT)
    }
    fn download(&self, url: &str, out: &mut dyn Write, limit: u64, progress: &mut dyn FnMut(u64)) -> Result<(String, u64), String> {
        net::download(url, out, limit, progress)
    }
}

/// Answers from memory: url -> bytes. Anything else is a 404.
#[derive(Default)]
pub struct Fake {
    pub files: HashMap<String, Vec<u8>>,
}

impl Fake {
    pub fn put(&mut self, url: &str, bytes: impl Into<Vec<u8>>) {
        self.files.insert(url.to_string(), bytes.into());
    }
}

impl Http for Fake {
    fn text(&self, url: &str) -> Result<Option<String>, String> {
        net::check_url(url)?;
        Ok(self.files.get(url).map(|b| String::from_utf8_lossy(b).into_owned()))
    }
    fn download(&self, url: &str, out: &mut dyn Write, limit: u64, progress: &mut dyn FnMut(u64)) -> Result<(String, u64), String> {
        net::check_url(url)?;
        let data = self.files.get(url).ok_or(format!("{url} was not found (HTTP 404)"))?;
        net::copy_hashed(&mut &data[..], out, limit, progress)
    }
}
