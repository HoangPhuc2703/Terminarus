//! Thanh tiêu đề kính: ba nút kiểu macOS, tab dạng viên thuốc, nút thêm tab.
use alacritty_terminal::vte::ansi::Rgb;

use crate::config::Theme;
use crate::font::Fonts;
use crate::render::Renderer;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Close,
    Minimize,
    Maximize,
    Tab(usize),
    NewTab,
    Settings,
    Drag,
}

/// Kích thước các thành phần, dùng chung cho vẽ và bắt chuột.
#[derive(Clone, Copy)]
pub struct Bar {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub tabs: usize,
    /// Tự vẽ ba nút (macOS đã có nút thật nên chỉ chừa chỗ).
    pub lights: bool,
    /// Chừa chỗ bên trái cho nút của hệ điều hành.
    pub inset: f32,
}

impl Bar {
    fn light(&self, i: usize) -> (f32, f32, f32) {
        let s = self.scale;
        ((20.0 + 20.0 * i as f32) * s, self.height / 2.0, 6.0 * s)
    }

    pub fn tabs_start(&self) -> f32 {
        if self.lights {
            (20.0 + 20.0 * 2.0 + 20.0) * self.scale
        } else {
            self.inset.max(10.0 * self.scale)
        }
    }

    fn plus_size(&self) -> f32 {
        (self.height - 12.0 * self.scale).max(16.0)
    }

    /// Nút cài đặt ở mép phải.
    fn gear_x(&self) -> f32 {
        self.width - self.plus_size() - 8.0 * self.scale
    }

    /// Luôn chừa một đoạn bên phải để kéo cửa sổ.
    pub fn tab_width(&self) -> f32 {
        let room = self.width - self.tabs_start() - self.plus_size() - 80.0 * self.scale - self.plus_size();
        (room / self.tabs.max(1) as f32).min(220.0 * self.scale).max(24.0).floor()
    }

    pub fn tab_x(&self, i: usize) -> f32 {
        self.tabs_start() + i as f32 * self.tab_width()
    }

    pub fn hit(&self, x: f32, y: f32) -> Hit {
        if self.lights {
            for (i, hit) in [Hit::Close, Hit::Minimize, Hit::Maximize].into_iter().enumerate() {
                let (cx, cy, r) = self.light(i);
                if (x - cx).abs() <= r + 3.0 * self.scale && (y - cy).abs() <= r + 3.0 * self.scale {
                    return hit;
                }
            }
        }
        if x >= self.tabs_start() && x < self.tab_x(self.tabs) {
            return Hit::Tab(((x - self.tabs_start()) / self.tab_width()) as usize);
        }
        let plus = self.tab_x(self.tabs) + 4.0 * self.scale;
        if x >= plus && x < plus + self.plus_size() {
            return Hit::NewTab;
        }
        if x >= self.gear_x() && x < self.gear_x() + self.plus_size() {
            return Hit::Settings;
        }
        Hit::Drag
    }

    /// `pill_x` là vị trí viên kính đang chọn (có thể đang trượt).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        r: &mut Renderer,
        fonts: &mut Fonts,
        theme: &Theme,
        titles: &[String],
        active: usize,
        pill_x: f32,
        hover: Option<Hit>,
        focused: bool,
    ) {
        let s = self.scale;
        let ink = theme.fg;
        let pad = 5.0 * s;
        let (h, w) = (self.height - pad * 2.0, self.tab_width());

        // Đường sáng mảnh ngăn thanh với nội dung.
        r.rect(0.0, self.height - 1.0, self.width, 1.0, ink, 0.07);

        let glass = |r: &mut Renderer, x: f32, y: f32, w: f32, h: f32, strength: f32| {
            r.round(x, y + 1.5 * s, w, h, h / 2.0, 0.0, Rgb { r: 0, g: 0, b: 0 }, 0.18 * strength);
            r.round(x, y, w, h, h / 2.0, 0.0, ink, 0.11 * strength);
            r.round(x + 2.0 * s, y + 1.0, w - 4.0 * s, h * 0.45, h * 0.22, 0.0, ink, 0.05 * strength);
            r.round(x, y, w, h, h / 2.0, s.max(1.0), ink, 0.42 * strength);
        };

        if let Some(Hit::Tab(i)) = hover {
            if i != active && i < titles.len() {
                r.round(self.tab_x(i) + 2.0 * s, pad, w - 4.0 * s, h, h / 2.0, 0.0, ink, 0.07);
            }
        }
        glass(r, pill_x + 2.0 * s, pad, w - 4.0 * s, h, 1.0);

        let ty = ((self.height - fonts.cell_height) / 2.0).round();
        for (i, title) in titles.iter().enumerate() {
            let max = w - 24.0 * s;
            let text: f32 = title.chars().map(|c| fonts.ui_advance(c)).sum();
            let x = (self.tab_x(i) + (w - text.min(max)) / 2.0).round();
            let alpha = if i == active && focused { 1.0 } else { 0.55 };
            r.label(fonts, title, x, ty, max, ink, alpha);
        }

        let size = self.plus_size();
        let (px, py) = (self.tab_x(self.tabs) + 4.0 * s, (self.height - size) / 2.0);
        if hover == Some(Hit::NewTab) {
            glass(r, px, py, size, size, 0.8);
        }
        let (cx, cy, arm, t) = (px + size / 2.0, py + size / 2.0, 5.0 * s, (1.5 * s).max(1.0));
        r.round(cx - arm, cy - t / 2.0, arm * 2.0, t, t / 2.0, 0.0, ink, 0.7);
        r.round(cx - t / 2.0, cy - arm, t, arm * 2.0, t / 2.0, 0.0, ink, 0.7);

        // Bánh răng: vành tròn và tám răng.
        let gx = self.gear_x();
        if hover == Some(Hit::Settings) {
            glass(r, gx, py, size, size, 0.8);
        }
        let (gcx, gcy) = (gx + size / 2.0, py + size / 2.0);
        r.round(gcx - 5.0 * s, gcy - 5.0 * s, 10.0 * s, 10.0 * s, 5.0 * s, 2.0 * s, ink, 0.75);
        let tooth = 2.8 * s;
        for i in 0..8 {
            let angle = i as f32 * std::f32::consts::FRAC_PI_4;
            let (tx, ty) = (gcx + angle.cos() * 5.8 * s, gcy + angle.sin() * 5.8 * s);
            r.round(tx - tooth / 2.0, ty - tooth / 2.0, tooth, tooth, tooth * 0.3, 0.0, ink, 0.75);
        }

        if self.lights {
            let over = matches!(hover, Some(Hit::Close | Hit::Minimize | Hit::Maximize));
            let colors = [(0xff, 0x5f, 0x57), (0xfe, 0xbc, 0x2e), (0x28, 0xc8, 0x40)];
            for (i, (red, green, blue)) in colors.into_iter().enumerate() {
                let (cx, cy, rad) = self.light(i);
                let color = if focused || over { Rgb { r: red, g: green, b: blue } } else { theme.muted };
                r.round(cx - rad, cy - rad, rad * 2.0, rad * 2.0, rad, 0.0, color, 1.0);
                if over {
                    let dark = Rgb { r: 40, g: 20, b: 10 };
                    let (arm, t) = (rad * 0.55, (1.4 * s).max(1.0));
                    let bar = |r: &mut Renderer, w: f32, h: f32| r.rect(cx - w / 2.0, cy - h / 2.0, w, h, dark, 0.7);
                    match i {
                        // dấu × ghép từ các chấm chéo
                        0 => {
                            let mut k = -arm;
                            while k <= arm {
                                r.rect(cx + k - t / 2.0, cy + k - t / 2.0, t, t, dark, 0.7);
                                r.rect(cx + k - t / 2.0, cy - k - t / 2.0, t, t, dark, 0.7);
                                k += 1.0;
                            }
                        }
                        1 => bar(r, arm * 2.0, t),
                        _ => {
                            bar(r, arm * 2.0, t);
                            bar(r, t, arm * 2.0);
                        }
                    }
                }
            }
        }
    }
}

/// Rút tiêu đề shell thành tên ngắn: đường dẫn chỉ giữ phần cuối.
pub fn short_title(title: &str) -> String {
    let title = title.trim().trim_end_matches(['/', '\\']);
    if title.is_empty() {
        return "shell".into();
    }
    let path_like = title.starts_with(['/', '~']) || title.get(1..3) == Some(":\\");
    if !path_like {
        return title.into();
    }
    let last = title.rsplit(['/', '\\']).next().unwrap_or(title);
    let lower = last.to_ascii_lowercase();
    let end = if lower.ends_with(".exe") { last.len() - 4 } else { last.len() };
    last[..end].into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_shortened() {
        assert_eq!(short_title("C:\\WINDOWS\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"), "powershell");
        assert_eq!(short_title("/home/a/du-an/"), "du-an");
        assert_eq!(short_title("vim main.rs"), "vim main.rs");
        assert_eq!(short_title(""), "shell");
    }

    #[test]
    fn hit_testing() {
        let bar = Bar { width: 800.0, height: 40.0, scale: 1.0, tabs: 2, lights: true, inset: 0.0 };
        assert_eq!(bar.hit(20.0, 20.0), Hit::Close);
        assert_eq!(bar.hit(60.0, 20.0), Hit::Maximize);
        assert_eq!(bar.hit(bar.tab_x(1) + 5.0, 20.0), Hit::Tab(1));
        assert_eq!(bar.hit(bar.tab_x(2) + 8.0, 20.0), Hit::NewTab);
        assert_eq!(bar.hit(770.0, 20.0), Hit::Settings);
        assert_eq!(bar.hit(700.0, 20.0), Hit::Drag);
    }
}
