//! Phím tắt và mã hoá phím gửi cho shell.
use std::collections::HashMap;

use alacritty_terminal::term::TermMode;
use winit::keyboard::{Key, ModifiersState, NamedKey};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    NewTab,
    ClosePane,
    NextTab,
    PrevTab,
    Tab(usize),
    SplitRight,
    SplitDown,
    FocusNext,
    Copy,
    Paste,
    CopyOrInterrupt,
    FontBigger,
    FontSmaller,
    FontReset,
    ScrollPageUp,
    ScrollPageDown,
    ScrollTop,
    ScrollBottom,
    Fullscreen,
    OpenConfig,
    ClearBackground,
    ChooseBackground,
    Search,
    ZoomPane,
    KeepAwake,
    ProfileMenu,
    RenameTab,
    CopyMode,
    PrevPrompt,
    NextPrompt,
    CopyOutput,
    Settings,
    NewWindow,
    DetachTab,
}

fn action(name: &str) -> Result<Option<Action>, String> {
    use Action::*;
    Ok(Some(match name {
        "none" => return Ok(None),
        "new_tab" => NewTab,
        "close_pane" => ClosePane,
        "next_tab" => NextTab,
        "prev_tab" => PrevTab,
        "split_right" => SplitRight,
        "split_down" => SplitDown,
        "focus_next" => FocusNext,
        "copy" => Copy,
        "paste" => Paste,
        "copy_or_interrupt" => CopyOrInterrupt,
        "font_bigger" => FontBigger,
        "font_smaller" => FontSmaller,
        "font_reset" => FontReset,
        "scroll_page_up" => ScrollPageUp,
        "scroll_page_down" => ScrollPageDown,
        "scroll_top" => ScrollTop,
        "scroll_bottom" => ScrollBottom,
        "fullscreen" => Fullscreen,
        "open_config" => OpenConfig,
        "clear_background" => ClearBackground,
        "choose_background" => ChooseBackground,
        "search" => Search,
        "zoom_pane" => ZoomPane,
        "keep_awake" => KeepAwake,
        "profile_menu" => ProfileMenu,
        "rename_tab" => RenameTab,
        "copy_mode" => CopyMode,
        "prev_prompt" => PrevPrompt,
        "next_prompt" => NextPrompt,
        "copy_output" => CopyOutput,
        "settings" => Settings,
        "new_window" => NewWindow,
        "detach_tab" => DetachTab,
        _ => match name.strip_prefix("tab_").and_then(|n| n.parse::<usize>().ok()) {
            Some(n @ 1..=9) => Tab(n - 1),
            _ => return Err(format!("unknown action \"{name}\"")),
        },
    }))
}

/// Tên chuẩn: "ctrl+alt+shift+super+phim".
fn chord(ctrl: bool, alt: bool, shift: bool, sup: bool, key: &str) -> String {
    let mut s = String::new();
    for (on, name) in [(ctrl, "ctrl+"), (alt, "alt+"), (shift, "shift+"), (sup, "super+")] {
        if on {
            s.push_str(name);
        }
    }
    s.push_str(key);
    s
}

fn normalize(text: &str) -> Result<String, String> {
    let lower = text.trim().to_lowercase();
    // "ctrl++" nghĩa là phím "+".
    let (mods, key) = match lower.strip_suffix("++") {
        Some(m) => (m.to_string(), "+".to_string()),
        None => match lower.rsplit_once('+') {
            Some((m, k)) => (m.to_string(), k.to_string()),
            None => (String::new(), lower.clone()),
        },
    };
    let (mut ctrl, mut alt, mut shift, mut sup) = (false, false, false, false);
    for m in mods.split('+').filter(|m| !m.is_empty()) {
        match m {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            "super" | "cmd" | "win" => sup = true,
            _ => return Err(format!("unknown modifier \"{m}\" in \"{text}\"")),
        }
    }
    if key.is_empty() {
        return Err(format!("missing key in \"{text}\""));
    }
    Ok(chord(ctrl, alt, shift, sup, &key))
}

fn key_name(key: &Key) -> Option<String> {
    Some(match key {
        Key::Character(c) => c.to_lowercase(),
        Key::Named(n) => match n {
            NamedKey::ArrowUp => "up".into(),
            NamedKey::ArrowDown => "down".into(),
            NamedKey::ArrowLeft => "left".into(),
            NamedKey::ArrowRight => "right".into(),
            other => format!("{other:?}").to_lowercase(),
        },
        _ => return None,
    })
}

pub struct Keymap(HashMap<String, Action>);

impl Keymap {
    pub fn new(user: &HashMap<String, String>) -> Result<Self, String> {
        let mut map = HashMap::new();
        let mut defaults: Vec<(&str, &str)> = vec![
            ("ctrl+shift+t", "new_tab"),
            ("ctrl+shift+w", "close_pane"),
            ("ctrl+tab", "next_tab"),
            ("ctrl+shift+tab", "prev_tab"),
            ("ctrl+shift+e", "split_right"),
            ("ctrl+shift+o", "split_down"),
            ("ctrl+shift+n", "focus_next"),
            ("ctrl+shift+c", "copy"),
            ("ctrl+shift+v", "paste"),
            ("ctrl+=", "font_bigger"),
            ("ctrl+-", "font_smaller"),
            ("ctrl+0", "font_reset"),
            ("shift+pageup", "scroll_page_up"),
            ("shift+pagedown", "scroll_page_down"),
            ("shift+home", "scroll_top"),
            ("shift+end", "scroll_bottom"),
            ("f11", "fullscreen"),
            ("ctrl+,", "open_config"),
            ("ctrl+shift+b", "clear_background"),
            ("ctrl+shift+i", "choose_background"),
            ("ctrl+shift+f", "search"),
            ("ctrl+shift+z", "zoom_pane"),
            ("ctrl+shift+k", "keep_awake"),
            ("ctrl+shift+l", "profile_menu"),
            ("ctrl+shift+r", "rename_tab"),
            ("ctrl+shift+space", "copy_mode"),
            ("ctrl+shift+up", "prev_prompt"),
            ("ctrl+shift+down", "next_prompt"),
            ("ctrl+shift+g", "copy_output"),
            ("ctrl+shift+s", "settings"),
            ("ctrl+shift+m", "new_window"),
            ("ctrl+shift+d", "detach_tab"),
        ];
        if cfg!(windows) {
            defaults.extend([("ctrl+v", "paste"), ("ctrl+c", "copy_or_interrupt")]);
        }
        if cfg!(target_os = "macos") {
            defaults.extend([
                ("super+t", "new_tab"),
                ("super+n", "new_window"),
                ("super+w", "close_pane"),
                ("super+c", "copy"),
                ("super+v", "paste"),
                ("super+d", "split_right"),
                ("super+shift+d", "split_down"),
                ("super+f", "search"),
            ]);
        }
        let tabs: Vec<(String, String)> =
            (1..=9).map(|n| (format!("alt+{n}"), format!("tab_{n}"))).collect();
        for (k, v) in defaults.iter().map(|(k, v)| (*k, *v)).chain(tabs.iter().map(|(k, v)| (k.as_str(), v.as_str()))) {
            if let Some(a) = action(v)? {
                map.insert(normalize(k)?, a);
            }
        }
        for (k, v) in user {
            let k = normalize(k)?;
            match action(v)? {
                Some(a) => map.insert(k, a),
                None => map.remove(&k),
            };
        }
        Ok(Self(map))
    }

    pub fn lookup(&self, key: &Key, mods: ModifiersState) -> Option<Action> {
        let name = key_name(key)?;
        let k = chord(mods.control_key(), mods.alt_key(), mods.shift_key(), mods.super_key(), &name);
        self.0.get(&k).copied()
    }
}

/// Đổi một phím thành chuỗi byte theo chuẩn xterm.
pub fn encode(key: &Key, base: &Key, text: Option<&str>, mods: ModifiersState, mode: TermMode) -> Option<Vec<u8>> {
    let (ctrl, alt, shift) = (mods.control_key(), mods.alt_key(), mods.shift_key());
    let m = 1 + shift as u8 + 2 * alt as u8 + 4 * ctrl as u8;
    let app = mode.contains(TermMode::APP_CURSOR);

    if mode.intersects(TermMode::DISAMBIGUATE_ESC_CODES | TermMode::REPORT_ALL_KEYS_AS_ESC) {
        if let Some(bytes) = kitty(key, base, text, mods, mode) {
            return Some(bytes);
        }
    } else if matches!(key, Key::Named(NamedKey::Enter)) && shift && !ctrl && !alt {
        return Some(shift_enter(mode, cfg!(windows)).to_vec());
    }

    let cursor = |c: char| {
        if m > 1 {
            format!("\x1b[1;{m}{c}")
        } else if app {
            format!("\x1bO{c}")
        } else {
            format!("\x1b[{c}")
        }
    };
    let tilde = |n: u8| if m > 1 { format!("\x1b[{n};{m}~") } else { format!("\x1b[{n}~") };
    let fkey = |c: char| if m > 1 { format!("\x1b[1;{m}{c}") } else { format!("\x1bO{c}") };
    let esc = |mut v: Vec<u8>| {
        if alt {
            v.insert(0, 0x1b);
        }
        v
    };

    if let Key::Named(named) = key {
        use NamedKey::*;
        let seq = match named {
            Enter => return Some(esc(vec![b'\r'])),
            Backspace => return Some(esc(vec![if ctrl { 0x08 } else { 0x7f }])),
            Tab if shift => "\x1b[Z".into(),
            Tab => return Some(esc(vec![b'\t'])),
            Escape => return Some(esc(vec![0x1b])),
            Space if ctrl => return Some(esc(vec![0])),
            Space => return Some(esc(vec![b' '])),
            ArrowUp => cursor('A'),
            ArrowDown => cursor('B'),
            ArrowRight => cursor('C'),
            ArrowLeft => cursor('D'),
            Home => cursor('H'),
            End => cursor('F'),
            Insert => tilde(2),
            Delete => tilde(3),
            PageUp => tilde(5),
            PageDown => tilde(6),
            F1 => fkey('P'),
            F2 => fkey('Q'),
            F3 => fkey('R'),
            F4 => fkey('S'),
            F5 => tilde(15),
            F6 => tilde(17),
            F7 => tilde(18),
            F8 => tilde(19),
            F9 => tilde(20),
            F10 => tilde(21),
            F11 => tilde(23),
            F12 => tilde(24),
            _ => return None,
        };
        return Some(seq.into_bytes());
    }

    // AltGr trên Windows báo là Ctrl+Alt nhưng vẫn sinh ký tự: gửi ký tự đó.
    let alt_gr = cfg!(windows) && ctrl && alt && text.is_some_and(|t| !t.chars().any(char::is_control));
    if ctrl && !alt_gr {
        let Key::Character(c) = base else { return None };
        let c = c.chars().next()?;
        let byte = match c.to_ascii_lowercase() {
            l @ 'a'..='z' => l as u8 - b'a' + 1,
            '[' | '3' => 27,
            '\\' | '4' => 28,
            ']' | '5' => 29,
            '6' => 30,
            '/' | '7' => 31,
            '2' => 0,
            _ => return None,
        };
        return Some(esc(vec![byte]));
    }
    let text = text?;
    if text.is_empty() {
        return None;
    }
    let bytes = text.as_bytes().to_vec();
    Some(if alt_gr { bytes } else { esc(bytes) })
}

/// Shift+Enter cho chương trình không dùng giao thức Kitty. Không có một mã
/// nào dùng được cho mọi chương trình:
/// - Giao diện kiểu Claude Code bật "bracketed paste" và hiểu ESC CR là xuống dòng.
/// - PSReadLine qua ConPTY chỉ nhận sự kiện phím Windows (win32-input-mode).
fn shift_enter(mode: TermMode, windows: bool) -> &'static [u8] {
    if mode.contains(TermMode::BRACKETED_PASTE) {
        b"\x1b\r"
    } else if windows {
        b"\x1b[13;28;13;1;16;1_\x1b[13;28;13;0;16;1_"
    } else {
        b"\r"
    }
}

/// Giao thức bàn phím Kitty, mức phân biệt phím: chương trình đã yêu cầu thì
/// phím kèm Ctrl/Alt/Super được gửi dạng `CSI mã;bổ-trợ u`. Trả về None cho
/// những phím vẫn gửi theo kiểu xterm.
fn kitty(key: &Key, base: &Key, text: Option<&str>, mods: ModifiersState, mode: TermMode) -> Option<Vec<u8>> {
    let all = mode.contains(TermMode::REPORT_ALL_KEYS_AS_ESC);
    let m = 1
        + mods.shift_key() as u8
        + 2 * mods.alt_key() as u8
        + 4 * mods.control_key() as u8
        + 8 * mods.super_key() as u8;
    let code = |n: u32| Some(if m > 1 { format!("\x1b[{n};{m}u") } else { format!("\x1b[{n}u") }.into_bytes());
    if let Key::Named(named) = key {
        return match named {
            NamedKey::Escape => code(27),
            NamedKey::Enter if m > 1 || all => code(13),
            NamedKey::Tab if m > 1 || all => code(9),
            NamedKey::Backspace if m > 1 || all => code(127),
            NamedKey::Space if m > 2 || all => code(32),
            _ => None,
        };
    }
    // AltGr trên Windows: Ctrl+Alt nhưng vẫn ra ký tự.
    let alt_gr = cfg!(windows)
        && mods.control_key()
        && mods.alt_key()
        && text.is_some_and(|t| !t.chars().any(char::is_control));
    let chord = mods.control_key() || mods.alt_key() || mods.super_key();
    if alt_gr || !(chord || all) {
        return None;
    }
    let Key::Character(c) = base else { return None };
    code(c.chars().next()?.to_lowercase().next()? as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(s: &str) -> Key {
        Key::Character(s.into())
    }

    #[test]
    fn default_and_user_bindings() {
        let user = HashMap::from([
            ("Ctrl+Shift+T".to_string(), "none".to_string()),
            ("ctrl++".to_string(), "font_bigger".to_string()),
        ]);
        let map = Keymap::new(&user).unwrap();
        let cs = ModifiersState::CONTROL | ModifiersState::SHIFT;
        assert_eq!(map.lookup(&ch("t"), cs), None);
        assert_eq!(map.lookup(&ch("e"), cs), Some(Action::SplitRight));
        assert_eq!(map.lookup(&ch("+"), ModifiersState::CONTROL), Some(Action::FontBigger));
        assert!(Keymap::new(&HashMap::from([("ctrl+x".into(), "bay".into())])).is_err());
    }

    #[test]
    fn shift_enter_depends_on_the_program() {
        assert_eq!(shift_enter(TermMode::BRACKETED_PASTE, true), b"\x1b\r");
        assert!(shift_enter(TermMode::empty(), true).starts_with(b"\x1b[13;28;13;1;16"));
        assert_eq!(shift_enter(TermMode::empty(), false), b"\r");
    }

    #[test]
    fn kitty_protocol_when_asked() {
        let mode = TermMode::DISAMBIGUATE_ESC_CODES;
        let enter = Key::Named(NamedKey::Enter);
        let send = |key: &Key, text, mods| encode(key, key, text, mods, mode).unwrap();
        assert_eq!(send(&enter, None, ModifiersState::SHIFT), b"\x1b[13;2u");
        assert_eq!(send(&enter, None, ModifiersState::empty()), b"\r");
        assert_eq!(send(&ch("c"), None, ModifiersState::CONTROL), b"\x1b[99;5u");
        assert_eq!(send(&Key::Named(NamedKey::Escape), None, ModifiersState::empty()), b"\x1b[27u");
        assert_eq!(send(&ch("a"), Some("a"), ModifiersState::empty()), b"a");
    }

    #[test]
    fn encodes_like_xterm() {
        let none = ModifiersState::empty();
        let up = Key::Named(NamedKey::ArrowUp);
        assert_eq!(encode(&up, &up, None, none, TermMode::empty()).unwrap(), b"\x1b[A");
        assert_eq!(encode(&up, &up, None, none, TermMode::APP_CURSOR).unwrap(), b"\x1bOA");
        assert_eq!(encode(&up, &up, None, ModifiersState::CONTROL, TermMode::empty()).unwrap(), b"\x1b[1;5A");
        assert_eq!(encode(&ch("d"), &ch("d"), None, ModifiersState::CONTROL, TermMode::empty()).unwrap(), [4]);
        assert_eq!(encode(&ch("ệ"), &ch("e"), Some("ệ"), none, TermMode::empty()).unwrap(), "ệ".as_bytes());
    }
}
