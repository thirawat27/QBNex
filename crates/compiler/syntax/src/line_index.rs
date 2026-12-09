//! Byte offset <-> (line, UTF-16 column) conversion, as used by LSP.

/// Line start offsets of a text.
#[derive(Clone, Debug)]
pub struct LineIndex {
    starts: Vec<usize>,
    /// For every non-ASCII character: the offset after it, and by how much the
    /// bytes up to there outnumber their UTF-16 units. A column is then found
    /// without reading its line again: a long line with many diagnostics took
    /// time with the square of its length.
    wide: Vec<(usize, usize)>,
}

impl LineIndex {
    /// Lines end at `\n`, `\r\n` or a lone `\r`.
    pub fn new(text: &str) -> Self {
        let b = text.as_bytes();
        let mut starts = vec![0];
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'\n' => starts.push(i + 1),
                b'\r' if b.get(i + 1) != Some(&b'\n') => starts.push(i + 1),
                _ => {}
            }
            i += 1;
        }
        let mut wide = Vec::new();
        let mut extra = 0;
        for (i, ch) in text.char_indices().filter(|(_, c)| !c.is_ascii()) {
            extra += ch.len_utf8() - ch.len_utf16();
            wide.push((i + ch.len_utf8(), extra));
        }
        LineIndex { starts, wide }
    }

    /// Bytes minus UTF-16 units before `offset` (a character boundary).
    fn extra_before(&self, offset: usize) -> usize {
        match self.wide.partition_point(|&(end, _)| end <= offset) {
            0 => 0,
            n => self.wide[n - 1].1,
        }
    }

    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// Zero-based (line, UTF-16 column) of a byte offset (clamped to the text).
    pub fn position(&self, text: &str, offset: usize) -> (u32, u32) {
        let mut offset = offset.min(text.len());
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }
        let line = self.starts.partition_point(|&s| s <= offset) - 1;
        let start = self.starts[line];
        let col = offset - start - (self.extra_before(offset) - self.extra_before(start));
        (line as u32, col as u32)
    }

    /// Byte offset of a zero-based (line, UTF-16 column); clamped to the line.
    pub fn offset(&self, text: &str, line: u32, col: u32) -> usize {
        let Some(&start) = self.starts.get(line as usize) else { return text.len() };
        let end = self.starts.get(line as usize + 1).copied().unwrap_or(text.len());
        let mut units = 0u32;
        for (i, ch) in text[start..end].char_indices() {
            if units >= col || ch == '\r' || ch == '\n' {
                return start + i;
            }
            units += ch.len_utf16() as u32;
        }
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let t = "ab\r\nc€d\re";
        let li = LineIndex::new(t);
        assert_eq!(li.line_count(), 3);
        assert_eq!(li.position(t, 5), (1, 1));
        assert_eq!(li.position(t, 8), (1, 2));
        assert_eq!(li.offset(t, 1, 2), 8);
        assert_eq!(li.offset(t, 2, 0), t.len() - 1);
        assert_eq!(li.offset(t, 0, 99), 2);
    }

    #[test]
    fn columns_match_a_count_of_the_line() {
        let t = "a😀ก b\r\nไทย = \"é€\"\n\nx😀\ry";
        let li = LineIndex::new(t);
        let (mut line, mut col) = (0, 0);
        let mut chars = t.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            assert_eq!(li.position(t, i), (line, col), "at {i}");
            if c == '\n' || (c == '\r' && chars.peek().is_none_or(|n| n.1 != '\n')) {
                (line, col) = (line + 1, 0);
            } else {
                col += c.len_utf16() as u32;
            }
        }
        assert_eq!(li.position(t, t.len()), (line, col));
    }

    /// Every position of one long line, as for its diagnostics.
    #[test]
    fn many_positions_on_a_long_line() {
        let t = "é\x01".repeat(200_000);
        let li = LineIndex::new(&t);
        for k in 0..200_000u32 {
            assert_eq!(li.position(&t, k as usize * 3), (0, k * 2));
        }
    }
}
