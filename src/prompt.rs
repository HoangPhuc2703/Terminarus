//! Dấu prompt: nhảy giữa các lệnh và chép kết quả lệnh cuối.
//!
//! Cuối mỗi prompt, một ký tự vô hình rộng 0 được gắn vào ô ngay trước chỗ gõ
//! lệnh, nên cuộn, lịch sử và xoá màn hình tự đúng. Ký tự nào còn cho biết
//! prompt cao mấy dòng.
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::Term;

const FIRST: char = '\u{2061}';
const LAST: char = '\u{2064}';

pub fn marker(height: usize) -> char {
    char::from_u32(FIRST as u32 + height.clamp(1, 4) as u32 - 1).unwrap_or(FIRST)
}

pub fn is_marker(c: char) -> bool {
    (FIRST..=LAST).contains(&c)
}

/// Bỏ dấu khỏi chữ trước khi đưa ra ngoài.
pub fn strip(mut text: String) -> String {
    text.retain(|c| !is_marker(c));
    text
}

struct Prompt {
    /// Dòng đầu của prompt.
    first: i32,
    /// Dòng gõ lệnh.
    line: i32,
}

fn prompts<T>(term: &Term<T>) -> Vec<Prompt> {
    let grid = term.grid();
    let top = term.topmost_line().0;
    let mut out = Vec::new();
    for line in top..=term.bottommost_line().0 {
        let height = (0..term.columns())
            .filter_map(|c| grid[Line(line)][Column(c)].zerowidth())
            .flatten()
            .find(|&&c| is_marker(c))
            .map(|&c| (c as u32 - FIRST as u32) as i32);
        if let Some(above) = height {
            out.push(Prompt { first: (line - above).max(top), line });
        }
    }
    out
}

/// Cần cuộn lên (dương) hay xuống (âm) bao nhiêu dòng để prompt trước hoặc
/// sau nằm trên cùng. None: không còn prompt nào theo hướng đó.
pub fn jump<T>(term: &Term<T>, back: bool) -> Option<i32> {
    let offset = term.grid().display_offset() as i32;
    let top = -offset;
    let mut starts = prompts(term).into_iter().map(|p| p.first);
    let target = if back { starts.filter(|&l| l < top).last() } else { starts.find(|&l| l > top) }?;
    // Prompt ở trang cuối thì chỉ cuộn được tới đáy.
    let wanted = (-target).clamp(0, term.grid().history_size() as i32);
    Some(wanted - offset)
}

/// Chữ lệnh gần nhất in ra.
pub fn last_output<T>(term: &Term<T>) -> Option<String> {
    let prompts = prompts(term);
    let grid = term.grid();
    let last_column = term.last_column();
    let bottom = term.bottommost_line().0;
    (0..prompts.len()).rev().find_map(|i| {
        // Lệnh dài bị gập thì bỏ hết các dòng của nó.
        let mut start = prompts[i].line;
        while start < bottom && grid[Line(start)][last_column].flags.contains(Flags::WRAPLINE) {
            start += 1;
        }
        let end = prompts.get(i + 1).map_or(bottom + 1, |p| p.first);
        let text = crate::screen::range(term, start + 1, end - 1);
        (!text.is_empty()).then_some(text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::test::TermSize;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;

    #[test]
    fn finds_prompts_and_the_last_output() {
        let mut term = Term::new(Config::default(), &TermSize::new(20, 4), VoidListener);
        let mut parser: Processor = Processor::new();
        let (one, two) = (marker(1), marker(2));
        let text = format!("$ {one}ls\r\na\r\nb\r\n~\r\n> {two}pwd\r\n/home\r\n~\r\n> {two}");
        parser.advance(&mut term, text.as_bytes());
        assert_eq!(last_output(&term).as_deref(), Some("/home"));
        // Đang ở đáy: nhảy lên hai lần tới prompt đầu tiên.
        assert_eq!(jump(&term, true), Some(1));
        term.scroll_display(alacritty_terminal::grid::Scroll::Delta(1));
        assert_eq!(jump(&term, true), Some(3));
        assert_eq!(jump(&term, false), Some(-1));
    }
}
