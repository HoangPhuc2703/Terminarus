//! Lưu và mở lại cửa sổ, tab, khung chia và thư mục.
use std::fs::File;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::profiles::Profile;

#[derive(Serialize, Deserialize, Default)]
pub struct Session {
    pub windows: Vec<SavedWindow>,
}

#[derive(Serialize, Deserialize)]
pub struct SavedWindow {
    pub active: usize,
    pub tabs: Vec<SavedTab>,
}

#[derive(Serialize, Deserialize)]
pub struct SavedTab {
    pub name: Option<String>,
    /// Ô đang chọn, đếm theo thứ tự các lá.
    pub focus: usize,
    pub root: SavedNode,
}

#[derive(Serialize, Deserialize)]
pub enum SavedNode {
    Pane { directory: Option<PathBuf>, profile: Option<Profile> },
    Split { side_by_side: bool, ratio: f32, a: Box<SavedNode>, b: Box<SavedNode> },
}

/// Chỗ ghi phiên. Chỉ tiến trình giữ được khoá mới đọc và ghi, để mở thêm
/// một Terminarus nữa không chép đè lên nhau.
pub struct Store {
    path: PathBuf,
    _lock: File,
    last: String,
}

impl Store {
    pub fn open(path: PathBuf) -> Option<Self> {
        std::fs::create_dir_all(path.parent()?).ok()?;
        let lock = File::options().create(true).truncate(false).write(true).open(path.with_extension("lock")).ok()?;
        lock.try_lock().ok()?;
        Some(Self { path, _lock: lock, last: String::new() })
    }

    pub fn default_path() -> Option<PathBuf> {
        // Biến môi trường này dành cho kiểm thử.
        std::env::var_os("TERMINARUS_SESSION")
            .map(PathBuf::from)
            .or_else(|| Some(dirs::data_local_dir()?.join("terminarus").join("session.json")))
    }

    pub fn load(&self) -> Option<Session> {
        serde_json::from_str(&std::fs::read_to_string(&self.path).ok()?).ok()
    }

    /// Chỉ ghi khi có thay đổi; ghi qua tệp tạm để tắt máy giữa chừng không hỏng.
    pub fn save(&mut self, session: &Session) {
        let Ok(text) = serde_json::to_string(session) else { return };
        if text == self.last {
            return;
        }
        let temp = self.path.with_extension("tmp");
        if std::fs::write(&temp, &text).and_then(|()| std::fs::rename(&temp, &self.path)).is_ok() {
            self.last = text;
        }
    }
}
