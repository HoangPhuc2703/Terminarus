//! Một ô terminal: shell + lưới ký tự.
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{self, Term};
use alacritty_terminal::tty;
use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle};
use winit::event_loop::EventLoopProxy;

use crate::config::Config;
use crate::picture;
use crate::profiles::Profile;
use crate::reflow;
use crate::control::{endpoint_path, ENV_CONTROL, ENV_PANE};
use crate::shell::{self, Tap};

pub enum UserEvent {
    Term(u64, Event),
    ConfigChanged,
    /// Hộp thoại chọn ảnh vừa đóng.
    PicturePicked(Result<Option<std::path::PathBuf>, String>),
    SoundPicked(Result<Option<std::path::PathBuf>, String>),
    /// Phím tắt toàn hệ thống vừa được bấm.
    Summon,
    /// Shell trong ô báo thư mục đang đứng.
    Directory(u64, PathBuf),
    /// Shell trong ô vừa in prompt.
    Prompt(u64),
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

/// Có conpty.dll nằm cạnh chương trình (bản phát hành Windows).
fn bundled_conpty() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        cfg!(windows) && std::env::current_exe().is_ok_and(|exe| exe.with_file_name("conpty.dll").is_file())
    })
}

pub struct Pane {
    pub term: Arc<FairMutex<Term<Listener>>>,
    pub pending: Arc<AtomicBool>,
    pub title: String,
    pub pictures: picture::Store,
    /// Thư mục shell báo về, nếu có.
    pub directory: Option<PathBuf>,
    shell_pid: Option<u32>,
    /// Loại shell đã chọn; None = shell trong cấu hình.
    pub profile: Option<Profile>,
    pub size: Size,
    /// Vị trí con trỏ đang hiển thị (pixel), dùng cho hiệu ứng trượt.
    pub cursor_at: Option<(f32, f32)>,
    /// Hình con trỏ đang thấy (x, y, rộng, cao), để kéo vệt theo.
    pub cursor_box: Option<[f32; 4]>,
    /// Lúc người dùng bấm Enter gần nhất, tới khi prompt trở lại.
    pub busy_since: Option<std::time::Instant>,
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

/// Chương trình shell cần chạy. Trên Unix, để trống thì thư viện tự dùng shell
/// đăng nhập của người dùng.
fn command(program: &str, args: &[String]) -> Option<tty::Shell> {
    if !program.is_empty() {
        return Some(tty::Shell::new(program.into(), shell::integration(program, args)));
    }
    if !cfg!(windows) {
        return None;
    }
    let has_pwsh = std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("pwsh.exe").is_file()));
    let program = if has_pwsh { "pwsh.exe" } else { "powershell.exe" };
    Some(tty::Shell::new(program.into(), shell::integration(program, &["-NoLogo".into()])))
}

impl Pane {
    pub fn spawn(
        id: u64,
        config: &Config,
        size: Size,
        proxy: EventLoopProxy<UserEvent>,
        directory: Option<PathBuf>,
        profile: Option<Profile>,
    ) -> std::io::Result<Self> {
        let pending = Arc::new(AtomicBool::new(false));
        let program = profile.as_ref().map_or(config.shell.program.as_str(), |p| p.program.as_str());
        let extra = shell::environment(program);
        let report = proxy.clone();
        let listener = Listener { pane: id, proxy, pending: pending.clone() };
        let shell = &config.shell;
        let dir = &shell.working_directory;
        #[allow(clippy::needless_update)]
        let options = tty::Options {
            shell: match &profile {
                Some(p) => command(&p.program, &p.args),
                None => command(&shell.program, &shell.args),
            },
            working_directory: directory
                .clone()
                .filter(|d| d.is_dir())
                .or_else(|| (!dir.is_empty()).then(|| dir.into()))
                .or_else(dirs::home_dir),
            drain_on_exit: false,
            env: [
                ("TERM_PROGRAM".to_string(), "terminarus".to_string()),
                (ENV_PANE.to_string(), id.to_string()),
                (ENV_CONTROL.to_string(), endpoint_path(std::process::id()).to_string_lossy().into_owned()),
            ]
            .into_iter()
            .chain(extra)
            .chain([("TERMINARUS_CELL".to_string(), format!("{}x{}", size.cell_width, size.cell_height))])
            .collect(),
            #[cfg(windows)]
            escape_args: true,
        };
        let term = Arc::new(FairMutex::new(Term::new(term_config(config), &size, listener.clone())));
        let pty = tty::new(&options, size.into(), id)?;
        let shell_pid = shell::pid(&pty);
        let pictures = picture::Store::default();
        let pty = Tap::new(pty, pictures.clone(), move |found| {
            let _ = report.send_event(match found {
                shell::Report::Directory(path) => UserEvent::Directory(id, path),
                shell::Report::Prompt => UserEvent::Prompt(id),
            });
        });
        let event_loop = EventLoop::new(term.clone(), listener, pty, false, false)?;
        let sender = event_loop.channel();
        let _ = event_loop.spawn();
        Ok(Self { term, pending, title: String::new(), pictures, directory, shell_pid, profile, size, cursor_at: None, cursor_box: None, busy_since: None, sender })
    }

    /// Thư mục để tab hoặc ô mới mở theo.
    pub fn current_directory(&self) -> Option<PathBuf> {
        self.directory.clone().or_else(|| self.shell_pid.and_then(shell::process_directory))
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
            let mut term = self.term.lock();
            if bundled_conpty() {
                reflow::resize_keeping_top(&mut term, size);
            } else {
                term.resize(size);
            }
            drop(term);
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
