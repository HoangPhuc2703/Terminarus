//! Máy hai card đồ hoạ: xin Windows dùng card tiết kiệm điện.
//!
//! Card rời (NVIDIA) tốn thêm RAM và thường làm mất nền trong suốt của cửa sổ OpenGL.

/// Ghi mục "Graphics preference" của Windows cho chính file exe này,
/// chỉ khi người dùng chưa tự chọn. Phải gọi trước khi khởi tạo OpenGL.
#[cfg(windows)]
pub fn prefer_low_power() {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
    };

    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let Ok(exe) = std::env::current_exe() else { return };
    let key = wide("Software\\Microsoft\\DirectX\\UserGpuPreferences".as_ref());
    let name = wide(exe.as_os_str());
    let data = wide("GpuPreference=1;".as_ref());
    // SAFETY: mọi chuỗi đều kết thúc bằng 0 và còn sống trong suốt lời gọi.
    unsafe {
        let found = RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if found == ERROR_FILE_NOT_FOUND {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            );
        }
    }
}

#[cfg(not(windows))]
pub fn prefer_low_power() {}
