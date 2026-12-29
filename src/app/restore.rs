//! Chụp lại trạng thái để lưu, và dựng lại khi mở.
use std::time::{Duration, Instant};

use winit::event_loop::ActiveEventLoop;

use super::{App, Tab, Win};
use crate::layout::Node;
use crate::session::{SavedNode, SavedTab, SavedWindow, Session};

impl App {
    fn saved_node(&self, node: &Node) -> SavedNode {
        match node {
            Node::Leaf(id) => {
                let pane = self.panes.get(id);
                SavedNode::Pane {
                    directory: pane.and_then(|p| p.current_directory()),
                    profile: pane.and_then(|p| p.profile.clone()),
                }
            }
            Node::Split { side_by_side, ratio, a, b } => SavedNode::Split {
                side_by_side: *side_by_side,
                ratio: *ratio,
                a: Box::new(self.saved_node(a)),
                b: Box::new(self.saved_node(b)),
            },
        }
    }

    fn saved_window(&self, win: &Win) -> SavedWindow {
        let tabs = win
            .tabs
            .iter()
            .map(|t| SavedTab {
                name: t.name.clone(),
                focus: t.root.leaves().iter().position(|&l| l == t.focus).unwrap_or(0),
                root: self.saved_node(&t.root),
            })
            .collect();
        SavedWindow { active: win.active, tabs }
    }

    fn session(&self) -> Session {
        let windows = std::iter::once(&self.win).chain(&self.others).map(|w| self.saved_window(w)).collect();
        Session { windows }
    }

    pub(super) fn save_session(&mut self) {
        if self.store.is_none() || !self.config.window.restore_session {
            return;
        }
        let session = self.session();
        if let Some(store) = &mut self.store {
            store.save(&session);
        }
    }

    /// Lưu định kỳ, phòng khi bị tắt ngang.
    pub(super) fn save_session_now_and_then(&mut self) {
        let now = Instant::now();
        if now >= self.save_at {
            self.save_at = now + Duration::from_secs(3);
            self.save_session();
        }
    }

    fn restore_node(&mut self, saved: &SavedNode) -> Option<Node> {
        match saved {
            SavedNode::Pane { directory, profile } => {
                self.spawn_at(directory.clone(), profile.clone()).map(Node::Leaf)
            }
            SavedNode::Split { side_by_side, ratio, a, b } => {
                // Một bên không mở được thì bên kia chiếm cả chỗ.
                match (self.restore_node(a), self.restore_node(b)) {
                    (Some(a), Some(b)) => Some(Node::Split {
                        side_by_side: *side_by_side,
                        ratio: ratio.clamp(0.05, 0.95),
                        a: Box::new(a),
                        b: Box::new(b),
                    }),
                    (a, b) => a.or(b),
                }
            }
        }
    }

    fn restore_tabs(&mut self, saved: &SavedWindow) {
        for tab in &saved.tabs {
            let Some(root) = self.restore_node(&tab.root) else { continue };
            let leaves = root.leaves();
            let focus = leaves.get(tab.focus).copied().unwrap_or(leaves[0]);
            self.win.tabs.push(Tab { root, focus, zoomed: false, name: tab.name.clone() });
        }
        self.win.active = saved.active.min(self.win.tabs.len().saturating_sub(1));
        self.relayout();
    }

    /// Dựng lại phiên trước vào cửa sổ đầu và mở thêm cửa sổ nếu cần.
    pub(super) fn restore_session(&mut self, el: &ActiveEventLoop) {
        if !self.config.window.restore_session {
            return;
        }
        let Some(session) = self.store.as_ref().and_then(|s| s.load()) else { return };
        let mut windows = session.windows.iter().filter(|w| !w.tabs.is_empty());
        let Some(first) = windows.next() else { return };
        self.restore_tabs(first);
        for saved in windows {
            if self.open_window(el) {
                self.restore_tabs(saved);
                if self.win.tabs.is_empty() {
                    self.close_window(el);
                } else {
                    self.show_window();
                }
            }
        }
    }
}
