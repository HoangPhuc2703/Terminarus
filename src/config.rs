//! Cấu hình người dùng (terminarus.toml).
use std::collections::HashMap;
use std::path::PathBuf;

use alacritty_terminal::vte::ansi::Rgb;
use serde::Deserialize;

#[derive(Deserialize, Clone, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub font: FontConfig,
    pub window: WindowConfig,
    pub cursor: CursorConfig,
    pub scrollback: Scrollback,
    pub shell: ShellConfig,
    pub tab_bar: TabBarConfig,
    pub selection: SelectionConfig,
    pub theme: String,
    pub colors: ColorOverrides,
    pub background: BackgroundConfig,
    pub control: ControlConfig,
    pub notify: NotifyConfig,
    pub quake: QuakeConfig,
    /// Shell để chọn khi mở tab; để trống thì tự tìm.
    pub profiles: Vec<crate::profiles::Profile>,
    pub keys: HashMap<String, String>,
}

/// Gọi cửa sổ trượt xuống bằng phím tắt toàn hệ thống.
#[derive(Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct QuakeConfig {
    /// Ví dụ "ctrl+alt+t"; để trống = tắt.
    pub hotkey: String,
    /// Phần chiều cao màn hình, 0.2 - 1.
    pub height: f32,
}

impl Default for QuakeConfig {
    fn default() -> Self {
        Self { hotkey: String::new(), height: 0.5 }
    }
}

/// Báo khi người dùng đang nhìn chỗ khác.
#[derive(Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct NotifyConfig {
    /// Chuông của chương trình.
    pub bell: bool,
    /// Lệnh chạy lâu hơn ngần này giây thì báo khi xong; 0 = tắt.
    pub after: u64,
    /// "default" | "off" | đường dẫn file WAV/MP3.
    pub sound: String,
}

impl Default for NotifyConfig {
    fn default() -> Self {
        Self { bell: true, after: 10, sound: "default".into() }
    }
}

/// Cho chương trình khác (agent AI, script) làm việc với các ô.
#[derive(Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct ControlConfig {
    /// "off" | "read" | "full"
    pub access: String,
}

impl Default for ControlConfig {
    fn default() -> Self {
        Self { access: "off".into() }
    }
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct BackgroundConfig {
    /// Đường dẫn ảnh JPG/PNG; để trống = không có ảnh.
    pub image: String,
    /// "cover" | "contain" | "tile"
    pub fit: String,
    /// 0 = giữ nguyên, 1 = tối hẳn (theo màu nền của theme).
    pub dim: f32,
    pub blur: f32,
}

impl Default for BackgroundConfig {
    fn default() -> Self {
        Self { image: String::new(), fit: "cover".into(), dim: 0.55, blur: 0.0 }
    }
}

#[derive(Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct FontConfig {
    pub family: String,
    pub size: f32,
    pub line_height: f32,
    /// Ghép ký hiệu như -> và != nếu font hỗ trợ.
    pub ligatures: bool,
}

impl Default for FontConfig {
    fn default() -> Self {
        Self { family: String::new(), size: 12.0, line_height: 1.1, ligatures: true }
    }
}

#[derive(Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct WindowConfig {
    pub columns: u16,
    pub rows: u16,
    pub padding: f32,
    pub opacity: f32,
    /// Nền kính mờ (Acrylic trên Windows 11, blur trên macOS/KDE).
    pub blur: bool,
    /// "glass": một thanh kính duy nhất; "native": khung của hệ điều hành.
    pub titlebar: String,
    /// Windows: "low-power" (card tích hợp) hoặc "auto".
    pub gpu: String,
    /// Màn chào khi mở.
    pub splash: bool,
    /// Hỏi lại trước khi đóng ô, tab hoặc cửa sổ.
    pub confirm_close: bool,
    /// Mở lại tab, khung và thư mục của lần trước.
    pub restore_session: bool,
    /// Ngôn ngữ màn chào: "en" | "vi".
    pub language: String,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self { columns: 110, rows: 30, padding: 12.0, opacity: 0.78, blur: true, titlebar: "glass".into(), gpu: "low-power".into(), splash: true, confirm_close: true, restore_session: true, language: "en".into() }
    }
}

#[derive(Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct CursorConfig {
    /// "block" | "beam" | "underline"
    pub shape: String,
    pub blink: bool,
    /// Con trỏ trượt mượt giữa các vị trí.
    pub smooth: bool,
    /// Vệt đuổi theo khi con trỏ nhảy xa.
    pub trail: bool,
}

impl Default for CursorConfig {
    fn default() -> Self {
        Self { shape: "block".into(), blink: false, smooth: true, trail: true }
    }
}

#[derive(Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct Scrollback {
    pub lines: usize,
}

impl Default for Scrollback {
    fn default() -> Self {
        Self { lines: 5000 }
    }
}

#[derive(Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct ShellConfig {
    pub program: String,
    pub args: Vec<String>,
    pub working_directory: String,
    /// Tab và ô mới mở ở thư mục của ô đang chọn.
    pub inherit_directory: bool,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self { program: String::new(), args: Vec::new(), working_directory: String::new(), inherit_directory: true }
    }
}

#[derive(Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct TabBarConfig {
    pub always_show: bool,
}

impl Default for TabBarConfig {
    fn default() -> Self {
        Self { always_show: true }
    }
}

#[derive(Deserialize, Clone, Default)]
#[serde(default, deny_unknown_fields)]
pub struct SelectionConfig {
    pub copy_on_select: bool,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default, deny_unknown_fields)]
pub struct ColorOverrides {
    pub foreground: Option<String>,
    pub background: Option<String>,
    pub cursor: Option<String>,
    pub selection: Option<String>,
    pub accent: Option<String>,
    /// 8 màu thường rồi 8 màu sáng.
    pub ansi: Option<Vec<String>>,
}

#[derive(Clone)]
pub struct Theme {
    pub fg: Rgb,
    pub bg: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
    pub accent: Rgb,
    pub bar: Rgb,
    pub muted: Rgb,
    pub ansi: [Rgb; 16],
}

const fn rgb(v: u32) -> Rgb {
    Rgb { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8 }
}

fn preset(name: &str) -> Option<Theme> {
    // fg, bg, cursor, selection, accent, bar, muted, 16 màu ANSI
    let v: [u32; 23] = match name {
        "" | "terminarus" => [
            0xd8dee9, 0x0f1117, 0xf2b866, 0x2c3a55, 0xf2b866, 0x0a0c10, 0x6b7385,
            0x1b1e27, 0xf0717b, 0x9ccf7f, 0xf2b866, 0x74a8f5, 0xc79bf0, 0x62c8cf, 0xc5cbd8,
            0x4a5163, 0xff8b94, 0xb4e397, 0xffcd85, 0x93bdff, 0xdab5ff, 0x84e0e6, 0xf2f4f8,
        ],
        "catppuccin-mocha" => [
            0xcdd6f4, 0x1e1e2e, 0xf5e0dc, 0x45475a, 0xcba6f7, 0x181825, 0x7f849c,
            0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de,
            0x585b70, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8,
        ],
        "tokyo-night" => [
            0xc0caf5, 0x1a1b26, 0xc0caf5, 0x283457, 0x7aa2f7, 0x16161e, 0x565f89,
            0x15161e, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6,
            0x414868, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5,
        ],
        "gruvbox" => [
            0xebdbb2, 0x282828, 0xebdbb2, 0x504945, 0xfabd2f, 0x1d2021, 0x928374,
            0x282828, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984,
            0x928374, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2,
        ],
        "light" => [
            0x2e3440, 0xfafafa, 0x2e3440, 0xcfdcf5, 0x2f6fd0, 0xececee, 0x7b8291,
            0x2e3440, 0xc0392b, 0x2f7d32, 0x9a6700, 0x2f6fd0, 0x8e44ad, 0x0f7b8a, 0xb8bcc4,
            0x6b7280, 0xd64545, 0x3a9140, 0xb57c00, 0x3f83e8, 0xa35bc4, 0x1597a8, 0xd8dbe0,
        ],
        _ => return None,
    };
    let mut ansi = [rgb(0); 16];
    for (i, c) in ansi.iter_mut().enumerate() {
        *c = rgb(v[7 + i]);
    }
    Some(Theme {
        fg: rgb(v[0]),
        bg: rgb(v[1]),
        cursor: rgb(v[2]),
        selection: rgb(v[3]),
        accent: rgb(v[4]),
        bar: rgb(v[5]),
        muted: rgb(v[6]),
        ansi,
    })
}

fn parse_hex(s: &str) -> Result<Rgb, String> {
    let h = s.strip_prefix('#').unwrap_or(s);
    match u32::from_str_radix(h, 16) {
        Ok(v) if h.len() == 6 => Ok(rgb(v)),
        _ => Err(format!("invalid colour \"{s}\" (expected #rrggbb)")),
    }
}

impl Config {
    pub fn theme(&self) -> Result<Theme, String> {
        let mut t = preset(&self.theme).ok_or_else(|| {
            format!("unknown theme \"{}\" (terminarus, catppuccin-mocha, tokyo-night, gruvbox, light)", self.theme)
        })?;
        let c = &self.colors;
        for (src, dst) in [
            (&c.foreground, &mut t.fg),
            (&c.background, &mut t.bg),
            (&c.cursor, &mut t.cursor),
            (&c.selection, &mut t.selection),
            (&c.accent, &mut t.accent),
        ] {
            if let Some(s) = src {
                *dst = parse_hex(s)?;
            }
        }
        if let Some(list) = &c.ansi {
            if list.len() > 16 {
                return Err("colors.ansi takes at most 16 colours".into());
            }
            for (i, s) in list.iter().enumerate() {
                t.ansi[i] = parse_hex(s)?;
            }
        }
        Ok(t)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let cfg: Config = toml::from_str(text).map_err(|e| {
            let line = e.span().map(|s| text[..s.start.min(text.len())].lines().count().max(1));
            match line {
                Some(n) => format!("dong {n}: {}", e.message()),
                None => e.message().to_string(),
            }
        })?;
        cfg.theme()?;
        if !["en", "vi"].contains(&cfg.window.language.as_str()) {
            return Err("window.language must be \"en\" or \"vi\"".into());
        }
        if !["off", "read", "full"].contains(&cfg.control.access.as_str()) {
            return Err("control.access must be \"off\", \"read\" or \"full\"".into());
        }
        if !cfg.quake.hotkey.trim().is_empty() {
            crate::quake::parse(&cfg.quake.hotkey)?;
        }
        let b = &cfg.background;
        if !["cover", "contain", "tile"].contains(&b.fit.as_str()) {
            return Err(format!("background.fit must be cover, contain or tile, not \"{}\"", b.fit));
        }
        if !(0.0..=1.0).contains(&b.dim) || !(0.0..=50.0).contains(&b.blur) {
            return Err("background.dim must be in 0..1 and background.blur in 0..50".into());
        }
        crate::keys::Keymap::new(&cfg.keys)?;
        Ok(cfg)
    }

    /// Đọc file; chưa có file thì dùng mặc định.
    pub fn load(path: &PathBuf) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(text.trim_start_matches('\u{feff}')),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn default_path() -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("terminarus").join("terminarus.toml")
    }
}

pub const SAMPLE: &str = include_str!("../terminarus.example.toml");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_config_is_valid() {
        Config::parse(SAMPLE).map(|_| ()).unwrap();
    }

    #[test]
    fn errors_name_the_line() {
        let err = Config::parse("theme = \"light\"\n[font]\nsize = \"to\"\n").err().unwrap();
        assert!(err.starts_with("dong 3"), "{err}");
    }

    #[test]
    fn rejects_unknown_theme_and_colour() {
        assert!(Config::parse("theme = \"khong-co\"").is_err());
        assert!(Config::parse("[colors]\nbackground = \"xanh\"").is_err());
    }
}
