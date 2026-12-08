//! Folding ranges: every block (IF, FOR, DO, WHILE, SELECT CASE, SUB,
//! FUNCTION, TYPE, ...) with one range per part (`IF` to `ELSE`, `ELSE` to
//! `END IF`), `' #region` ... `' #endregion`, and runs of comment lines.

use lsp_types as lt;
use qb_syntax::{Node, NodeKind, Role, TokenKind};

use crate::{Doc, Server};

fn range(start_line: u32, end_line: u32, kind: Option<lt::FoldingRangeKind>) -> lt::FoldingRange {
    lt::FoldingRange { start_line, end_line, kind, ..Default::default() }
}

/// Folds of the blocks under `node`. A part ends on the line before the next
/// middle or closing statement, so `ELSE` and `END IF` stay visible; an
/// unclosed block runs to its last line.
fn blocks(doc: &Doc, node: &Node, out: &mut Vec<lt::FoldingRange>) {
    let line = |off: usize| doc.position(off).line;
    for child in node.child_nodes() {
        if let NodeKind::Block(_) = child.kind {
            let stmts: Vec<&Node> = child.child_nodes().filter(|n| matches!(n.kind, NodeKind::Statement(_))).collect();
            let closed = stmts.last().is_some_and(|s| matches!(s.kind, NodeKind::Statement(Role::Close(..))));
            let block_end = line(child.range(&doc.parse.tokens).end);
            for (i, s) in stmts.iter().enumerate() {
                if closed && i + 1 == stmts.len() {
                    break;
                }
                let start = line(s.range(&doc.parse.tokens).start);
                let end = match stmts.get(i + 1) {
                    Some(next) => line(next.range(&doc.parse.tokens).start).saturating_sub(1),
                    None => block_end,
                };
                if end > start {
                    out.push(range(start, end, None));
                }
            }
        }
        blocks(doc, child, out);
    }
}

/// `' #region name` / `' #endregion` (any case, `REM` not included).
fn region_marker(comment: &str) -> Option<bool> {
    let body = comment.strip_prefix('\'')?.trim_start().to_ascii_lowercase();
    if body.starts_with("#region") {
        Some(true)
    } else if body.starts_with("#endregion") {
        Some(false)
    } else {
        None
    }
}

impl Server {
    pub fn folding_ranges(&self, uri: &str) -> Vec<lt::FoldingRange> {
        let Some(doc) = self.load(uri) else { return vec![] };
        let mut out = Vec::new();
        blocks(&doc, &doc.parse.root, &mut out);
        // Comment lines (a comment that is alone on its line) and regions.
        let mut open_regions: Vec<u32> = Vec::new();
        let mut run: Option<(u32, u32)> = None;
        let mut last_code_line: Option<u32> = None;
        let flush = |run: &mut Option<(u32, u32)>, out: &mut Vec<lt::FoldingRange>| {
            if let Some((a, b)) = run.take()
                && b > a
            {
                out.push(range(a, b, Some(lt::FoldingRangeKind::Comment)));
            }
        };
        for t in &doc.parse.tokens {
            if t.kind.is_trivia() && t.kind != TokenKind::Comment {
                continue;
            }
            let line = doc.position(t.start as usize).line;
            if t.kind != TokenKind::Comment {
                if t.kind != TokenKind::Newline {
                    last_code_line = Some(line);
                }
                continue;
            }
            if last_code_line == Some(line) {
                continue; // a comment after code
            }
            match region_marker(t.text(&doc.parse.text)) {
                Some(true) => {
                    flush(&mut run, &mut out);
                    open_regions.push(line);
                    continue;
                }
                Some(false) => {
                    flush(&mut run, &mut out);
                    if let Some(start) = open_regions.pop()
                        && line > start
                    {
                        out.push(range(start, line, Some(lt::FoldingRangeKind::Region)));
                    }
                    continue;
                }
                None => {}
            }
            run = match run {
                Some((a, b)) if b + 1 == line => Some((a, line)),
                _ => {
                    flush(&mut run, &mut out);
                    Some((line, line))
                }
            };
        }
        flush(&mut run, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    fn folds(text: &str) -> Vec<(u32, u32, Option<lt::FoldingRangeKind>)> {
        let mut s = Server::new();
        let uri = "file:///t/f.bas".to_string();
        s.docs.insert(uri.clone(), Rc::new(Doc::new(uri.clone(), text)));
        let mut v: Vec<_> = s.folding_ranges(&uri).into_iter().map(|f| (f.start_line, f.end_line, f.kind)).collect();
        v.sort_by_key(|f| (f.0, f.1));
        v
    }

    #[test]
    fn folds_each_part_of_a_block() {
        let src = "IF a THEN\n  PRINT 1\nELSE\n  PRINT 2\nEND IF\nFOR i = 1 TO 3\n  PRINT i\nNEXT\n";
        assert_eq!(folds(src), vec![(0, 1, None), (2, 3, None), (5, 6, None)]);
    }

    #[test]
    fn folds_nested_blocks_and_procedures() {
        let src = "SUB s\n  DO\n    x = x + 1\n  LOOP\nEND SUB\n";
        assert_eq!(folds(src), vec![(0, 3, None), (1, 2, None)]);
    }

    #[test]
    fn single_line_if_does_not_fold() {
        assert_eq!(folds("IF a THEN PRINT 1\nPRINT 2\n"), vec![]);
    }

    #[test]
    fn regions_and_comment_runs() {
        let src = "' one\n' two\nPRINT 1 ' trailing\n' #Region setup\nx = 1\n' #endregion\n";
        assert_eq!(
            folds(src),
            vec![(0, 1, Some(lt::FoldingRangeKind::Comment)), (3, 5, Some(lt::FoldingRangeKind::Region))]
        );
    }
}
