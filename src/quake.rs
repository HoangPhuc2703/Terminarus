//! Phím tắt toàn hệ thống để gọi cửa sổ trượt xuống. Hiện chỉ có trên Windows.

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

/// Phím tắt đang đăng ký; bỏ giá trị này đi là gỡ.
pub struct Hotkey {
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

#[cfg(not(windows))]
impl Hotkey {
    pub fn register(_: &str, _: impl Fn() + Send + 'static) -> Result<Self, String> {
        Err("quake.hotkey is only supported on Windows for now".into())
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
}
