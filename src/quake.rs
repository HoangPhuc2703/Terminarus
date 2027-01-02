//! Phím tắt toàn hệ thống để gọi cửa sổ trượt xuống. Windows tự đăng ký;
//! Linux (X11) và macOS dùng thư viện global-hotkey.

/// (bổ trợ, mã phím ảo) theo quy ước của Windows.
pub fn parse(text: &str) -> Result<(u32, u32), String> {
    let lower = text.trim().to_ascii_lowercase();
    let mut parts: Vec<&str> = lower.split('+').collect();
    let key = parts.pop().unwrap_or_default();
    let mut mods = 0;
    for part in parts {
        mods |= match part {
            "alt" => 1,
            "ctrl" | "control" => 2,
            "shift" => 4,
            "win" | "super" => 8,
            other => return Err(format!("unknown modifier \"{other}\" in quake.hotkey")),
        };
    }
    let code = match key {
        "`" => Some(0xC0),
        "space" => Some(0x20),
        k if k.len() == 1 => k.chars().next().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase() as u32),
        k => k.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=12).contains(n)).map(|n| 0x6F + n),
    };
    let code = code.ok_or_else(|| format!("unknown key \"{key}\" in quake.hotkey"))?;
    // Không có Ctrl/Alt/Win thì sẽ chiếm mất một phím gõ bình thường.
    if mods & (1 | 2 | 8) == 0 {
        return Err("quake.hotkey needs ctrl, alt or win".into());
    }
    Ok((mods, code))
}

/// Tên phím theo chuẩn W3C, từ mã phím ảo mà `parse` trả về.
#[cfg(any(unix, test))]
fn code_name(code: u32) -> String {
    match code {
        0xC0 => "Backquote".into(),
        0x20 => "Space".into(),
        0x70..=0x7B => format!("F{}", code - 0x6F),
        0x30..=0x39 => format!("Digit{}", code - 0x30),
        _ => format!("Key{}", char::from_u32(code).unwrap_or('T')),
    }
}

/// Phím tắt đang đăng ký; bỏ giá trị này đi là gỡ.
pub struct Hotkey {
    #[cfg(unix)]
    manager: global_hotkey::GlobalHotKeyManager,
    #[cfg(unix)]
    key: global_hotkey::hotkey::HotKey,
    #[cfg(windows)]
    thread: u32,
    #[cfg(windows)]
    handle: Option<std::thread::JoinHandle<()>>,
}

#[cfg(windows)]
impl Hotkey {
    pub fn register(text: &str, pressed: impl Fn() + Send + 'static) -> Result<Self, String> {
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, PeekMessageW, MSG, PM_NOREMOVE, WM_HOTKEY};

        let (mods, code) = parse(text)?;
        let (ready, answer) = std::sync::mpsc::channel();
        // Phím tắt gắn với luồng đăng ký, nên mở riêng một luồng nhận tin.
        let handle = std::thread::spawn(move || {
            // SAFETY: MSG là cấu trúc thuần dữ liệu; mọi lời gọi ở cùng một luồng.
            unsafe {
                let mut message: MSG = std::mem::zeroed();
                // Tạo hàng đợi tin trước khi báo sẵn sàng.
                PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                let ok = RegisterHotKey(std::ptr::null_mut(), 1, mods | MOD_NOREPEAT, code) != 0;
                let _ = ready.send(ok.then(|| GetCurrentThreadId()));
                if !ok {
                    return;
                }
                while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                    if message.message == WM_HOTKEY {
                        pressed();
                    }
                }
                UnregisterHotKey(std::ptr::null_mut(), 1);
            }
        });
        match answer.recv() {
            Ok(Some(thread)) => Ok(Self { thread, handle: Some(handle) }),
            _ => Err(format!("the hotkey {text} is already used by another program")),
        }
    }
}

#[cfg(windows)]
impl Drop for Hotkey {
    fn drop(&mut self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
        // SAFETY: chỉ gửi tin thoát cho luồng của mình.
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(unix)]
impl Hotkey {
    pub fn register(text: &str, pressed: impl Fn() + Send + 'static) -> Result<Self, String> {
        use global_hotkey::hotkey::{Code, HotKey, Modifiers};
        use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
        use std::sync::Mutex;

        /// Thư viện chỉ cho đặt hàm xử lý một lần, nên giữ hàm hiện hành ở đây.
        static PRESSED: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

        let (mods, code) = parse(text)?;
        // Wayland không cho chương trình tự bắt phím toàn hệ thống.
        if cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return Err("quake.hotkey needs X11; Wayland does not let programs take global hotkeys".into());
        }
        let bits = [(1, Modifiers::ALT), (2, Modifiers::CONTROL), (4, Modifiers::SHIFT), (8, Modifiers::META)];
        let mods = bits.iter().filter(|(bit, _)| mods & bit != 0).fold(Modifiers::empty(), |all, (_, m)| all | *m);
        let name = code_name(code);
        let code: Code = name.parse().map_err(|_| format!("unknown key \"{name}\" in quake.hotkey"))?;

        *PRESSED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(pressed));
        GlobalHotKeyEvent::set_event_handler(Some(|event: GlobalHotKeyEvent| {
            if event.state == HotKeyState::Pressed {
                if let Some(pressed) = PRESSED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                    pressed();
                }
            }
        }));
        let manager = GlobalHotKeyManager::new().map_err(|e| format!("quake.hotkey: {e}"))?;
        let key = HotKey::new(Some(mods), code);
        manager.register(key).map_err(|e| format!("could not take the hotkey {text}: {e}"))?;
        Ok(Self { manager, key })
    }
}

#[cfg(unix)]
impl Drop for Hotkey {
    fn drop(&mut self) {
        let _ = self.manager.unregister(self.key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys() {
        assert_eq!(parse("ctrl+alt+t").unwrap(), (3, 'T' as u32));
        assert_eq!(parse("Win+`").unwrap(), (8, 0xC0));
        assert_eq!(parse("ctrl+f12").unwrap(), (2, 0x7B));
        assert!(parse("t").is_err());
        assert!(parse("shift+a").is_err());
        assert!(parse("ctrl+f13").is_err());
    }

    #[test]
    fn key_names() {
        let name = |text: &str| code_name(parse(text).unwrap().1);
        assert_eq!(name("win+`"), "Backquote");
        assert_eq!(name("ctrl+space"), "Space");
        assert_eq!(name("ctrl+f12"), "F12");
        assert_eq!(name("ctrl+7"), "Digit7");
        assert_eq!(name("ctrl+alt+t"), "KeyT");
    }
}
