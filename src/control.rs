//! Kênh điều khiển cục bộ: chương trình khác (agent, script) liệt kê, đọc và
//! gõ vào các ô của một Terminarus đang chạy.
//!
//! TCP chỉ nghe trên 127.0.0.1. Mỗi kết nối gửi một dòng JSON
//! `{"token", "method", "params"}` và nhận một dòng `{"ok"}` hoặc `{"error"}`.
//! Cổng và token nằm trong một file thuộc thư mục riêng của người dùng.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{json, Value};
use winit::event_loop::EventLoopProxy;

use crate::pane::UserEvent;

/// Biến môi trường chỉ cho chương trình trong ô biết nó đang ở đâu.
pub const ENV_CONTROL: &str = "TERMINARUS_CONTROL";
pub const ENV_PANE: &str = "TERMINARUS_PANE";

/// Một yêu cầu đã qua kiểm token, chờ luồng giao diện trả lời.
pub struct Request {
    pub method: String,
    pub params: Value,
    pub reply: mpsc::Sender<Result<Value, String>>,
}

fn directory() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("terminarus").join("control")
}

/// File chứa cổng và token của tiến trình `pid`.
pub fn endpoint_path(pid: u32) -> PathBuf {
    directory().join(format!("{pid}.json"))
}

pub struct Server {
    port: u16,
    token: String,
}

impl Server {
    pub fn start(proxy: EventLoopProxy<UserEvent>) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let mut random = [0u8; 32];
        getrandom::fill(&mut random).map_err(|e| std::io::Error::other(e.to_string()))?;
        let token: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let expected = token.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (proxy, expected) = (proxy.clone(), expected.clone());
                std::thread::spawn(move || {
                    let _ = serve(stream, &expected, &proxy);
                });
            }
        });
        Ok(Self { port, token })
    }

    /// Ghi file để client tìm thấy.
    pub fn publish(&self) -> std::io::Result<()> {
        let path = endpoint_path(std::process::id());
        std::fs::create_dir_all(directory())?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let body = json!({ "port": self.port, "token": self.token }).to_string();
        options.open(path)?.write_all(body.as_bytes())
    }

    pub fn unpublish(&self) {
        let _ = std::fs::remove_file(endpoint_path(std::process::id()));
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.unpublish();
    }
}

fn serve(stream: TcpStream, token: &str, proxy: &EventLoopProxy<UserEvent>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut line = String::new();
    BufReader::new((&stream).take(1 << 20)).read_line(&mut line)?;
    // Sai token hay không phải JSON (ví dụ trình duyệt gửi HTTP): đóng, không trả lời.
    let Ok(mut body) = serde_json::from_str::<Value>(&line) else { return Ok(()) };
    if body["token"].as_str() != Some(token) {
        return Ok(());
    }
    let (reply, answer) = mpsc::channel();
    let method = body["method"].as_str().unwrap_or_default().to_string();
    let request = Request { method, params: body["params"].take(), reply };
    let result = if proxy.send_event(UserEvent::Control(request)).is_err() {
        Err("Terminarus is closing".to_string())
    } else {
        answer.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| Err("Terminarus did not answer".into()))
    };
    let response = match result {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "error": e }),
    };
    writeln!(&stream, "{response}")
}

/// Đọc file endpoint rồi nối tới Terminarus đó.
fn connect(path: &Path) -> Option<(TcpStream, String)> {
    let body: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let port = u16::try_from(body["port"].as_u64()?).ok()?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let stream = TcpStream::connect_timeout(&address, Duration::from_millis(500)).ok()?;
    Some((stream, body["token"].as_str()?.to_string()))
}

/// Ưu tiên cửa sổ đang chứa chương trình gọi; không thì cửa sổ mở gần nhất.
fn find() -> Result<(TcpStream, String), String> {
    const OFF: &str = "no Terminarus is accepting control. Set access = \"read\" or \"full\" under [control] \
                       in terminarus.toml (Ctrl+, opens it)";
    if let Some(path) = std::env::var_os(ENV_CONTROL) {
        return connect(Path::new(&path)).ok_or_else(|| OFF.to_string());
    }
    let mut files: Vec<_> = std::fs::read_dir(directory())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort();
    files.iter().rev().find_map(|(_, path)| connect(path)).ok_or_else(|| OFF.to_string())
}

/// Gửi một yêu cầu và chờ trả lời.
pub fn call(method: &str, params: Value) -> Result<Value, String> {
    let (stream, token) = find()?;
    let io = |e: std::io::Error| e.to_string();
    stream.set_read_timeout(Some(Duration::from_secs(15))).map_err(io)?;
    writeln!(&stream, "{}", json!({ "token": token, "method": method, "params": params })).map_err(io)?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).map_err(io)?;
    let mut answer: Value = serde_json::from_str(&line).map_err(|_| "Terminarus refused the request".to_string())?;
    match answer["error"].as_str() {
        Some(e) => Err(e.to_string()),
        None => Ok(answer["ok"].take()),
    }
}
