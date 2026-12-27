//! Một ô terminal: shell + lưới ký tự.
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{self, Term};
use alacritty_terminal::tty;
use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle};
use winit::event_loop::EventLoopProxy;

use crate::config::Config;
use crate::control::{endpoint_path, ENV_CONTROL, ENV_PANE};

pub enum UserEvent {
    Term(u64, Event),
    ConfigChanged,
    /// Hộp thoại chọn ảnh vừa đóng.
    PicturePicked(Result<Option<std::path::PathBuf>, String>),
    /// Yêu cầu từ kênh điều khiển.
    Control(crate::control::Request),
}

#[derive(Clone)]
pub struct Listener {
    pane: u64,
    proxy: EventLoopProxy<UserEvent>,
    pending: Arc<AtomicBool>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        // Lệnh in ồ ạt chỉ cần một lần đánh thức cho tới khi khung hình kế tiếp.
        if matches!(event, Event::Wakeup) && self.pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let _ = self.proxy.send_event(UserEvent::Term(self.pane, event));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
    pub cell_width: u16,
    pub cell_height: u16,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

impl From<Size> for WindowSize {
    fn from(s: Size) -> Self {
        WindowSize {
            num_lines: s.rows as u16,
            num_cols: s.cols as u16,
            cell_width: s.cell_width,
            cell_height: s.cell_height,
        }
    }
}

pub struct Pane {
    pub term: Arc<FairMutex<Term<Listener>>>,
    pub pending: Arc<AtomicBool>,
    pub title: String,
    pub size: Size,
    /// Vị trí con trỏ đang hiển thị (pixel), dùng cho hiệu ứng trượt.
    pub cursor_at: Option<(f32, f32)>,
    sender: EventLoopSender,
}

pub fn term_config(config: &Config) -> term::Config {
    let shape = match config.cursor.shape.as_str() {
        "beam" => CursorShape::Beam,
        "underline" => CursorShape::Underline,
        _ => CursorShape::Block,
    };
    term::Config {
        scrolling_history: config.scrollback.lines,
        default_cursor_style: CursorStyle { shape, blinking: config.cursor.blink },
        kitty_keyboard: true,
        ..term::Config::default()
    }
}

fn default_shell() -> Option<tty::Shell> {
    // Unix: để None, thư viện tự dùng shell đăng nhập của người dùng.
    if !cfg!(windows) {
        return None;
    }
    let has_pwsh = std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("pwsh.exe").is_file()));
    let program = if has_pwsh { "pwsh.exe" } else { "powershell.exe" };
    Some(tty::Shell::new(program.into(), vec!["-NoLogo".into()]))
}

impl Pane {
    pub fn spawn(id: u64, config: &Config, size: Size, proxy: EventLoopProxy<UserEvent>) -> std::io::Result<Self> {
        let pending = Arc::new(AtomicBool::new(false));
        let listener = Listener { pane: id, proxy, pending: pending.clone() };
        let shell = &config.shell;
        let dir = &shell.working_directory;
        #[allow(clippy::needless_update)]
        let options = tty::Options {
            shell: if shell.program.is_empty() {
                default_shell()
            } else {
                Some(tty::Shell::new(shell.program.clone(), shell.args.clone()))
            },
            working_directory: if dir.is_empty() { dirs::home_dir() } else { Some(dir.into()) },
            drain_on_exit: false,
            env: [
                ("TERM_PROGRAM".to_string(), "terminarus".to_string()),
                (ENV_PANE.to_string(), id.to_string()),
                (ENV_CONTROL.to_string(), endpoint_path(std::process::id()).to_string_lossy().into_owned()),
            ]
            .into(),
            #[cfg(windows)]
            escape_args: true,
        };
        let term = Arc::new(FairMutex::new(Term::new(term_config(config), &size, listener.clone())));
        let pty = tty::new(&options, size.into(), id)?;
        let event_loop = EventLoop::new(term.clone(), listener, pty, false, false)?;
        let sender = event_loop.channel();
        let _ = event_loop.spawn();
        Ok(Self { term, pending, title: String::new(), size, cursor_at: None, sender })
    }

    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let bytes = bytes.into();
        if !bytes.is_empty() {
            let _ = self.sender.send(Msg::Input(bytes));
        }
    }

    pub fn resize(&mut self, size: Size) {
        if size != self.size {
            self.size = size;
            self.term.lock().resize(size);
            let _ = self.sender.send(Msg::Resize(size.into()));
        }
    }

    /// Cho phép luồng đọc gửi tiếp tín hiệu đánh thức.
    pub fn acknowledge(&self) {
        self.pending.store(false, Ordering::Release);
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        let _ = self.sender.send(Msg::Shutdown);
    }
}
