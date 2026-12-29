//! Nhiều cửa sổ trong một tiến trình: `win` là cửa sổ đang xử lý, đổi qua lại
//! bằng cách tráo với `others`. Shell dùng chung nên tab chuyển cửa sổ vẫn chạy.
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

use super::{App, Tab, Win};

impl Win {
    fn id(&self) -> Option<WindowId> {
        self.gfx.as_ref().map(|g| g.window.id())
    }

    pub(super) fn holds(&self, pane: u64) -> bool {
        self.tabs.iter().any(|t| t.root.leaves().contains(&pane))
    }
}

impl App {
    /// Mọi lệnh vẽ sau đây thuộc context OpenGL của cửa sổ đang chọn.
    pub(super) fn make_current(&self) {
        if let Some(g) = &self.win.gfx {
            let _ = glutin::context::PossiblyCurrentGlContext::make_current(&g.context, &g.surface);
        }
    }

    /// Đưa cửa sổ `others[i]` lên làm cửa sổ đang xử lý.
    pub(super) fn switch(&mut self, i: usize) {
        std::mem::swap(&mut self.win, &mut self.others[i]);
        self.make_current();
    }

    fn switch_if(&mut self, wanted: impl Fn(&Win) -> bool) -> bool {
        if wanted(&self.win) {
            return true;
        }
        let found = self.others.iter().position(wanted);
        if let Some(i) = found {
            self.switch(i);
        }
        found.is_some()
    }

    pub(super) fn switch_to_window(&mut self, id: WindowId) -> bool {
        self.switch_if(|w| w.id() == Some(id))
    }

    pub(super) fn switch_to_pane(&mut self, pane: u64) -> bool {
        self.switch_if(|w| w.holds(pane))
    }

    /// Chạy `f` lần lượt trên mọi cửa sổ rồi trở về cửa sổ ban đầu.
    pub(super) fn each_window(&mut self, mut f: impl FnMut(&mut Self)) {
        f(self);
        for i in 0..self.others.len() {
            self.switch(i);
            f(self);
            self.switch(i);
        }
    }

    /// Mở cửa sổ trống và chọn nó. Lỗi thì giữ nguyên cửa sổ cũ.
    pub(super) fn open_window(&mut self, el: &ActiveEventLoop) -> bool {
        let old = std::mem::replace(&mut self.win, Win::new());
        match self.build_window(el) {
            Ok(()) => {
                self.others.push(old);
                true
            }
            Err(e) => {
                self.win = old;
                self.make_current();
                self.win.notice = Some((e, std::time::Instant::now() + std::time::Duration::from_secs(8)));
                false
            }
        }
    }

    /// Hiện cửa sổ vừa dựng xong.
    pub(super) fn show_window(&mut self) {
        self.draw();
        if let Some(g) = &self.win.gfx {
            g.window.set_visible(true);
            g.window.focus_window();
            g.window.request_redraw();
        }
    }

    pub(super) fn new_window(&mut self, el: &ActiveEventLoop) {
        let from = self.focused_id();
        if !self.open_window(el) {
            return;
        }
        if let Some(id) = self.spawn_pane(from, None) {
            self.push_tab(Tab::new(id));
            self.show_window();
        } else {
            self.close_window(el);
        }
    }

    pub(super) fn push_tab(&mut self, tab: Tab) {
        self.win.tabs.push(tab);
        self.win.active = self.win.tabs.len() - 1;
        self.relayout();
    }

    /// Chuyển một tab sang cửa sổ riêng.
    pub(super) fn detach_tab(&mut self, el: &ActiveEventLoop, i: usize) {
        if self.win.tabs.len() < 2 || i >= self.win.tabs.len() || !self.open_window(el) {
            return;
        }
        let source = self.others.len() - 1;
        self.switch(source);
        let tab = self.win.tabs.remove(i);
        if self.win.active > i || self.win.active >= self.win.tabs.len() {
            self.win.active = self.win.active.saturating_sub(1);
        }
        self.win.drag = None;
        self.win.tab_drag = None;
        self.win.search = None;
        self.win.pressed = None;
        self.relayout();
        self.switch(source);
        self.push_tab(tab);
        self.show_window();
    }

    /// Đóng cửa sổ đang chọn; cửa sổ cuối cùng thì thoát.
    pub(super) fn close_window(&mut self, el: &ActiveEventLoop) {
        let Some(next) = self.others.pop() else {
            el.exit();
            return;
        };
        for tab in &self.win.tabs {
            for id in tab.root.leaves() {
                self.panes.remove(&id);
                self.alerts.remove(&id);
            }
        }
        self.win = next;
        self.make_current();
        self.win.dirty = true;
    }
}
