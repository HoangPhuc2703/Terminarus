//! Hộp thoại chọn ảnh của hệ điều hành. Hàm chặn cho tới khi người dùng đóng hộp thoại,
//! nên gọi ở luồng riêng.
use std::path::PathBuf;

/// `owner`: cửa sổ cha trên Windows (0 nếu không có). Trả về None khi người dùng bấm huỷ.
#[cfg(windows)]
pub fn pick_picture(owner: isize, title: &str) -> Result<Option<PathBuf>, String> {
    pick(owner, title, "JPG, PNG", &["jpg", "jpeg", "png"])
}

#[cfg(windows)]
pub fn pick_sound(owner: isize, title: &str) -> Result<Option<PathBuf>, String> {
    pick(owner, title, "WAV, MP3", &["wav", "mp3"])
}

#[cfg(windows)]
fn pick(owner: isize, title: &str, kind: &str, extensions: &[&str]) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let title = wide(title);
    // Cặp "tên\0mẫu\0", kết thúc bằng thêm một số 0.
    let patterns: Vec<String> = extensions.iter().map(|e| format!("*.{e}")).collect();
    let filter = wide(&format!("{kind}\0{}\0", patterns.join(";")));
    let mut file = vec![0u16; 4096];
    // SAFETY: cấu trúc toàn số 0 là hợp lệ; các con trỏ sống suốt lời gọi.
    unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner as _;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) == 0 {
            return match CommDlgExtendedError() {
                0 => Ok(None),
                code => Err(format!("file dialog failed (code {code})")),
            };
        }
    }
    let end = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Ok(Some(std::ffi::OsString::from_wide(&file[..end]).into()))
}

#[cfg(not(windows))]
pub fn pick_picture(_owner: isize, title: &str) -> Result<Option<PathBuf>, String> {
    pick(title, "public.jpeg\", \"public.png", "JPG, PNG", &["jpg", "jpeg", "png"])
}

#[cfg(not(windows))]
pub fn pick_sound(_owner: isize, title: &str) -> Result<Option<PathBuf>, String> {
    pick(title, "public.audio", "WAV, MP3", &["wav", "mp3"])
}

#[cfg(not(windows))]
fn pick(title: &str, mac_types: &str, kind: &str, extensions: &[&str]) -> Result<Option<PathBuf>, String> {
    use std::process::Command;
    let lower: Vec<String> = extensions.iter().map(|e| format!("*.{e}")).collect();
    let both: Vec<String> = lower.iter().cloned().chain(lower.iter().map(|p| p.to_uppercase())).collect();
    // Tiêu đề là chuỗi cố định của chương trình, không phải dữ liệu từ ngoài.
    let commands: Vec<(&str, Vec<String>)> = if cfg!(target_os = "macos") {
        let script = format!("POSIX path of (choose file of type {{\"{mac_types}\"}} with prompt \"{title}\")");
        vec![("osascript", vec!["-e".into(), script])]
    } else {
        vec![
            ("zenity", vec!["--file-selection".into(), format!("--title={title}"), format!("--file-filter={kind} | {}", both.join(" "))]),
            ("kdialog", vec!["--title".into(), title.into(), "--getopenfilename".into(), ".".into(), lower.join(" ")]),
        ]
    };
    for (program, args) in commands {
        // Không có chương trình này thì thử cái kế tiếp.
        let Ok(output) = Command::new(program).args(args).output() else { continue };
        let path = String::from_utf8_lossy(&output.stdout).trim_end_matches(['\r', '\n']).to_string();
        return Ok((output.status.success() && !path.is_empty()).then(|| path.into()));
    }
    Err("no file dialog found (install zenity or kdialog)".into())
}
