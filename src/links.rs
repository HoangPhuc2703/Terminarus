//! Tìm và mở liên kết trên lưới ký tự.
use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::search::Match;
use alacritty_terminal::term::Term;

#[derive(Debug, PartialEq)]
pub struct Link {
    pub url: String,
    pub range: Match,
}

/// Chỉ mở các loại địa chỉ này. Văn bản trên màn hình do chương trình khác in ra,
/// nên không để một cú nhấp chạy được file trên máy.
const SCHEMES: [&str; 3] = ["https://", "http://", "mailto:"];
/// Số dòng tối đa được nối lại khi một địa chỉ bị xuống dòng.
const WRAPPED: i32 = 20;

pub fn at<T>(term: &Term<T>, point: Point) -> Option<Link> {
    let grid: &Grid<Cell> = term.grid();
    // Liên kết ẩn do chương trình khai báo (OSC 8).
    if let Some(hidden) = grid[point].hyperlink() {
        let same = |p: Point| grid[p].hyperlink().as_ref() == Some(&hidden);
        let (mut start, mut end) = (point, point);
        while start.column.0 > 0 && same(Point::new(start.line, start.column - 1)) {
            start.column -= 1;
        }
        while end.column < term.last_column() && same(Point::new(end.line, end.column + 1)) {
            end.column += 1;
        }
        return allowed(hidden.uri()).then(|| Link { url: hidden.uri().to_string(), range: start..=end });
    }

    // Gom cả dòng logic, kể cả phần bị xuống dòng.
    let wraps = |line: Line| grid[line][term.last_column()].flags.contains(Flags::WRAPLINE);
    let mut first = point.line;
    while first > term.topmost_line() && point.line.0 - first.0 < WRAPPED && wraps(first - 1) {
        first -= 1;
    }
    let mut last = point.line;
    while last < term.bottommost_line() && last.0 - point.line.0 < WRAPPED && wraps(last) {
        last += 1;
    }
    let mut chars = Vec::new();
    let mut line = first;
    while line <= last {
        for column in 0..term.columns() {
            let cell = &grid[line][Column(column)];
            if !cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                chars.push((Point::new(line, Column(column)), cell.c));
            }
        }
        line += 1;
    }

    let text: Vec<char> = chars.iter().map(|&(_, c)| c).collect();
    find(&text).into_iter().find_map(|(from, to)| {
        let range = chars[from].0..=chars[to - 1].0;
        range.contains(&point).then(|| Link { url: text[from..to].iter().collect(), range })
    })
}

fn allowed(url: &str) -> bool {
    SCHEMES.iter().any(|s| url.starts_with(s)) && !url.chars().any(char::is_control)
}

/// Các đoạn [đầu, cuối) là địa chỉ trong một dòng chữ.
fn find(text: &[char]) -> Vec<(usize, usize)> {
    let starts = |at: usize, s: &str| {
        let mut rest = text[at..].iter();
        s.chars().all(|c| rest.next() == Some(&c))
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let Some(scheme) = SCHEMES.iter().find(|s| starts(i, s)) else {
            i += 1;
            continue;
        };
        let body = i + scheme.len();
        let mut end = body;
        while end < text.len() && !(text[end].is_whitespace() || text[end].is_control() || "<>\"'`|".contains(text[end])) {
            end += 1;
        }
        // Bỏ dấu câu ở đuôi, và ngoặc đóng không có ngoặc mở đi kèm.
        while end > body {
            let c = text[end - 1];
            let unmatched = [('(', ')'), ('[', ']'), ('{', '}')].iter().any(|&(open, close)| {
                c == close && text[i..end].iter().filter(|&&x| x == close).count() > text[i..end].iter().filter(|&&x| x == open).count()
            });
            if !(unmatched || ".,;:!?".contains(c)) {
                break;
            }
            end -= 1;
        }
        if end > body {
            out.push((i, end));
        }
        i = end.max(body);
    }
    out
}

pub fn open(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide: Vec<u16> = url.encode_utf16().chain([0]).collect();
        let verb: Vec<u16> = "open".encode_utf16().chain([0]).collect();
        // Gọi thẳng Windows, không qua cmd, để ký tự như `&` không thành lệnh.
        // SAFETY: hai chuỗi kết thúc bằng 0 và sống suốt lời gọi.
        let code = unsafe {
            ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), wide.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL)
        };
        if code as usize <= 32 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        std::process::Command::new(opener).arg(url).spawn().map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;

    use alacritty_terminal::term::test::TermSize;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;

    fn term(text: &str) -> Term<VoidListener> {
        let mut term = Term::new(Config::default(), &TermSize::new(30, 6), VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, text.as_bytes());
        term
    }

    fn url(term: &Term<VoidListener>, line: i32, column: usize) -> Option<String> {
        at(term, Point::new(Line(line), Column(column))).map(|l| l.url)
    }

    #[test]
    fn finds_plain_and_wrapped_addresses() {
        let term = term("xem (https://a.vn/x_(1)).\r\nhttps://example.com/duong-dan-rat-dai/trang\r\nfile:///c/a.exe");
        assert_eq!(url(&term, 0, 8).as_deref(), Some("https://a.vn/x_(1)"));
        assert_eq!(url(&term, 0, 1), None);
        let long = "https://example.com/duong-dan-rat-dai/trang";
        assert_eq!(url(&term, 1, 3).as_deref(), Some(long));
        assert_eq!(url(&term, 2, 2).as_deref(), Some(long), "phan xuong dong");
        assert_eq!(url(&term, 3, 3), None, "khong mo file tren may");
    }

    #[test]
    fn hidden_links_only_open_safe_schemes() {
        let term = term("\x1b]8;;https://a.vn\x1b\\day\x1b]8;;\x1b\\ \x1b]8;;file:///c/x.exe\x1b\\kia\x1b]8;;\x1b\\");
        assert_eq!(url(&term, 0, 1).as_deref(), Some("https://a.vn"));
        assert_eq!(url(&term, 0, 5), None);
    }
}
