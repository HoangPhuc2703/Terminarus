//! Âm báo: tiếng sẵn có của hệ điều hành, hoặc file người dùng chọn.
//!
//! `sound` là "default", "off" hoặc đường dẫn file WAV/MP3.
use std::path::Path;

pub fn is_sound(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["wav", "mp3"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Phát ở luồng khác, không chặn giao diện.
pub fn play(sound: &str) {
    if sound == "off" {
        return;
    }
    let file = (sound != "default").then(|| sound.to_string());
    std::thread::spawn(move || {
        // File đã bị xoá hay đổi chỗ thì dùng tiếng mặc định.
        match file.filter(|f| Path::new(f).is_file()) {
            Some(f) => play_file(&f),
            None => play_default(),
        }
    });
}

#[cfg(windows)]
fn play_default() {
    use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;
    // SAFETY: hàm chỉ nhận một mã loại âm.
    unsafe { MessageBeep(MB_ICONASTERISK) };
}

#[cfg(windows)]
fn play_file(path: &str) {
    use windows_sys::Win32::Media::Multimedia::mciSendStringW;
    // Đường dẫn Windows không chứa được dấu nháy kép, nên không chen được lệnh.
    let run = |command: String| {
        let wide: Vec<u16> = command.encode_utf16().chain([0]).collect();
        // SAFETY: chuỗi kết thúc bằng 0; không xin trả kết quả.
        unsafe { mciSendStringW(wide.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut()) }
    };
    if path.contains('"') || run(format!("open \"{path}\" type mpegvideo alias tnbell")) != 0 {
        return play_default();
    }
    // Bí danh thuộc về luồng này nên phải chờ phát xong rồi mới đóng.
    run("play tnbell wait".into());
    run("close tnbell".into());
}

#[cfg(not(windows))]
fn play_default() {
    play_file(if cfg!(target_os = "macos") {
        "/System/Library/Sounds/Glass.aiff"
    } else {
        "/usr/share/sounds/freedesktop/stereo/complete.oga"
    });
}

#[cfg(not(windows))]
fn play_file(path: &str) {
    use std::process::{Command, Stdio};
    let players: &[&str] = if cfg!(target_os = "macos") { &["afplay"] } else { &["paplay", "pw-play", "aplay"] };
    for player in players {
        let quiet = Command::new(player).arg(path).stdout(Stdio::null()).stderr(Stdio::null()).status();
        if quiet.is_ok_and(|s| s.success()) {
            return;
        }
    }
}
