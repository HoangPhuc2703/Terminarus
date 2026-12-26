//! Tìm chữ trong màn hình và lịch sử cuộn của một ô.
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Direction, Point};
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};
use alacritty_terminal::term::Term;

/// Chặn trên số kết quả, để gõ một ký tự phổ biến không ngốn RAM.
const LIMIT: usize = 10_000;

pub struct Search {
    pub pane: u64,
    pub query: String,
    /// Xếp từ cũ nhất tới mới nhất.
    pub matches: Vec<Match>,
    pub current: usize,
    /// Nội dung ô đã đổi, cần dò lại trước khi vẽ.
    pub stale: bool,
}

impl Search {
    pub fn new(pane: u64) -> Self {
        Self { pane, query: String::new(), matches: Vec::new(), current: 0, stale: false }
    }

    /// Dò lại từ đầu. `keep` = giữ kết quả đang chọn (khi nội dung đổi),
    /// không thì chọn kết quả mới nhất.
    pub fn scan<T: EventListener>(&mut self, term: &Term<T>, keep: bool) {
        let previous = if keep { self.matches.get(self.current).map(|m| *m.start()) } else { None };
        self.matches = find(term, &self.query);
        let last = self.matches.len().saturating_sub(1);
        self.current = previous.map_or(last, |p| self.matches.partition_point(|m| *m.start() < p).min(last));
        self.stale = false;
    }

    /// Sang kết quả cũ hơn (`older`) hoặc mới hơn, vòng lại ở hai đầu.
    pub fn step(&mut self, older: bool) {
        let n = self.matches.len();
        if n > 0 {
            self.current = (self.current + if older { n - 1 } else { 1 }) % n;
        }
    }

    /// Cuộn để thấy kết quả đang chọn. Chỉ cuộn khi nó nằm ngoài màn hình.
    pub fn reveal<T: EventListener>(&self, term: &mut Term<T>) {
        if let Some(m) = self.matches.get(self.current) {
            term.scroll_to_point(*m.start());
        }
    }

    pub fn counter(&self) -> String {
        match (self.query.is_empty(), self.matches.len()) {
            (true, _) => String::new(),
            (false, 0) => "0/0".into(),
            // Đếm từ mới nhất: kết quả gần dấu nhắc nhất là số 1.
            (false, n) => format!("{}/{n}{}", n - self.current, if n >= LIMIT { "+" } else { "" }),
        }
    }
}

/// Người dùng gõ chữ thường, không phải biểu thức chính quy.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\.+*?()|[]{}^$#&-~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn find<T>(term: &Term<T>, query: &str) -> Vec<Match> {
    if query.is_empty() {
        return Vec::new();
    }
    let Ok(mut regex) = RegexSearch::new(&escape(query)) else { return Vec::new() };
    // Dò ngược từ đáy để khi chạm trần thì giữ lại các kết quả mới nhất.
    let start = Point::new(term.bottommost_line(), term.last_column());
    let end = Point::new(term.topmost_line(), Column(0));
    let mut out: Vec<Match> = RegexIter::new(start, end, Direction::Left, term, &mut regex).take(LIMIT).collect();
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::test::TermSize;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;

    fn term(text: &str) -> Term<VoidListener> {
        let mut term = Term::new(Config::default(), &TermSize::new(40, 4), VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, text.as_bytes());
        term
    }

    #[test]
    fn finds_through_history_and_wraps() {
        let term = term("Loi 1\r\nb\r\nc\r\nd\r\ne\r\nloi 2\r\n[x].\r\n");
        let mut s = Search::new(1);
        s.query = "loi".into();
        s.scan(&term, false);
        assert_eq!(s.matches.len(), 2, "khong phan biet hoa thuong, co ca lich su");
        assert_eq!(s.counter(), "1/2");
        s.step(true);
        assert_eq!(s.counter(), "2/2");
        s.step(true);
        assert_eq!(s.counter(), "1/2");

        s.query = "Loi".into();
        s.scan(&term, false);
        assert_eq!(s.matches.len(), 1, "co chu hoa thi phan biet");

        s.query = "[x].".into();
        s.scan(&term, false);
        assert_eq!(s.matches.len(), 1, "ky tu dac biet duoc hieu theo nghia den");
    }
}
