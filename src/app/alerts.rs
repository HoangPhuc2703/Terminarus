//! Chuông và báo lệnh chạy lâu đã xong khi người dùng đang nhìn chỗ khác.
use std::time::{Duration, Instant};

use winit::window::UserAttentionType;

use super::App;
use crate::sound;

impl App {
    /// Người dùng vừa bấm Enter trong ô: bắt đầu tính giờ.
    pub(super) fn started_command(&mut self, id: u64) {
        if let Some(p) = self.panes.get_mut(&id) {
            p.busy_since = Some(Instant::now());
        }
    }

    /// Ô đang ở trước mắt: cửa sổ có focus và tab của nó đang mở.
    fn watched(&self, id: u64) -> bool {
        self.win.focused && self.win.tabs.get(self.win.active).is_some_and(|t| t.root.leaves().contains(&id))
    }

    /// Nhấp nháy thanh tác vụ và chấm vào tab. Trả về false nếu không cần báo.
    fn alert(&mut self, id: u64) -> bool {
        if !self.switch_to_pane(id) || self.watched(id) {
            return false;
        }
        self.alerts.insert(id);
        // Chuông dồn dập chỉ kêu một lần mỗi giây.
        if self.sounded.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            self.sounded = Some(Instant::now());
            sound::play(&self.config.notify.sound);
        }
        if let Some(g) = &self.win.gfx {
            g.window.request_user_attention(Some(UserAttentionType::Informational));
        }
        self.win.dirty = true;
        true
    }

    pub(super) fn bell(&mut self, id: u64) {
        if self.config.notify.bell {
            self.alert(id);
        }
    }

    /// Shell vừa in prompt: lệnh trước đó đã xong.
    pub(super) fn command_finished(&mut self, id: u64) {
        let Some(since) = self.panes.get_mut(&id).and_then(|p| p.busy_since.take()) else { return };
        let after = self.config.notify.after;
        let took = since.elapsed();
        if after == 0 || took < Duration::from_secs(after) || !self.alert(id) {
            return;
        }
        let seconds = took.as_secs();
        let time = if seconds < 60 { format!("{seconds}s") } else { format!("{}m {}s", seconds / 60, seconds % 60) };
        let vi = self.config.window.language == "vi";
        self.notify(if vi { format!("Lệnh đã xong sau {time}") } else { format!("Command finished after {time}") });
    }
}
