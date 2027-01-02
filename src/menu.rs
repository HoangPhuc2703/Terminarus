//! Mục "Open in Terminarus" trong menu chuột phải của Explorer. Chỉ ghi cho
//! người dùng hiện tại (HKCU), không cần quyền quản trị.

/// Thư mục, khoảng trống trong thư mục, và ổ đĩa.
#[cfg(windows)]
const PLACES: [&str; 3] = [
    r"Software\Classes\Directory\shell\Terminarus",
    r"Software\Classes\Directory\Background\shell\Terminarus",
    r"Software\Classes\Drive\shell\Terminarus",
];

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[cfg(windows)]
pub fn register() -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
    let set = |key: &str, name: &str, value: &str| {
        let data = wide(value);
        // SAFETY: các chuỗi đều kết thúc bằng 0 và sống qua lời gọi.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        (status == 0).then_some(()).ok_or(format!("registry error {status} at {key}"))
    };
    for place in PLACES {
        set(place, "", "Open in Terminarus")?;
        set(place, "Icon", &exe)?;
        // "\." để đường dẫn gốc ổ đĩa ("D:\") không nuốt mất dấu ngoặc kép.
        set(&format!(r"{place}\command"), "", &format!("\"{exe}\" --cwd \"%V\\.\""))?;
    }
    Ok(())
}

#[cfg(windows)]
pub fn unregister() -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};
    for place in PLACES {
        // SAFETY: chuỗi kết thúc bằng 0; chỉ xoá khoá do chính mình tạo.
        let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(place).as_ptr()) };
        // 2 = không có khoá, coi như đã gỡ.
        if status != 0 && status != 2 {
            return Err(format!("registry error {status} at {place}"));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn register() -> Result<(), String> {
    Err("the file manager menu is only available on Windows for now".into())
}

#[cfg(not(windows))]
pub fn unregister() -> Result<(), String> {
    register()
}
