//! Đổi cỡ mà giữ nguyên dòng trên cùng, cho khớp với ConPTY đi kèm.
//!
//! ConPTY đời mới không vẽ lại màn hình sau khi đổi cỡ: nó tin terminal ngắt
//! dòng lại đúng như nó, tức dòng trên cùng đứng yên (kiểu Windows Terminal).
//! Thư viện lưới chữ lại đẩy dòng trên vào lịch sử dù bên dưới còn trống, nên
//! con trỏ hai bên lệch nhau và chữ mới đè lên chữ cũ.
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Hyperlink;
use alacritty_terminal::term::{Term, TermMode};

const TAG: &str = "tn-top:";

pub fn resize_keeping_top<T: EventListener, S: Dimensions + Copy>(term: &mut Term<T>, size: S) {
    // Màn hình phụ không ngắt dòng lại, còn đang cuộn xem lịch sử thì để yên.
    if term.mode().contains(TermMode::ALT_SCREEN) || term.grid().display_offset() != 0 {
        term.resize(size);
        return;
    }
    let corner = Point::new(Line(0), Column(0));
    let old = term.grid()[corner].hyperlink();
    term.grid_mut()[corner].set_hyperlink(Some(Hyperlink::new(Some(TAG), TAG.to_string())));
    term.resize(size);

    let Some(tagged) = find(term) else { return };
    term.grid_mut()[tagged].set_hyperlink(old);
    let rows = term.screen_lines();
    let cursor = term.grid().cursor.point.line.0;
    if tagged.line.0 < 0 {
        // Bị đẩy vào lịch sử: kéo xuống lại, trong phạm vi còn dòng trống dưới con trỏ.
        let blank = (cursor + 1..rows as i32).rev().take_while(|&l| term.grid()[Line(l)].is_clear()).count();
        let back = (-tagged.line.0 as usize).min(blank);
        if back > 0 {
            term.resize(Taller(size, back));
            term.resize(size);
        }
    } else if tagged.line.0 > 0 {
        // Nở ngang kéo dòng từ lịch sử xuống: trả lại.
        let up = tagged.line.0.min(cursor);
        if up > 0 {
            let grid = term.grid_mut();
            grid.scroll_up(&(Line(0)..Line(rows as i32)), up as usize);
            grid.cursor.point.line -= up;
        }
    }
}

fn find<T>(term: &Term<T>) -> Option<Point> {
    let (top, bottom) = (term.topmost_line().0, term.bottommost_line().0);
    (top..=bottom)
        .rev()
        .flat_map(|l| (0..term.columns()).map(move |c| Point::new(Line(l), Column(c))))
        .find(|&p| term.grid()[p].hyperlink().is_some_and(|h| h.uri() == TAG))
}

#[derive(Clone, Copy)]
struct Taller<S>(S, usize);

impl<S: Dimensions> Dimensions for Taller<S> {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }
    fn screen_lines(&self) -> usize {
        self.0.screen_lines() + self.1
    }
    fn columns(&self) -> usize {
        self.0.columns()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use crate::pane::Size;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;

    fn size(cols: usize, rows: usize) -> Size {
        Size { cols, rows, cell_width: 9, cell_height: 20 }
    }

    fn term(cols: usize, rows: usize, text: &str) -> Term<VoidListener> {
        let mut term = Term::new(Config::default(), &size(cols, rows), VoidListener);
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new().advance(&mut term, text.as_bytes());
        term
    }

    fn line(term: &Term<VoidListener>, l: i32) -> String {
        (0..term.columns()).map(|c| term.grid()[Line(l)][Column(c)].c).collect::<String>().trim_end().to_string()
    }

    #[test]
    fn narrowing_keeps_the_top_line_when_there_is_room() {
        let mut t = term(20, 8, "title\r\n\r\nabcdefghijklmno\r\nend>");
        resize_keeping_top(&mut t, size(10, 8));
        assert_eq!(line(&t, 0), "title");
        assert_eq!(line(&t, 2), "abcdefghij");
        assert_eq!(line(&t, 3), "klmno");
        assert_eq!(t.grid().cursor.point, Point::new(Line(4), Column(4)));
        assert!(t.grid()[Point::new(Line(0), Column(0))].hyperlink().is_none());

        resize_keeping_top(&mut t, size(20, 8));
        assert_eq!(line(&t, 0), "title");
        assert_eq!(line(&t, 2), "abcdefghijklmno");
        assert_eq!(t.grid().cursor.point, Point::new(Line(3), Column(4)));
    }

    #[test]
    fn a_full_screen_still_scrolls_to_keep_the_cursor_visible() {
        let mut t = term(20, 3, "abcdefghijklmno\r\ntwo\r\nend>");
        resize_keeping_top(&mut t, size(10, 3));
        assert_eq!((line(&t, 0), line(&t, 2)), ("klmno".into(), "end>".into()));
        assert_eq!(t.grid().cursor.point.line, Line(2));
    }

    #[test]
    fn widening_does_not_pull_history_back_into_view() {
        let mut t = term(10, 3, "abcdefghijklmno\r\n1\r\n2\r\nend>");
        let top = line(&t, 0);
        resize_keeping_top(&mut t, size(30, 3));
        assert_eq!(line(&t, 0), top);
    }
}
