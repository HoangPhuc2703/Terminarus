//! Màn chào: các ký tự bay về ghép thành chữ TERMINARUS, kèm bảng thông tin.
//! Chỉ là lớp phủ, shell vẫn chạy phía sau.
use std::time::Instant;

use alacritty_terminal::vte::ansi::Rgb;

use crate::config::Theme;
use crate::font::Fonts;
use crate::layout::Rect;
use crate::render::Renderer;
use crate::view::{draw_text, mix};

const WORD: &str = "TERMINARUS";
/// Mọi mảnh đã về chỗ và chữ thông tin đã gõ xong.
const SETTLED: f32 = 1.9;
const HOLD: f32 = 4.5;
const FADE: f32 = 0.35;

/// Chữ 5x7, mỗi dòng là 5 bit.
fn letter(c: char) -> [u8; 7] {
    match c {
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'I' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x1F],
        'N' => [0x11, 0x19, 0x19, 0x15, 0x13, 0x13, 0x11],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        _ => [0; 7],
    }
}

/// Các ô được tô của cả từ: (cột, dòng).
fn pixels() -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for (i, c) in WORD.chars().enumerate() {
        for (row, bits) in letter(c).into_iter().enumerate() {
            for col in 0..5 {
                if bits & (0x10 >> col) != 0 {
                    out.push((i as u32 * 6 + col, row as u32));
                }
            }
        }
    }
    out
}

/// Số giả ngẫu nhiên 0..1, cố định theo hạt giống.
fn noise(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 13;
    (x % 10_000) as f32 / 10_000.0
}

pub struct Splash {
    started: Instant,
    dismissed: Option<f32>,
    info: Vec<(String, String)>,
    hint: &'static str,
}

impl Splash {
    pub fn new(info: Vec<(String, String)>, hint: &'static str) -> Self {
        Self { started: Instant::now(), dismissed: None, info, hint }
    }

    fn age(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }

    /// Người dùng gõ hoặc bấm: mờ dần ngay.
    pub fn dismiss(&mut self) {
        let now = self.age();
        self.dismissed.get_or_insert(now);
    }

    fn fade_start(&self) -> f32 {
        self.dismissed.unwrap_or(HOLD).min(HOLD)
    }

    pub fn done(&self) -> bool {
        self.age() >= self.fade_start() + FADE
    }

    /// Cần vẽ liên tục, hay chờ được tới lúc bắt đầu mờ.
    pub fn moving(&self) -> bool {
        self.age() < SETTLED || self.age() >= self.fade_start()
    }

    pub fn next_change(&self) -> Instant {
        self.started + std::time::Duration::from_secs_f32(self.fade_start())
    }

    pub fn draw(&self, r: &mut Renderer, fonts: &mut Fonts, theme: &Theme, area: Rect) {
        let t = self.age();
        let fade = 1.0 - ((t - self.fade_start()) / FADE).clamp(0.0, 1.0);
        r.fade = fade;
        r.rect(area.x, area.y, area.w, area.h, theme.bg, 0.96);

        let (cw, ch) = (fonts.cell_width, fonts.cell_height);
        let word_width = (WORD.len() * 6 - 1) as f32;
        let unit = (area.w * 0.86 / word_width).min(area.h * 0.3 / 7.0).min(ch * 0.85).floor().max(2.0);
        let info_height = (self.info.len() as f32 + 3.0) * ch;
        let block = unit * 7.0 + ch * 1.5 + info_height;
        let x0 = (area.x + (area.w - word_width * unit) / 2.0).round();
        let y0 = (area.y + ((area.h - block) / 2.0).max(ch * 0.5)).round();

        let deep = mix(theme.accent, theme.ansi[1], 0.55);
        // Nét chữ dày hơn ô lưới.
        let (bw, bh) = ((unit * 1.35).round(), (unit * 1.12).round());
        let pieces: Vec<_> = pixels()
            .into_iter()
            .enumerate()
            .map(|(i, (col, row))| {
                let seed = i as u32 * 4;
                let delay = col as f32 / word_width * 0.45 + noise(seed) * 0.2;
                let k = ((t - delay) / 0.65).clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - k).powi(3);
                let target = (x0 + col as f32 * unit, y0 + row as f32 * unit);
                let start = (area.x + noise(seed + 1) * area.w, area.y + noise(seed + 2) * area.h);
                let (x, y) = (start.0 + (target.0 - start.0) * eased, start.1 + (target.1 - start.1) * eased);
                let color: Rgb = mix(theme.accent, deep, row as f32 / 6.0);
                (seed, delay, k, eased, x, y, color)
            })
            .collect();

        // Quầng sáng: nhiều lớp rất mờ, loang dần ra ngoài.
        for &(_, _, k, _, x, y, color) in &pieces {
            let strength = k.powi(4);
            for (spread, alpha) in [(1.6, 0.012), (1.0, 0.018), (0.55, 0.028), (0.25, 0.045)] {
                let e = (unit * spread).round();
                r.round(x - e, y - e, bw + 2.0 * e, bh + 2.0 * e, e + 2.0, 0.0, color, alpha * strength);
            }
        }
        // Bóng đổ: mờ ở xa, rồi khối nổi sát chữ.
        let black = Rgb { r: 0, g: 0, b: 0 };
        let side = mix(deep, theme.bg, 0.55);
        for &(_, _, k, _, x, y, _) in &pieces {
            if k >= 1.0 {
                for step in [1.25, 1.0, 0.75] {
                    let o = (unit * step).round();
                    r.round(x + o, y + o, bw, bh, unit * 0.4, 0.0, black, 0.16);
                }
            }
        }
        for step in [0.45, 0.3, 0.15] {
            let o = (unit * step).round();
            for &(_, _, k, _, x, y, _) in &pieces {
                if k >= 1.0 {
                    r.rect(x + o, y + o, bw, bh, side, 1.0);
                }
            }
        }
        let white = Rgb { r: 255, g: 255, b: 255 };
        let shine = (unit * 0.16).round().max(1.0);
        for &(seed, delay, k, eased, x, y, color) in &pieces {
            if k >= 1.0 {
                r.rect(x, y, bw, bh, color, 1.0);
            } else if t >= delay * 0.3 {
                // Đang bay: là một ký tự đổi liên tục.
                let glyph = (33 + (noise(seed + (t * 16.0) as u32 * 97) * 93.0) as u8) as char;
                r.text_cell(fonts, glyph, true, false, x.round(), y.round(), 1.0, mix(theme.muted, color, eased));
            }
        }
        // Viền sáng ở cạnh trên của nét.
        for &(_, _, k, _, x, y, color) in &pieces {
            if k >= 1.0 && pieces.iter().all(|p| (p.4 - x).abs() > 0.5 || (p.5 - (y - unit)).abs() > 0.5) {
                r.rect(x, y, bw, shine, mix(color, white, 0.45), 1.0);
            }
        }

        // Bảng thông tin được "gõ" ra sau khi chữ đã ghép.
        let mut budget = ((t - 0.95).max(0.0) * 420.0) as usize;
        let key_width = self.info.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0) + 2;
        let value_width = self.info.iter().map(|(_, v)| v.chars().count()).max().unwrap_or(0);
        let x = (area.x + (area.w - (key_width + value_width) as f32 * cw) / 2.0).max(area.x + cw).round();
        let max = (((area.x + area.w - x) / cw) as usize).saturating_sub(1);
        let mut y = y0 + unit * 7.0 + (ch * 1.5).round();
        for (key, value) in &self.info {
            let key_part: String = key.chars().take(budget).collect();
            budget = budget.saturating_sub(key.chars().count());
            let value_part: String = value.chars().take(budget).collect();
            budget = budget.saturating_sub(value.chars().count());
            draw_text(r, fonts, &key_part, x, y, max, theme.accent, true);
            let vx = x + key_width as f32 * cw;
            draw_text(r, fonts, &value_part, vx, y, max.saturating_sub(key_width), theme.fg, false);
            y += ch;
        }

        if t > 1.5 {
            y += (ch * 0.6).round();
            for (i, color) in theme.ansi.iter().enumerate() {
                let (col, row) = ((i % 8) as f32, (i / 8) as f32);
                r.rect(x + col * cw * 2.0, y + row * ch * 0.7, cw * 2.0, (ch * 0.7).round(), *color, 1.0);
            }
            draw_text(r, fonts, self.hint, x + cw * 18.0, y + ch * 0.2, max.saturating_sub(18), theme.muted, false);
        }
        r.fade = 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_of_the_name_has_a_shape() {
        assert!(WORD.chars().all(|c| letter(c) != [0; 7]));
        assert!(pixels().iter().all(|&(x, y)| x < WORD.len() as u32 * 6 && y < 7));
    }

    #[test]
    fn dismissing_ends_the_splash_early() {
        let mut s = Splash::new(Vec::new(), "");
        assert!(!s.done() && s.moving());
        s.dismiss();
        std::thread::sleep(std::time::Duration::from_secs_f32(FADE + 0.05));
        assert!(s.done());
    }
}
