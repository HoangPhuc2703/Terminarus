//! Cửa sổ trượt xuống từ cạnh trên khi bấm phím tắt toàn hệ thống.
use std::time::{Duration, Instant};

use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::WindowLevel;

use super::App;
use crate::pane::UserEvent;
use crate::quake::Hotkey;

const SLIDE: Duration = Duration::from_millis(160);

/// Đang trượt: bắt đầu lúc nào, vị trí đích và chiều cao.
pub(super) struct Slide {
    start: Instant,
    x: i32,
    y: i32,
    height: i32,
}

impl App {
    /// Đăng ký lại phím tắt khi cấu hình đổi.
    pub(super) fn apply_quake(&mut self) {
        let wanted = self.config.quake.hotkey.trim().to_string();
        if wanted == self.hotkey_text && (wanted.is_empty() || self.hotkey.is_some()) {
            return;
        }
        self.hotkey = None;
        self.hotkey_text = wanted.clone();
        if wanted.is_empty() {
            return;
        }
        let proxy = self.proxy.clone();
        match Hotkey::register(&wanted, move || {
            let _ = proxy.send_event(UserEvent::Summon);
        }) {
            Ok(h) => self.hotkey = Some(h),
            Err(e) => self.error = Some(e),
        }
    }

    pub(super) fn summon(&mut self) {
        let Some(g) = &self.win.gfx else { return };
        let window = &g.window;
        if self.win.dropped_down && self.win.focused && window.is_visible() != Some(false) {
            window.set_visible(false);
            self.win.focused = false;
            return;
        }
        let Some(monitor) = window.current_monitor().or_else(|| window.primary_monitor()) else { return };
        let (origin, screen) = (monitor.position(), monitor.size());
        let height = (screen.height as f32 * self.config.quake.height.clamp(0.2, 1.0)) as u32;
        window.set_maximized(false);
        window.set_minimized(false);
        window.set_window_level(WindowLevel::AlwaysOnTop);
        window.set_outer_position(PhysicalPosition::new(origin.x, origin.y - height as i32));
        let _ = window.request_inner_size(PhysicalSize::new(screen.width, height));
        window.set_visible(true);
        window.focus_window();
        self.win.slide = Some(Slide { start: Instant::now(), x: origin.x, y: origin.y, height: height as i32 });
        self.win.dropped_down = true;
        self.win.dirty = true;
    }

    /// Một bước trượt; trả về true nếu còn phải trượt tiếp.
    pub(super) fn step_slide(&mut self) -> bool {
        let (Some(slide), Some(g)) = (&self.win.slide, &self.win.gfx) else { return false };
        let t = (slide.start.elapsed().as_secs_f32() / SLIDE.as_secs_f32()).min(1.0);
        // Chậm dần khi gần tới nơi.
        let left = (1.0 - t).powi(3);
        let y = slide.y - (slide.height as f32 * left) as i32;
        g.window.set_outer_position(PhysicalPosition::new(slide.x, y));
        if t >= 1.0 {
            self.win.slide = None;
        }
        self.win.slide.is_some()
    }
}
