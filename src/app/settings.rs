//! Bảng cài đặt: các tuỳ chọn hay đổi, bấm là ghi vào terminarus.toml.
use toml_edit::Value;
use winit::keyboard::{Key, NamedKey};
use winit::window::CursorIcon;

use super::App;
use crate::background;
use crate::config::{Config, Theme};
use crate::font::Fonts;
use crate::layout::Rect;
use crate::render::Renderer;
use crate::view::{draw_text, mix};

const THEMES: [&str; 5] = ["terminarus", "catppuccin-mocha", "tokyo-night", "gruvbox", "light"];
const COLORS: [&str; 6] = ["#7dd3fc", "#ffffff", "#a6e3a1", "#cba6f7", "#f38ba8", "#f9e2af"];

#[derive(Clone)]
enum Change {
    /// Mục, khoá, giá trị (None = xoá để dùng mặc định).
    Set(&'static str, &'static str, Option<Value>),
    PickImage,
    PickSound,
    PlaySound,
    OpenFile,
    Close,
}

struct Button {
    text: String,
    change: Option<Change>,
    selected: bool,
    /// Ô màu thay cho chữ.
    swatch: Option<alacritty_terminal::vte::ansi::Rgb>,
}

fn button(text: impl Into<String>, change: Change, selected: bool) -> Button {
    Button { text: text.into(), change: Some(change), selected, swatch: None }
}

fn label(text: impl Into<String>) -> Button {
    Button { text: text.into(), change: None, selected: false, swatch: None }
}

/// Nút chọn một trong vài giá trị chữ.
fn choice(section: &'static str, key: &'static str, now: &str, options: &[(&str, &str)]) -> Vec<Button> {
    options
        .iter()
        .map(|&(value, text)| button(text, Change::Set(section, key, Some(value.into())), now == value))
        .collect()
}

fn switch(section: &'static str, key: &'static str, on: bool, vi: bool) -> Vec<Button> {
    let text = if vi { ["Bật", "Tắt"] } else { ["On", "Off"] };
    vec![
        button(text[0], Change::Set(section, key, Some(true.into())), on),
        button(text[1], Change::Set(section, key, Some(false.into())), !on),
    ]
}

/// "−  giá trị  +"
fn stepper(section: &'static str, key: &'static str, shown: String, less: Value, more: Value) -> Vec<Button> {
    vec![
        button("−", Change::Set(section, key, Some(less)), false),
        label(shown),
        button("+", Change::Set(section, key, Some(more)), false),
    ]
}

fn hundredths(v: f32) -> Value {
    ((v as f64 * 100.0).round() / 100.0).into()
}

fn rows(c: &Config) -> Vec<(&'static str, Vec<Button>)> {
    let vi = c.window.language == "vi";
    let t = |en: &'static str, v: &'static str| if vi { v } else { en };

    let theme = if c.theme.is_empty() { "terminarus" } else { c.theme.as_str() };
    let at = THEMES.iter().position(|&n| n == theme).unwrap_or(0);
    let near = |step: usize| Value::from(THEMES[(at + step) % THEMES.len()]);

    let cursor = c.colors.cursor.as_deref();
    let mut colors = vec![button(t("Theme", "Theo theme"), Change::Set("colors", "cursor", None), cursor.is_none())];
    colors.extend(COLORS.iter().map(|&hex| {
        let n = u32::from_str_radix(&hex[1..], 16).unwrap_or(0);
        let rgb = alacritty_terminal::vte::ansi::Rgb { r: (n >> 16) as u8, g: (n >> 8) as u8, b: n as u8 };
        Button {
            swatch: Some(rgb),
            ..button("", Change::Set("colors", "cursor", Some(hex.into())), cursor == Some(hex))
        }
    }));

    let size = c.font.size;
    let (opacity, dim) = (c.window.opacity, c.background.dim);
    let step_to = |v: f32, by: f32, low: f32, high: f32| hundredths((v + by).clamp(low, high));
    let mut picture = vec![button(t("Choose…", "Chọn ảnh…"), Change::PickImage, false)];
    if !c.background.image.is_empty() {
        picture.push(button(t("Remove", "Bỏ ảnh"), Change::Set("background", "image", None), false));
    }
    let after = c.notify.after;
    let waits = [(0, t("Off", "Tắt")), (10, "10s"), (30, "30s"), (60, "60s")];

    let sound = c.notify.sound.as_str();
    let own = !["default", "off"].contains(&sound);
    // Tên file đã chọn, cắt bớt cho vừa bảng.
    let name = std::path::Path::new(sound).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let choose = match own {
        true if name.chars().count() > 14 => format!("{}…", name.chars().take(13).collect::<String>()),
        true => name,
        false => t("Choose…", "Chọn file…").to_string(),
    };
    let sounds = vec![
        button(t("Default", "Mặc định"), Change::Set("notify", "sound", Some("default".into())), sound == "default"),
        button(t("Off", "Tắt"), Change::Set("notify", "sound", Some("off".into())), sound == "off"),
        button(choose, Change::PickSound, own),
        button("▶", Change::PlaySound, false),
    ];

    let mut out = vec![
        (
            t("Theme", "Giao diện"),
            vec![
                button("‹", Change::Set("", "theme", Some(near(THEMES.len() - 1))), false),
                label(format!("{theme:^16}")),
                button("›", Change::Set("", "theme", Some(near(1))), false),
            ],
        ),
        (t("Cursor colour", "Màu con trỏ"), colors),
        (
            t("Cursor shape", "Kiểu con trỏ"),
            choice(
                "cursor",
                "shape",
                &c.cursor.shape,
                &[("block", t("Block", "Khối")), ("beam", t("Beam", "Gạch đứng")), ("underline", t("Line", "Gạch dưới"))],
            ),
        ),
        (t("Cursor trail", "Vệt con trỏ"), switch("cursor", "trail", c.cursor.trail, vi)),
        (
            t("Font size", "Cỡ chữ"),
            stepper("font", "size", format!("{size:^6}"), step_to(size, -1.0, 8.0, 32.0), step_to(size, 1.0, 8.0, 32.0)),
        ),
        (
            t("Opacity", "Độ đặc nền"),
            stepper(
                "window",
                "opacity",
                format!("{:^6}", format!("{:.0}%", opacity * 100.0)),
                step_to(opacity, -0.05, 0.3, 1.0),
                step_to(opacity, 0.05, 0.3, 1.0),
            ),
        ),
        (t("Background", "Ảnh nền"), picture),
    ];
    if !c.background.image.is_empty() {
        out.push((
            t("Picture dimming", "Làm tối ảnh"),
            stepper(
                "background",
                "dim",
                format!("{:^6}", format!("{:.0}%", dim * 100.0)),
                step_to(dim, -0.05, 0.0, 1.0),
                step_to(dim, 0.05, 0.0, 1.0),
            ),
        ));
    }
    out.extend([
        (
            t("Long command over", "Lệnh chạy lâu hơn"),
            waits.map(|(s, text)| button(text, Change::Set("notify", "after", Some((s as i64).into())), after == s)).into(),
        ),
        (t("Alert on bell", "Báo khi có chuông"), switch("notify", "bell", c.notify.bell, vi)),
        (t("Alert sound", "Âm báo"), sounds),
        (t("Reopen last tabs", "Mở lại tab cũ"), switch("window", "restore_session", c.window.restore_session, vi)),
        (t("Language", "Ngôn ngữ"), choice("window", "language", &c.window.language, &[("en", "English"), ("vi", "Tiếng Việt")])),
        (
            "",
            vec![
                button(t("Open config file", "Mở file cấu hình"), Change::OpenFile, false),
                button(t("Done", "Xong"), Change::Close, true),
            ],
        ),
    ]);
    out
}

struct Layout {
    card: Rect,
    title_y: f32,
    labels: Vec<(&'static str, f32, f32)>,
    buttons: Vec<(Rect, Button)>,
}

fn layout(config: &Config, window: (u32, u32), cw: f32, ch: f32) -> Layout {
    let rows = rows(config);
    let (w, h) = (window.0 as f32, window.1 as f32);
    // Cửa sổ thấp thì các dòng sát lại.
    let row = (ch * 1.9).min((h - ch * 4.0) / rows.len() as f32).max(ch).round();
    let width = (cw * 68.0).min(w - 8.0);
    let height = rows.len() as f32 * row + ch * 3.6;
    let card = Rect { x: ((w - width) / 2.0).round(), y: ((h - height) / 2.0).max(2.0).round(), w: width, h: height };
    let mut labels = Vec::new();
    let mut buttons = Vec::new();
    let mut y = card.y + ch * 2.8;
    for (name, row_buttons) in rows {
        labels.push((name, card.x + cw * 3.0, y + ((row - ch) / 2.0).round()));
        let mut x = card.x + cw * 23.0;
        for b in row_buttons {
            let chars = b.text.chars().count() as f32;
            let bw = if b.swatch.is_some() { cw * 2.6 } else { (chars + 2.0) * cw };
            let bh = (row - 4.0).min(ch * 1.5);
            buttons.push((Rect { x: x.round(), y: (y + (row - bh) / 2.0).round(), w: bw.round(), h: bh.round() }, b));
            x += bw + cw * 0.6;
        }
        y += row;
    }
    Layout { card, title_y: (card.y + ch * 0.9).round(), labels, buttons }
}

pub(super) fn draw(renderer: &mut Renderer, fonts: &mut Fonts, theme: &Theme, window: (u32, u32), config: &Config) {
    let (cw, ch) = (fonts.cell_width, fonts.cell_height);
    let l = layout(config, window, cw, ch);
    let c = l.card;
    renderer.rect(0.0, 0.0, window.0 as f32, window.1 as f32, theme.bg, 0.45);
    renderer.round(c.x, c.y + 6.0, c.w, c.h, ch, 0.0, alacritty_terminal::vte::ansi::Rgb { r: 0, g: 0, b: 0 }, 0.35);
    renderer.round(c.x, c.y, c.w, c.h, ch, 0.0, mix(theme.bg, theme.fg, 0.09), 0.98);
    renderer.round(c.x, c.y, c.w, c.h, ch, 1.0, theme.fg, 0.3);
    let title = if config.window.language == "vi" { "Cài đặt" } else { "Settings" };
    draw_text(renderer, fonts, title, c.x + cw * 3.0, l.title_y, 20, theme.accent, true);
    for (name, x, y) in l.labels {
        draw_text(renderer, fonts, name, x, y, 20, theme.fg, false);
    }
    for (r, b) in l.buttons {
        let text_y = r.y + ((r.h - ch) / 2.0).round();
        if let Some(color) = b.swatch {
            let side = r.h.min(r.w);
            let x = (r.x + (r.w - side) / 2.0).round();
            if b.selected {
                renderer.round(x - 3.0, r.y - 3.0, side + 6.0, side + 6.0, side, 2.0, theme.fg, 0.9);
            }
            renderer.round(x, r.y, side, side, side / 2.0, 0.0, color, 1.0);
            continue;
        }
        if b.change.is_some() {
            let fill = if b.selected { theme.accent } else { mix(theme.bg, theme.fg, 0.2) };
            renderer.round(r.x, r.y, r.w, r.h, r.h / 2.0, 0.0, fill, 1.0);
        }
        let color = if b.selected { theme.bg } else { theme.fg };
        let n = b.text.chars().count();
        draw_text(renderer, fonts, &b.text, r.x + cw, text_y, n, color, b.selected);
    }
}

impl App {
    pub(super) fn toggle_settings(&mut self) {
        self.win.settings = !self.win.settings;
        self.win.menu = None;
        self.win.renaming = None;
        self.win.dirty = true;
        if !self.win.settings {
            self.hover();
        }
    }

    fn settings_layout(&self) -> Option<Layout> {
        let fonts = self.win.fonts.as_ref().filter(|_| self.win.settings)?;
        Some(layout(&self.config, self.window_size(), fonts.cell_width, fonts.cell_height))
    }

    pub(super) fn settings_key(&mut self, key: &Key) -> bool {
        if !self.win.settings {
            return false;
        }
        if *key == Key::Named(NamedKey::Escape) {
            self.toggle_settings();
        }
        true
    }

    pub(super) fn settings_hover(&mut self) -> bool {
        let Some(l) = self.settings_layout() else { return false };
        let (x, y) = self.win.mouse;
        let over = l.buttons.iter().any(|(r, b)| b.change.is_some() && r.contains(x, y));
        if let Some(g) = &self.win.gfx {
            g.window.set_cursor(if over { CursorIcon::Pointer } else { CursorIcon::Default });
        }
        true
    }

    pub(super) fn settings_click(&mut self) -> bool {
        let Some(l) = self.settings_layout() else { return false };
        let (x, y) = self.win.mouse;
        if !l.card.contains(x, y) {
            self.toggle_settings();
            return true;
        }
        let change = l.buttons.into_iter().find(|(r, _)| r.contains(x, y)).and_then(|(_, b)| b.change);
        match change {
            Some(Change::Set(section, key, value)) => {
                match background::save_value(&self.options.config_path, section, key, value) {
                    Ok(()) => self.reload(),
                    Err(e) => self.error = Some(e),
                }
                // Nút có thể đã đổi chỗ dưới chuột.
                self.settings_hover();
            }
            Some(Change::PickImage) => self.pick_background(),
            Some(Change::PickSound) => self.pick_sound(),
            Some(Change::PlaySound) => crate::sound::play(&self.config.notify.sound),
            Some(Change::OpenFile) => {
                self.toggle_settings();
                self.open_config();
            }
            Some(Change::Close) => self.toggle_settings(),
            None => {}
        }
        self.win.dirty = true;
        true
    }
}
