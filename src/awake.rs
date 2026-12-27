//! Giữ máy không ngủ (màn hình vẫn được tắt). Bỏ giá trị này đi là trả lại.

#[cfg(windows)]
pub struct Awake;

#[cfg(windows)]
impl Awake {
    /// Phải gọi và huỷ trên cùng một luồng.
    pub fn start() -> Result<Self, String> {
        use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
        // SAFETY: chỉ đặt cờ nguồn điện cho luồng hiện tại.
        if unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) } == 0 {
            return Err("Windows refused to stay awake".into());
        }
        Ok(Self)
    }
}

#[cfg(windows)]
impl Drop for Awake {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS};
        // SAFETY: như trên.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

#[cfg(unix)]
pub struct Awake(std::process::Child);

#[cfg(unix)]
impl Awake {
    pub fn start() -> Result<Self, String> {
        let pid = std::process::id().to_string();
        let mut command;
        if cfg!(target_os = "macos") {
            command = std::process::Command::new("caffeinate");
            command.args(["-i", "-w", &pid]);
        } else {
            command = std::process::Command::new("systemd-inhibit");
            // Vòng chờ tự thoát khi Terminarus thoát.
            let watch = format!("while kill -0 {pid} 2>/dev/null; do sleep 5; done");
            command.args(["--what=sleep:idle", "--who=Terminarus", "--why=long-running work", "sh", "-c", &watch]);
        }
        command.spawn().map(Self).map_err(|e| format!("could not stay awake: {e}"))
    }
}

#[cfg(unix)]
impl Drop for Awake {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
