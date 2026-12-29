//! Chế độ chép bằng bàn phím, phím kiểu vim.
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::vi_mode::ViMotion;
use winit::keyboard::{Key, NamedKey};

use super::App;

impl App {
    pub(super) fn copying(&self) -> bool {
        self.focused_pane().is_some_and(|p| p.term.lock().mode().contains(TermMode::VI))
    }

    pub(super) fn toggle_copy_mode(&mut self) {
        let Some(pane) = self.focused_pane() else { return };
        let mut term = pane.term.lock();
        if term.mode().contains(TermMode::VI) {
            term.selection = None;
            term.scroll_display(Scroll::Bottom);
        }
        term.toggle_vi_mode();
        drop(term);
        self.win.search = None;
        self.win.dirty = true;
    }

    /// Phím khi đang ở chế độ chép. Trả về false nếu để phím tắt xử lý.
    pub(super) fn copy_mode_key(&mut self, key: &Key, base: &Key) -> bool {
        if !self.copying() || self.win.search.is_some() || self.keymap_has_chord(base) {
            return false;
        }
        let ctrl = self.mods.control_key();
        let letter = match base {
            Key::Character(c) => c.chars().next().map(|c| c.to_ascii_lowercase()),
            _ => None,
        };
        // Chữ hoa và ký hiệu lấy theo phím đã tính Shift.
        let typed = match key {
            Key::Character(c) => c.chars().next(),
            _ => None,
        };
        let motion = match key {
            Key::Named(NamedKey::ArrowLeft) => Some(ViMotion::Left),
            Key::Named(NamedKey::ArrowRight) => Some(ViMotion::Right),
            Key::Named(NamedKey::ArrowUp) => Some(ViMotion::Up),
            Key::Named(NamedKey::ArrowDown) => Some(ViMotion::Down),
            Key::Named(NamedKey::Home) => Some(ViMotion::First),
            Key::Named(NamedKey::End) => Some(ViMotion::Last),
            _ if ctrl => None,
            _ => match typed {
                Some('h') => Some(ViMotion::Left),
                Some('j') => Some(ViMotion::Down),
                Some('k') => Some(ViMotion::Up),
                Some('l') => Some(ViMotion::Right),
                Some('w') => Some(ViMotion::SemanticRight),
                Some('b') => Some(ViMotion::SemanticLeft),
                Some('e') => Some(ViMotion::SemanticRightEnd),
                Some('W') => Some(ViMotion::WordRight),
                Some('B') => Some(ViMotion::WordLeft),
                Some('E') => Some(ViMotion::WordRightEnd),
                Some('0') => Some(ViMotion::First),
                Some('$') => Some(ViMotion::Last),
                Some('^') => Some(ViMotion::FirstOccupied),
                Some('H') => Some(ViMotion::High),
                Some('M') => Some(ViMotion::Middle),
                Some('L') => Some(ViMotion::Low),
                Some('{') => Some(ViMotion::ParagraphUp),
                Some('}') => Some(ViMotion::ParagraphDown),
                Some('%') => Some(ViMotion::Bracket),
                _ => None,
            },
        };
        let copy = matches!(key, Key::Named(NamedKey::Enter)) || (!ctrl && typed == Some('y'));
        if copy {
            self.copy();
            self.toggle_copy_mode();
            return true;
        }
        if typed == Some('q') && !ctrl {
            self.toggle_copy_mode();
            return true;
        }
        let Some(pane) = self.focused_pane() else { return false };
        let mut term = pane.term.lock();
        let rows = term.screen_lines() as i32;
        // Nhảy `lines` dòng (âm = lên), giữ nguyên cột.
        let jump = |lines: i32| {
            let at = term.vi_mode_cursor.point;
            let line = (at.line.0 + lines).clamp(term.topmost_line().0, term.bottommost_line().0);
            Point::new(alacritty_terminal::index::Line(line), at.column)
        };
        let target = match key {
            Key::Named(NamedKey::PageUp) => Some(jump(-rows)),
            Key::Named(NamedKey::PageDown) => Some(jump(rows)),
            _ if ctrl && letter == Some('u') => Some(jump(-rows / 2)),
            _ if ctrl && letter == Some('d') => Some(jump(rows / 2)),
            _ if typed == Some('g') => Some(Point::new(term.topmost_line(), Column(0))),
            _ if typed == Some('G') => Some(Point::new(term.bottommost_line(), Column(0))),
            _ => None,
        };
        let kind = match (ctrl, typed, letter) {
            (true, _, Some('v')) => Some(SelectionType::Block),
            (false, Some('v'), _) => Some(SelectionType::Simple),
            (false, Some('V'), _) => Some(SelectionType::Lines),
            _ => None,
        };
        if let Some(motion) = motion {
            term.vi_motion(motion);
        } else if let Some(point) = target {
            term.vi_goto_point(point);
        } else if let Some(kind) = kind {
            // Bấm lại cùng kiểu chọn thì bỏ chọn.
            if term.selection.as_ref().is_some_and(|s| s.ty == kind) {
                term.selection = None;
            } else {
                let mut selection = Selection::new(kind, term.vi_mode_cursor.point, Side::Left);
                selection.include_all();
                term.selection = Some(selection);
            }
        } else if matches!(key, Key::Named(NamedKey::Escape)) && term.selection.take().is_none() {
            drop(term);
            self.toggle_copy_mode();
            return true;
        }
        drop(term);
        self.win.dirty = true;
        true
    }

    /// Tổ hợp đã gán cho một hành động (trừ phím dán/ngắt, ở đây có nghĩa khác).
    fn keymap_has_chord(&self, base: &Key) -> bool {
        use crate::keys::Action;
        !matches!(
            self.keymap.lookup(base, self.mods),
            None | Some(Action::Paste | Action::CopyOrInterrupt)
        )
    }
}
