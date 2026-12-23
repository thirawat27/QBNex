//! Folding ranges: blocks and their branches, `$IF` branches, runs of comments and of
//! `$INCLUDE` lines, `'#region` ... `'#endregion`, and statements on several lines.

use lsp_types as lt;
use qb_syntax::{BlockKind, Node, NodeKind, Role, TokenKind};

use crate::{Doc, Server};

/// Lines of a file (0-based) that fold into the first of them.
type Fold = (u32, u32, Option<lt::FoldingRangeKind>);

/// The first and last line of a node, blank ones around it left out.
fn lines(doc: &Doc, node: &Node) -> Option<(u32, u32)> {
    let of = |i: &u32| Some(doc.parse.tokens[*i as usize]).filter(|t| !t.kind.is_trivia());
    let tokens = node.token_indices();
    let first = tokens.iter().find_map(of)?;
    let last = tokens.iter().rev().find_map(of)?;
    Some((doc.position(first.start as usize).line, doc.position(last.start as usize).line))
}

fn blocks(doc: &Doc, node: &Node, out: &mut Vec<Fold>) {
    for child in node.child_nodes() {
        match child.kind {
            NodeKind::Block(kind) => {
                if let Some((first, last)) = lines(doc, child) {
                    let role = |n: &&Node, close: bool| match n.kind {
                        NodeKind::Statement(Role::Close(..)) => close,
                        NodeKind::Statement(Role::Middle(_)) => !close,
                        _ => false,
                    };
                    // the line that closes the block stays in view
                    let closed = child.child_nodes().any(|n| role(&n, true));
                    let end = if closed { last.saturating_sub(1) } else { last };
                    let middles: Vec<u32> = child.child_nodes().filter(|n| role(n, false)).filter_map(|n| lines(doc, n)).map(|l| l.0).collect();
                    // `IF` folds to its `ELSE`; `SELECT CASE` as a whole
                    let head = middles.first().filter(|_| matches!(kind, BlockKind::If | BlockKind::Try)).map_or(end, |m| m.saturating_sub(1));
                    out.push((first, head, None));
                    for (i, &m) in middles.iter().enumerate() {
                        out.push((m, middles.get(i + 1).map_or(end, |n| n.saturating_sub(1)), None));
                    }
                }
                blocks(doc, child, out);
            }
            NodeKind::Statement(Role::Plain) => out.extend(lines(doc, child).map(|(a, b)| (a, b, None))),
            NodeKind::Statement(_) => {}
            NodeKind::Body | NodeKind::Root => blocks(doc, child, out),
        }
    }
}

/// What the text of a line that is a comment or a metacommand opens or closes.
fn lines_of_their_own(doc: &Doc, out: &mut Vec<Fold>) {
    let mut run: Option<(u32, u32, TokenKind)> = None;
    let mut regions = Vec::new();
    let mut conditionals = Vec::new();
    let mut fresh = true;
    let mut end_run = |run: &mut Option<(u32, u32, TokenKind)>| {
        if let Some((a, b, kind)) = run.take() {
            let kind = if kind == TokenKind::Comment { lt::FoldingRangeKind::Comment } else { lt::FoldingRangeKind::Imports };
            out.push((a, b, Some(kind)));
        }
    };
    let mut others: Vec<Fold> = Vec::new();
    for t in &doc.parse.tokens {
        match t.kind {
            TokenKind::Newline => {
                fresh = true;
                continue;
            }
            TokenKind::Whitespace => continue,
            _ => {}
        }
        let starts_line = std::mem::replace(&mut fresh, false);
        if !starts_line {
            continue;
        }
        let line = doc.position(t.start as usize).line;
        let text = t.text(&doc.parse.text);
        let word = |s: &str| s.trim_start_matches('\'').trim_start().to_ascii_lowercase();
        let marker = if t.kind == TokenKind::Comment { word(text) } else { String::new() };
        if marker.starts_with("#region") {
            regions.push(line);
        } else if marker.starts_with("#endregion") {
            others.extend(regions.pop().map(|a| (a, line, Some(lt::FoldingRangeKind::Region))));
        }
        let own = !marker.starts_with("#region") && !marker.starts_with("#endregion");
        if own && t.kind.is_comment() {
            run = match run.take() {
                Some((a, b, kind)) if b + 1 == line && kind == t.kind => Some((a, line, kind)),
                mut old => {
                    end_run(&mut old);
                    Some((line, line, t.kind))
                }
            };
            continue;
        }
        end_run(&mut run);
        if t.kind == TokenKind::Metacommand {
            let text = text.to_ascii_uppercase();
            let is = |w: &str| text.strip_prefix(w).is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_alphanumeric()));
            if is("$IF") {
                conditionals.push(line);
            } else if is("$ELSE") || is("$ELSEIF") {
                others.extend(conditionals.pop().map(|a| (a, line.saturating_sub(1), None)));
                conditionals.push(line);
            } else if is("$END IF") || is("$ENDIF") {
                others.extend(conditionals.pop().map(|a| (a, line.saturating_sub(1), None)));
            }
        }
    }
    end_run(&mut run);
    out.append(&mut others);
}

impl Server {
    pub fn folding(&self, uri: &str) -> Vec<lt::FoldingRange> {
        let Some(doc) = self.load(uri) else { return vec![] };
        let mut folds = Vec::new();
        blocks(&doc, &doc.parse.root, &mut folds);
        lines_of_their_own(&doc, &mut folds);
        folds.retain(|(a, b, _)| b > a);
        // the outer one first, and one for each line
        folds.sort_by_key(|(a, b, _)| (*a, std::cmp::Reverse(*b)));
        folds.dedup_by_key(|f| f.0);
        folds
            .into_iter()
            .map(|(start_line, end_line, kind)| lt::FoldingRange { start_line, end_line, kind, ..Default::default() })
            .collect()
    }
}
