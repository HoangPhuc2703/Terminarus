//! Xử lý yêu cầu từ kênh điều khiển, và những dấu hiệu cho người dùng thấy
//! chương trình khác đang làm gì.
use serde_json::{json, Value};

use super::App;
use crate::control::{Request, Server};
use crate::screen;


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
        let result = self.answer(&request.method, &request.params);
        let _ = request.reply.send(result);
    }

    fn answer(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        match self.config.control.access.as_str() {
            "full" => {}
            "read" if matches!(method, "list" | "read") => {}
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
            other => Err(format!("unknown method \"{other}\"")),
        }
    }

    fn pane_of(&self, params: &Value) -> Result<u64, String> {
        params["pane"].as_u64().filter(|id| self.panes.contains_key(id)).ok_or_else(|| "no such pane".into())
    }

    fn list(&self) -> Value {
        let tabs: Vec<Value> = self
            .tabs
            .iter()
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
                            "focused": i == self.active && tab.focus == id,
                        }))
                    })
                    .collect();
                json!({ "tab": i + 1, "active": i == self.active, "panes": panes })
            })
            .collect();
        json!({ "tabs": tabs })
    }

}
