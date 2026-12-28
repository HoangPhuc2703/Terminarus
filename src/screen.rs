//! Lấy chữ thuần từ lưới của một ô.
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::Term;

/// `lines` dòng cuối, kể cả lịch sử cuộn. Dòng bị gập được nối lại.
pub fn text<T>(term: &Term<T>, lines: usize) -> String {
    let grid = term.grid();
    let bottom = term.bottommost_line().0;
    // Bỏ các dòng trống dưới cùng trước khi đếm.
    let blank = |l: i32| (0..term.columns()).all(|c| matches!(grid[Line(l)][Column(c)].c, ' ' | '\t'));
    let top = term.topmost_line().0;
    let Some(last) = (top..=bottom).rev().find(|&l| !blank(l)) else { return String::new() };
    let first = top.max(last.saturating_sub(lines.min(i32::MAX as usize) as i32 - 1));
    range(term, first, last)
}

/// Chữ từ dòng `first` tới hết dòng `last`.
pub fn range<T>(term: &Term<T>, first: i32, last: i32) -> String {
    let grid = term.grid();
    let mut out = String::new();
    for l in first..=last {
        let row = &grid[Line(l)];
        for c in 0..term.columns() {
            let cell = &row[Column(c)];
            if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            out.push(if cell.c == '\t' { ' ' } else { cell.c });
            out.extend(cell.zerowidth().into_iter().flatten().filter(|&&z| !crate::prompt::is_marker(z)));
        }
        if !row[term.last_column()].flags.contains(Flags::WRAPLINE) {
            out.truncate(out.trim_end_matches(' ').len());
            out.push('\n');
        }
    }
    out.truncate(out.trim_end_matches('\n').len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::test::TermSize;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;

    #[test]
    fn reads_history_and_joins_wrapped_lines() {
        let mut term = Term::new(Config::default(), &TermSize::new(8, 3), VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, "một\r\n\r\n0123456789\r\nviệt 漢\r\nz\r\n".as_bytes());
        assert_eq!(text(&term, 100), "một\n\n0123456789\nviệt 漢\nz");
        assert_eq!(text(&term, 2), "việt 漢\nz");
    }
}
