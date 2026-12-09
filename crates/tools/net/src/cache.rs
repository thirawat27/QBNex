//! The answer of the last update check, as `qb-update` keeps it in
//! `<install>/target/update-check.txt` and qbit in `<store>/.cache/qbit-update.txt`:
//!
//! ```text
//! checked=<stamp>      when the check ran (each tool says in which clock)
//! installed=2.0.1      the version this answer was worked out for
//! newest=2.1.0         the newest release; empty when none is known
//! update=1             1 when newest is newer than installed
//! url=https://...      the release page
//! ```

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cache {
    pub checked: String,
    pub installed: String,
    pub newest: String,
    pub update: bool,
    pub url: String,
}

impl Cache {
    pub fn parse(text: &str) -> Cache {
        let mut c = Cache::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim().to_string();
            match k.trim() {
                "checked" => c.checked = v,
                "installed" => c.installed = v,
                "newest" => c.newest = v,
                "update" => c.update = v == "1",
                "url" => c.url = v,
                _ => {}
            }
        }
        c
    }

    pub fn render(&self) -> String {
        // one line per field: nothing in a value can start another line
        let one = |s: &str| s.replace(['\r', '\n'], " ");
        format!(
            "checked={}\ninstalled={}\nnewest={}\nupdate={}\nurl={}\n",
            one(&self.checked),
            one(&self.installed),
            one(&self.newest),
            u8::from(self.update),
            one(&self.url)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let c = Cache { checked: "12345".into(), installed: "2.0.1".into(), newest: "2.1.0".into(), update: true, url: "https://x/y".into() };
        assert_eq!(Cache::parse(&c.render()), c);
        assert!(c.render().starts_with("checked=12345\n"));
    }

    #[test]
    fn unknown_lines_are_harmless() {
        let c = Cache::parse("garbage\nfuture=1\nnewest=2.2.0\n");
        assert_eq!(c.newest, "2.2.0");
        assert!(!c.update);
        assert_eq!(c.checked, "");
    }

    #[test]
    fn a_value_cannot_start_another_line() {
        let c = Cache { url: "a\nupdate=1".into(), ..Cache::default() };
        assert!(!Cache::parse(&c.render()).update);
    }
}
