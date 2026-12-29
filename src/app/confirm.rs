//! Hộp thoại hỏi lại trước khi đóng.
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::CursorIcon;

use super::{App, Closing};
use crate::config::Theme;
use crate::font::Fonts;
use crate::layout::Rect;
use crate::render::Renderer;
use crate::view::{draw_text, mix};

pub struct Confirm {
    target: Closing,
    /// Nút đang chọn: true = Đóng, false = Huỷ.
    ok: bool,
}

/// Khung hộp thoại, nút Huỷ, nút Đóng.
fn frames((w, h): (f32, f32), cw: f32, ch: f32) -> [Rect; 3] {
    let (bw, bh) = ((cw * 30.0).min(w - 8.0), (ch * 5.6).round());
    let dialog = Rect { x: ((w - bw) / 2.0).round(), y: ((h - bh) / 2.0).round(), w: bw, h: bh };
    let button = Rect { x: 0.0, y: (dialog.y + bh - ch * 2.4).round(), w: ((bw - cw * 6.0) / 2.0).round(), h: (ch * 1.7).round() };
    let cancel = Rect { x: dialog.x + cw * 2.0, ..button };
    let ok = Rect { x: dialog.x + bw - cw * 2.0 - button.w, ..button };
    [dialog, cancel, ok]
}

impl Confirm {
    pub fn draw(&self, renderer: &mut Renderer, fonts: &mut Fonts, theme: &Theme, window: (u32, u32), vi: bool, many: bool) {
        let (cw, ch) = (fonts.cell_width, fonts.cell_height);
        let size = (window.0 as f32, window.1 as f32);
        let [d, cancel, ok] = frames(size, cw, ch);
        // Làm mờ phần còn lại để thấy đang chờ trả lời.
        renderer.rect(0.0, 0.0, size.0, size.1, theme.bg, 0.55);
        renderer.round(d.x, d.y, d.w, d.h, ch * 0.7, 0.0, mix(theme.bg, theme.fg, 0.1), 0.99);
        renderer.round(d.x, d.y, d.w, d.h, ch * 0.7, 1.0, theme.fg, 0.3);
        let mut centered = |renderer: &mut Renderer, text: &str, r: Rect, y: f32, bold: bool, color| {
            let n = text.chars().count();
            let x = (r.x + (r.w - n as f32 * cw) / 2.0).round();
            draw_text(renderer, fonts, text, x, y, n, color, bold);
        };
        let question = match (self.target, vi) {
            (Closing::Window, true) if many => "Đóng cửa sổ này?",
            (Closing::Window, false) if many => "Close this window?",
            (Closing::Window, true) => "Đóng Terminarus?",
            (Closing::Tab(_), true) => "Đóng tab này?",
            (Closing::Pane(_), true) => "Đóng khung này?",
            (Closing::Window, false) => "Close Terminarus?",
            (Closing::Tab(_), false) => "Close this tab?",
            (Closing::Pane(_), false) => "Close this pane?",
        };
        centered(renderer, question, d, (d.y + ch * 1.2).round(), true, theme.fg);
        let labels = if vi { ["Huỷ", "Đóng"] } else { ["Cancel", "OK"] };
        for (r, label, chosen) in [(cancel, labels[0], !self.ok), (ok, labels[1], self.ok)] {
            let fill = if chosen { theme.accent } else { mix(theme.bg, theme.fg, 0.22) };
            renderer.round(r.x, r.y, r.w, r.h, r.h / 2.0, 0.0, fill, 1.0);
            let color = if chosen { theme.bg } else { theme.fg };
            centered(renderer, label, r, r.y + ((r.h - ch) / 2.0).round(), chosen, color);
        }
    }
}

impl App {
    /// Đóng theo ý người dùng: hỏi lại nếu cấu hình yêu cầu.
    pub(super) fn request_close(&mut self, el: &ActiveEventLoop, target: Closing) {
        if !self.config.window.confirm_close {
            return self.close_now(el, target);
        }
        self.win.confirm = Some(Confirm { target, ok: true });
        self.win.menu = None;
        self.win.dirty = true;
        // Đóng từ thanh tác vụ lúc đang thu nhỏ thì phải hiện ra mới trả lời được.
        if let Some(g) = &self.win.gfx {
            g.window.set_minimized(false);
            g.window.focus_window();
        }
    }

    fn close_now(&mut self, el: &ActiveEventLoop, target: Closing) {
        match target {
            Closing::Window => self.close_window(el),
            Closing::Pane(id) => self.close_pane(el, id),
            Closing::Tab(i) => {
                for id in self.win.tabs.get(i).map(|t| t.root.leaves()).unwrap_or_default() {
                    self.close_pane(el, id);
                }
            }
        }
    }

    fn answer_confirm(&mut self, el: &ActiveEventLoop, ok: bool) {
        self.win.dirty = true;
        if let Some(c) = self.win.confirm.take() {
            if ok {
                self.close_now(el, c.target);
            }
            // Trả con trỏ về đúng hình của chỗ đang trỏ.
            self.hover();
        }
    }

    /// Khi hộp thoại đang mở thì mọi phím thuộc về nó.
    pub(super) fn confirm_key(&mut self, el: &ActiveEventLoop, key: &Key) -> bool {
        let Some(confirm) = &mut self.win.confirm else { return false };
        match key {
            Key::Named(NamedKey::Enter) => {
                let ok = confirm.ok;
                self.answer_confirm(el, ok);
            }
            Key::Named(NamedKey::Escape) => self.answer_confirm(el, false),
            Key::Named(NamedKey::Tab | NamedKey::ArrowLeft | NamedKey::ArrowRight) => confirm.ok = !confirm.ok,
            _ => {}
        }
        self.win.dirty = true;
        true
    }

    /// Rê chuột khi hộp thoại đang mở: bàn tay trên hai nút, mũi tên ở chỗ khác.
    pub(super) fn confirm_hover(&mut self) -> bool {
        if self.win.confirm.is_none() {
            return false;
        }
        if let (Some(fonts), Some(g)) = (&self.win.fonts, &self.win.gfx) {
            let (w, h) = self.window_size();
            let [_, cancel, ok] = frames((w as f32, h as f32), fonts.cell_width, fonts.cell_height);
            let (x, y) = self.win.mouse;
            let over = cancel.contains(x, y) || ok.contains(x, y);
            g.window.set_cursor(if over { CursorIcon::Pointer } else { CursorIcon::Default });
        }
        true
    }

    /// Chuột khi hộp thoại đang mở: chỉ hai nút có tác dụng.
    pub(super) fn confirm_click(&mut self, el: &ActiveEventLoop) -> bool {
        if self.win.confirm.is_none() {
            return false;
        }
        let Some(fonts) = &self.win.fonts else { return true };
        let (w, h) = self.window_size();
        let [_, cancel, ok] = frames((w as f32, h as f32), fonts.cell_width, fonts.cell_height);
        let (x, y) = self.win.mouse;
        if ok.contains(x, y) {
            self.answer_confirm(el, true);
        } else if cancel.contains(x, y) {
            self.answer_confirm(el, false);
        }
        true
    }
}
