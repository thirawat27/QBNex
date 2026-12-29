//! What `WIDTH [columns][, rows]` does on a page of a legacy `SCREEN` mode: the
//! decision only, `Display::width` carries it out.

/// The page `WIDTH` is used on.
pub(super) struct Page {
    /// `SCREEN` mode: 0, 1, 2, 7 to 13
    pub mode: i32,
    /// in characters in mode 0, in pixels in the others
    pub width: i32,
    pub height: i32,
    /// builtin font (8, 9, 14 to 17) or `_LOADFONT` handle, and its height
    pub font: i32,
    pub font_height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plan {
    /// the page has this layout already
    Keep,
    /// the same mode again with another font; `window` keeps the `WINDOW` scaling
    Revert { font: i32, window: bool },
    /// `SCREEN 0` with a new layout; what is `None` stays as the last one had it
    Text { columns: Option<i32>, rows: Option<i32>, font: Option<i32> },
    /// error 5
    Illegal,
}

/// Width in pixels of a character of every graphics mode.
const CELL_WIDTH: i32 = 8;

/// The font of a text page: its height fits the rows into 400 lines (350 for 43 rows),
/// and one more is the double width font of 40 columns.
fn text_font(rows: i32, columns: i32) -> i32 {
    let height = match rows {
        ..=42 => 16,
        43..=49 => 14,
        _ => 8,
    };
    height + i32::from(columns <= 40)
}

/// The font of modes 9 to 12 that gives a page `height` pixels high `rows` rows.
fn graphics_font(mode: i32, height: i32, rows: i32) -> Option<i32> {
    let tall = if mode <= 10 { 14 } else { 16 };
    if mode <= 10 && rows == 43 && height == 350 {
        return Some(8); // 43 rows of 8 leave 6 of the 350 lines over
    }
    [tall, 8].into_iter().find(|&font| rows.checked_mul(font) == Some(height))
}

/// The plan for the columns and rows given (`None`: left out). One of them is given.
pub(super) fn plan(page: &Page, columns: Option<i32>, rows: Option<i32>) -> Plan {
    if columns.is_some_and(|c| c <= 0) || rows.is_some_and(|r| r <= 0) {
        return Plan::Illegal;
    }
    let revert = |font, window| if page.font == font { Plan::Keep } else { Plan::Revert { font, window } };
    if page.mode == 0 {
        let (c, r) = (columns.unwrap_or(page.width), rows.unwrap_or(page.height));
        let font = text_font(r, c);
        if (font, c, r) == (page.font, page.width, page.height) {
            return Plan::Keep;
        }
        return Plan::Text { columns: Some(c), rows: Some(r), font: Some(font) };
    }
    // a product that does not fit is no page's size
    let is_page_width = columns.is_none_or(|c| c.checked_mul(CELL_WIDTH) == Some(page.width));
    if is_page_width {
        match page.mode {
            1..=8 | 13 if rows.is_none_or(|r| r.checked_mul(8) == Some(page.height)) => return revert(8, false),
            9..=12 => {
                let font = match rows {
                    Some(r) => graphics_font(page.mode, page.height, r),
                    None if page.font_height <= 8 => Some(8),
                    None => Some(if page.mode <= 10 { 14 } else { 16 }),
                };
                if let Some(font) = font {
                    return revert(font, true);
                }
            }
            _ => {}
        }
    }
    // the layouts of SCREEN 0
    if columns.is_some_and(|c| c != 40 && c != 80) || rows.is_some_and(|r| ![25, 43, 50].contains(&r)) {
        return Plan::Illegal;
    }
    let font = match (columns, rows) {
        (Some(c), Some(r)) => Some(text_font(r, c)),
        _ => None,
    };
    Plan::Text { columns, rows, font }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(mode: i32, width: i32, height: i32, font: i32) -> Page {
        Page { mode, width, height, font, font_height: font & !1 }
    }

    #[test]
    fn text_pages_change_their_font_with_the_layout() {
        let p = page(0, 80, 25, 16);
        assert_eq!(plan(&p, Some(80), None), Plan::Keep);
        assert_eq!(plan(&p, None, Some(25)), Plan::Keep);
        let text = |c, r, f| Plan::Text { columns: Some(c), rows: Some(r), font: Some(f) };
        assert_eq!(plan(&p, Some(40), None), text(40, 25, 17));
        assert_eq!(plan(&p, None, Some(43)), text(80, 43, 14));
        assert_eq!(plan(&p, Some(40), Some(50)), text(40, 50, 9));
    }

    #[test]
    fn graphics_pages_keep_their_mode_when_a_font_gives_the_rows() {
        let ega = page(9, 640, 350, 14);
        assert_eq!(plan(&ega, Some(80), Some(25)), Plan::Keep);
        assert_eq!(plan(&ega, None, Some(43)), Plan::Revert { font: 8, window: true });
        let vga = page(12, 640, 480, 16);
        assert_eq!(plan(&vga, Some(80), Some(60)), Plan::Revert { font: 8, window: true });
        assert_eq!(plan(&vga, Some(80), None), Plan::Keep);
        assert_eq!(plan(&page(13, 320, 200, 8), Some(40), Some(25)), Plan::Keep);
    }

    #[test]
    fn other_layouts_go_to_screen_0_or_are_illegal() {
        let vga = page(12, 640, 480, 16);
        assert_eq!(plan(&vga, Some(40), None), Plan::Text { columns: Some(40), rows: None, font: None });
        assert_eq!(plan(&vga, Some(80), Some(43)), Plan::Text { columns: Some(80), rows: Some(43), font: Some(14) });
        assert_eq!(plan(&vga, Some(81), None), Plan::Illegal);
        assert_eq!(plan(&vga, Some(0), Some(25)), Plan::Illegal);
        assert_eq!(plan(&vga, None, Some(-1)), Plan::Illegal);
    }

    /// 536,870,992 * 8 is 640 in 32 bits: it was taken for 80 columns.
    #[test]
    fn a_width_whose_pixels_do_not_fit_is_illegal() {
        assert_eq!(plan(&page(12, 640, 480, 16), Some((1 << 29) + 80), None), Plan::Illegal);
        assert_eq!(plan(&page(2, 640, 200, 8), None, Some((1 << 29) + 25)), Plan::Illegal);
    }
}
