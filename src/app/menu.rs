//! Menu nổi (chọn shell, menu của tab), đổi tên tab và kéo đổi thứ tự.
use std::time::{Duration, Instant};

use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::CursorIcon;

use super::{App, Closing};
use crate::chrome::Hit;
use crate::config::Theme;
use crate::font::Fonts;
use crate::profiles::{self, Profile};
use crate::render::Renderer;
use crate::view::{draw_text, mix};

#[derive(Clone)]
pub enum Choice {
    NewTab(Profile),
    Rename(usize),
    Detach(usize),
    Close(usize),
}

pub struct Menu {
    x: f32,
    y: f32,
    pub items: Vec<(String, Choice)>,
    pub selected: usize,
}

impl Menu {
    /// Khung của menu, đã đẩy vào trong cửa sổ.
    fn frame(&self, cw: f32, ch: f32, window: (u32, u32)) -> (f32, f32, f32, f32) {
        let longest = self.items.iter().map(|(label, _)| label.chars().count()).max().unwrap_or(0);
        let w = (longest as f32 + 6.0) * cw;
        let h = self.items.len() as f32 * row_height(ch) + ch * 0.6;
        let x = self.x.min(window.0 as f32 - w - 4.0).max(4.0);
        let y = self.y.min(window.1 as f32 - h - 4.0).max(4.0);
        (x, y, w, h)
    }

    fn item_at(&self, cw: f32, ch: f32, window: (u32, u32), at: (f32, f32)) -> Option<usize> {
        let (x, y, w, _) = self.frame(cw, ch, window);
        if at.0 < x || at.0 >= x + w || at.1 < y + ch * 0.3 {
            return None;
        }
        let i = ((at.1 - y - ch * 0.3) / row_height(ch)) as usize;
        (i < self.items.len()).then_some(i)
    }

    pub fn draw(&self, renderer: &mut Renderer, fonts: &mut Fonts, theme: &Theme, window: (u32, u32)) {
        let (cw, ch) = (fonts.cell_width, fonts.cell_height);
        let (x, y, w, h) = self.frame(cw, ch, window);
        renderer.round(x, y, w, h, ch * 0.5, 0.0, mix(theme.bg, theme.fg, 0.1), 0.98);
        renderer.round(x, y, w, h, ch * 0.5, 1.0, theme.fg, 0.3);
        for (i, (label, _)) in self.items.iter().enumerate() {
            let top = y + ch * 0.3 + i as f32 * row_height(ch);
            if i == self.selected {
                let inset = ch * 0.25;
                renderer.round(x + inset, top, w - inset * 2.0, row_height(ch), ch * 0.35, 0.0, theme.accent, 0.3);
            }
            let text_y = top + ((row_height(ch) - ch) / 2.0).round();
            draw_text(renderer, fonts, &(i + 1).to_string(), x + cw, text_y, 2, theme.muted, false);
            draw_text(renderer, fonts, label, x + cw * 4.0, text_y, label.chars().count() + 1, theme.fg, false);
        }
    }
}

fn row_height(ch: f32) -> f32 {
    (ch * 1.5).round()
}

impl App {
    fn available_profiles(&self) -> Vec<Profile> {
        if self.config.profiles.is_empty() {
            profiles::detect()
        } else {
            self.config.profiles.clone()
        }
    }

    pub(super) fn open_profile_menu(&mut self, x: f32, y: f32) {
        let items = self.available_profiles().into_iter().map(|p| (p.name.clone(), Choice::NewTab(p))).collect();
        self.open_menu(x, y, items);
    }

    pub(super) fn open_tab_menu(&mut self, tab: usize, x: f32, y: f32) {
        let vi = self.config.window.language == "vi";
        let rename = if vi { "Đổi tên tab" } else { "Rename tab" };
        let close = if vi { "Đóng tab" } else { "Close tab" };
        let detach = if vi { "Tách ra cửa sổ mới" } else { "Move to new window" };
        let mut items = vec![(rename.into(), Choice::Rename(tab))];
        if self.win.tabs.len() > 1 {
            items.push((detach.into(), Choice::Detach(tab)));
        }
        items.push((close.into(), Choice::Close(tab)));
        self.open_menu(x, y, items);
    }

    fn open_menu(&mut self, x: f32, y: f32, items: Vec<(String, Choice)>) {
        self.win.renaming = None;
        self.win.menu = (!items.is_empty()).then_some(Menu { x, y, items, selected: 0 });
        self.win.dirty = true;
    }

    fn choose(&mut self, el: &ActiveEventLoop, index: usize) {
        let Some(mut menu) = self.win.menu.take() else { return };
        self.win.dirty = true;
        if index >= menu.items.len() {
            return;
        }
        match menu.items.swap_remove(index).1 {
            Choice::NewTab(profile) => self.new_tab_with(Some(profile)),
            Choice::Rename(tab) => self.start_rename(tab),
            Choice::Detach(tab) => self.detach_tab(el, tab),
            Choice::Close(tab) => self.request_close(el, Closing::Tab(tab)),
        }
    }

    /// Phím khi menu hoặc ô đổi tên đang mở. Trả về true nếu đã dùng phím.
    pub(super) fn overlay_key(&mut self, el: &ActiveEventLoop, key: &Key, text: Option<&str>) -> bool {
        if let Some(menu) = &mut self.win.menu {
            let n = menu.items.len();
            match key {
                Key::Named(NamedKey::ArrowDown | NamedKey::Tab) => menu.selected = (menu.selected + 1) % n,
                Key::Named(NamedKey::ArrowUp) => menu.selected = (menu.selected + n - 1) % n,
                Key::Named(NamedKey::Enter) => {
                    let i = menu.selected;
                    self.choose(el, i);
                }
                Key::Named(NamedKey::Escape) => self.win.menu = None,
                Key::Character(c) => {
                    if let Some(i @ 1..) = c.parse::<usize>().ok().filter(|i| *i <= n) {
                        self.choose(el, i - 1);
                    }
                }
                _ => {}
            }
            self.win.dirty = true;
            return true;
        }
        let Some((_, name)) = &mut self.win.renaming else { return false };
        match key {
            Key::Named(NamedKey::Enter) => self.finish_rename(),
            Key::Named(NamedKey::Escape) => self.win.renaming = None,
            Key::Named(NamedKey::Backspace) => {
                if self.mods.control_key() {
                    name.clear();
                } else {
                    name.pop();
                }
            }
            _ => {
                if let Some(text) = text.filter(|_| !self.mods.control_key()) {
                    self.type_name(text);
                }
            }
        }
        self.win.dirty = true;
        true
    }

    pub(super) fn type_name(&mut self, text: &str) {
        if let Some((_, name)) = &mut self.win.renaming {
            name.extend(text.chars().filter(|c| !c.is_control()).take(40usize.saturating_sub(name.chars().count())));
            self.win.dirty = true;
        }
    }

    pub(super) fn start_rename(&mut self, tab: usize) {
        if let Some(t) = self.win.tabs.get(tab) {
            self.win.renaming = Some((tab, t.name.clone().unwrap_or_default()));
            self.win.dirty = true;
        }
    }

    /// Tên rỗng thì trở lại tiêu đề tự động.
    pub(super) fn finish_rename(&mut self) {
        if let Some((tab, name)) = self.win.renaming.take() {
            if let Some(t) = self.win.tabs.get_mut(tab) {
                t.name = Some(name.trim().to_string()).filter(|n| !n.is_empty());
            }
            self.win.dirty = true;
        }
    }

    /// Chuột khi menu đang mở: chọn mục, hoặc bấm ra ngoài để đóng.
    pub(super) fn menu_click(&mut self, el: &ActiveEventLoop) -> bool {
        let (Some(menu), Some(fonts)) = (&self.win.menu, &self.win.fonts) else { return false };
        match menu.item_at(fonts.cell_width, fonts.cell_height, self.window_size(), self.win.mouse) {
            Some(i) => self.choose(el, i),
            None => {
                self.win.menu = None;
                self.win.dirty = true;
            }
        }
        true
    }

    pub(super) fn menu_hover(&mut self) {
        let window = self.window_size();
        let (Some(menu), Some(fonts)) = (&mut self.win.menu, &self.win.fonts) else { return };
        let item = menu.item_at(fonts.cell_width, fonts.cell_height, window, self.win.mouse);
        if let Some(g) = &self.win.gfx {
            g.window.set_cursor(if item.is_some() { CursorIcon::Pointer } else { CursorIcon::Default });
        }
        if let Some(i) = item {
            if i != menu.selected {
                menu.selected = i;
                self.win.dirty = true;
            }
        }
    }

    /// Bấm trái vào tab: chọn, bấm đúp thì đổi tên, giữ rồi kéo thì đổi chỗ.
    pub(super) fn press_tab(&mut self, i: usize) {
        if i >= self.win.tabs.len() {
            return;
        }
        let (last, at) = self.win.tab_click;
        if last == i && at.elapsed() < Duration::from_millis(400) {
            self.start_rename(i);
        } else {
            self.win.tab_drag = Some(i);
            self.win.active = i;
            self.relayout();
        }
        self.win.tab_click = (i, Instant::now());
    }

    pub(super) fn drag_tab(&mut self) {
        let Some(from) = self.win.tab_drag else { return };
        // Chỉ xét hoành độ, để kéo trượt khỏi thanh vẫn đổi chỗ được.
        let Hit::Tab(to) = self.bar().hit(self.win.mouse.0, self.bar_height() / 2.0) else { return };
        if to != from && to < self.win.tabs.len() && from < self.win.tabs.len() {
            let tab = self.win.tabs.remove(from);
            self.win.tabs.insert(to, tab);
            self.win.active = to;
            self.win.tab_drag = Some(to);
            self.win.tab_click.1 = Instant::now() - Duration::from_secs(1);
            self.win.dirty = true;
        }
    }
}
