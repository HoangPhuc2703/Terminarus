//! Xử lý yêu cầu từ kênh điều khiển, và những dấu hiệu cho người dùng thấy
//! chương trình khác đang làm gì.
use std::time::{Duration, Instant};

use alacritty_terminal::term::TermMode;
use serde_json::{json, Value};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::UserAttentionType;

use super::{App, Tab};
use crate::awake::Awake;
use crate::control::{Request, Server};
use crate::keys;
use crate::layout::Node;
use crate::screen;

/// Nhãn "AI" còn hiện bao lâu sau lần gõ cuối.
const MARK: Duration = Duration::from_secs(3);
const NOTICE: Duration = Duration::from_secs(8);

/// Đổi tên phím như "ctrl+c" thành chuỗi byte gửi cho shell.
fn key_bytes(name: &str, mode: TermMode) -> Option<Vec<u8>> {
    let mut mods = ModifiersState::empty();
    let mut rest = name;
    while let Some((head, tail)) = rest.split_once('+').filter(|(_, tail)| !tail.is_empty()) {
        mods |= match head.to_ascii_lowercase().as_str() {
            "ctrl" => ModifiersState::CONTROL,
            "alt" => ModifiersState::ALT,
            "shift" => ModifiersState::SHIFT,
            _ => return None,
        };
        rest = tail;
    }
    use NamedKey::*;
    let named = [
        ("enter", Enter), ("tab", Tab), ("escape", Escape), ("esc", Escape), ("space", Space),
        ("backspace", Backspace), ("delete", Delete), ("insert", Insert),
        ("up", ArrowUp), ("down", ArrowDown), ("left", ArrowLeft), ("right", ArrowRight),
        ("home", Home), ("end", End), ("pageup", PageUp), ("pagedown", PageDown),
        ("f1", F1), ("f2", F2), ("f3", F3), ("f4", F4), ("f5", F5), ("f6", F6),
        ("f7", F7), ("f8", F8), ("f9", F9), ("f10", F10), ("f11", F11), ("f12", F12),
    ];
    let lower = rest.to_ascii_lowercase();
    if let Some((_, key)) = named.iter().find(|(n, _)| *n == lower) {
        let key = Key::Named(*key);
        return keys::encode(&key, &key, None, mods, mode);
    }
    if rest.chars().count() != 1 {
        return None;
    }
    let key = Key::Character(rest.into());
    keys::encode(&key, &key, Some(rest), mods, mode)
}

impl App {
    /// Mở hoặc đóng kênh điều khiển theo cấu hình.
    pub(super) fn apply_control(&mut self) {
        if self.config.control.access == "off" {
            if let Some(server) = &self.control {
                server.unpublish();
            }
            return;
        }
        if self.control.is_none() {
            match Server::start(self.proxy.clone()) {
                Ok(server) => self.control = Some(server),
                Err(e) => self.error = Some(format!("could not open the control channel: {e}")),
            }
        }
        if let Some(Err(e)) = self.control.as_ref().map(Server::publish) {
            self.error = Some(format!("could not open the control channel: {e}"));
        }
    }

    pub(super) fn control_request(&mut self, request: Request) {
        // Làm việc trên cửa sổ đang chứa ô được nhắc tới.
        if let Some(id) = request.params["pane"].as_u64() {
            self.switch_to_pane(id);
        }
        let result = self.answer(&request.method, &request.params);
        let _ = request.reply.send(result);
    }

    fn answer(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        match self.config.control.access.as_str() {
            "full" => {}
            "read" if matches!(method, "list" | "read" | "notify") => {}
            "read" => return Err("control.access is \"read\": only reading is allowed".into()),
            _ => return Err("control is turned off".into()),
        }
        match method {
            "list" => Ok(self.list()),
            "read" => {
                let id = self.pane_of(params)?;
                let lines = params["lines"].as_u64().unwrap_or(200).clamp(1, 5000) as usize;
                Ok(json!({ "text": screen::text(&self.panes[&id].term.lock(), lines) }))
            }
            "send" => {
                let id = self.pane_of(params)?;
                let text = params["text"].as_str().ok_or("text is required")?;
                let pane = &self.panes[&id];
                let bracketed = pane.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
                let mut bytes = if bracketed && text.contains('\n') {
                    format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', ""))
                } else {
                    text.replace("\r\n", "\r").replace('\n', "\r")
                };
                if params["enter"].as_bool().unwrap_or(false) {
                    bytes.push('\r');
                }
                pane.write(bytes.into_bytes());
                if params["enter"].as_bool().unwrap_or(false) {
                    self.started_command(id);
                }
                self.mark(id);
                Ok(json!({ "sent": true }))
            }
            "keys" => {
                let id = self.pane_of(params)?;
                let pane = &self.panes[&id];
                let mode = *pane.term.lock().mode();
                let names = params["keys"].as_array().ok_or("keys must be a list")?;
                let mut bytes = Vec::new();
                for name in names {
                    let name = name.as_str().ok_or("keys must be a list of names")?;
                    bytes.extend(key_bytes(name, mode).ok_or_else(|| format!("unknown key \"{name}\""))?);
                }
                pane.write(bytes);
                self.mark(id);
                Ok(json!({ "sent": true }))
            }
            "split" => {
                let target = self.pane_of(params)?;
                let side_by_side = match params["direction"].as_str().unwrap_or("right") {
                    "right" => true,
                    "down" => false,
                    _ => return Err("direction must be right or down".into()),
                };
                let profile = self.panes[&target].profile.clone();
                let id = self.spawn_pane(Some(target), profile).ok_or("could not start the shell")?;
                if let Some(tab) = self.win.tabs.iter_mut().find(|t| t.root.leaves().contains(&target)) {
                    tab.root.split(target, id, side_by_side);
                    tab.zoomed = false;
                }
                // Cây đã đổi, đường chia đang kéo không còn đúng nữa.
                self.win.drag = None;
                Ok(self.opened(id))
            }
            "new_tab" => {
                let id = self.spawn_pane(self.focused_id(), None).ok_or("could not start the shell")?;
                self.win.tabs.push(Tab { root: Node::Leaf(id), focus: id, zoomed: false, name: None });
                Ok(self.opened(id))
            }
            "close" => {
                let id = self.pane_of(params)?;
                if !self.opened_by_control.contains(&id) {
                    return Err("only panes opened through control can be closed".into());
                }
                // Đóng qua hàng đợi sự kiện, cùng đường với shell tự thoát.
                let exit = alacritty_terminal::event::Event::Exit;
                let _ = self.proxy.send_event(crate::pane::UserEvent::Term(id, exit));
                Ok(json!({ "closed": true }))
            }
            "notify" => {
                let message = params["message"].as_str().ok_or("message is required")?;
                self.notify(message.chars().filter(|c| !c.is_control()).take(200).collect());
                if let Some(g) = &self.win.gfx {
                    g.window.request_user_attention(Some(UserAttentionType::Informational));
                }
                Ok(json!({ "shown": true }))
            }
            "keep_awake" => {
                let on = params["on"].as_bool().ok_or("on must be true or false")?;
                self.set_awake(on)?;
                Ok(json!({ "awake": on }))
            }
            other => Err(format!("unknown method \"{other}\"")),
        }
    }

    fn pane_of(&self, params: &Value) -> Result<u64, String> {
        params["pane"].as_u64().filter(|id| self.panes.contains_key(id)).ok_or_else(|| "no such pane".into())
    }

    fn opened(&mut self, id: u64) -> Value {
        self.opened_by_control.insert(id);
        self.relayout();
        self.mark(id);
        json!({ "pane": id })
    }

    fn list(&self) -> Value {
        let tabs: Vec<Value> = std::iter::once(&self.win)
            .chain(&self.others)
            .flat_map(|w| &w.tabs)
            .enumerate()
            .map(|(i, tab)| {
                let panes: Vec<Value> = tab
                    .root
                    .leaves()
                    .into_iter()
                    .filter_map(|id| {
                        let p = self.panes.get(&id)?;
                        Some(json!({
                            "pane": id,
                            "title": p.title,
                            "cols": p.size.cols,
                            "rows": p.size.rows,
                            "focused": i == self.win.active && tab.focus == id,
                        }))
                    })
                    .collect();
                json!({ "tab": i + 1, "name": tab.name, "active": i == self.win.active, "panes": panes })
            })
            .collect();
        json!({ "tabs": tabs })
    }

    fn mark(&mut self, id: u64) {
        self.marks.insert(id, Instant::now() + MARK);
        self.dismiss_splash();
        self.win.dirty = true;
    }

    pub(super) fn notify(&mut self, message: String) {
        self.win.notice = Some((message, Instant::now() + NOTICE));
        self.win.dirty = true;
    }

    pub(super) fn set_awake(&mut self, on: bool) -> Result<(), String> {
        if on != self.awake.is_some() {
            self.awake = if on { Some(Awake::start()?) } else { None };
            self.win.dirty = true;
        }
        Ok(())
    }

    /// Gỡ nhãn và thông báo đã hết hạn; trả về lúc cần thức dậy kế tiếp.
    pub(super) fn expire(&mut self, now: Instant) -> Option<Instant> {
        let before = (self.marks.len(), self.win.notice.is_some());
        self.marks.retain(|_, until| *until > now);
        if self.win.notice.as_ref().is_some_and(|(_, until)| *until <= now) {
            self.win.notice = None;
        }
        if before != (self.marks.len(), self.win.notice.is_some()) {
            self.win.dirty = true;
            // Nhãn có thể nằm ở cửa sổ khác.
            self.others.iter_mut().for_each(|w| w.dirty = true);
        }
        self.marks.values().copied().chain(self.win.notice.as_ref().map(|(_, until)| *until)).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_keys() {
        let mode = TermMode::empty();
        assert_eq!(key_bytes("ctrl+c", mode).unwrap(), [3]);
        assert_eq!(key_bytes("Enter", mode).unwrap(), b"\r");
        assert_eq!(key_bytes("up", mode).unwrap(), b"\x1b[A");
        assert_eq!(key_bytes("shift+tab", mode).unwrap(), b"\x1b[Z");
        assert_eq!(key_bytes("+", mode).unwrap(), b"+");
        assert!(key_bytes("hyper+x", mode).is_none());
        assert!(key_bytes("nothing", mode).is_none());
    }
}
