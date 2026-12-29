//! Những gì terminal cần biết về shell: thư mục đang đứng, và còn lệnh chạy không.
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::Arc;

use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{ChildEvent, EventedPty, EventedReadWrite, Pty};
use polling::{Event, PollMode, Poller};

use crate::picture;
use crate::prompt;

/// Chuỗi OSC dài hơn mức này thì bỏ qua; riêng ảnh được dài hơn.
const LONGEST: usize = 4096;
const LONGEST_PICTURE: usize = 16 * 1024 * 1024;
const PICTURE: &[u8] = b"1337;File=";

/// Thứ bộ đọc lén vừa bắt được.
pub enum Report {
    Directory(PathBuf),
    Prompt,
}

pub enum Found<'a> {
    Directory(PathBuf),
    /// Nội dung sau "1337;File=", và vị trí ngay sau chuỗi trong đoạn đang đọc.
    Picture(&'a [u8], usize),
    /// Prompt vừa in xong (OSC 133;B): số dòng của nó, và vị trí ngay sau chuỗi.
    Prompt(usize, usize),
}

/// Đọc lén dữ liệu shell in ra: chuỗi báo thư mục (OSC 7, OSC 9;9) và ảnh.
#[derive(Default)]
pub struct Scanner {
    escape: bool,
    /// Đang gom nội dung một chuỗi OSC.
    osc: Option<Vec<u8>>,
}

impl Scanner {
    pub fn feed(&mut self, bytes: &[u8], mut found: impl FnMut(Found)) {
        for (i, &b) in bytes.iter().enumerate() {
            let after_escape = std::mem::replace(&mut self.escape, b == 0x1b);
            if after_escape && b == b']' {
                self.osc = Some(Vec::new());
                continue;
            }
            let Some(osc) = &mut self.osc else { continue };
            // Kết thúc bằng BEL hoặc ESC \.
            if b == 0x07 || (after_escape && b == b'\\') {
                if let Some(payload) = osc.strip_prefix(PICTURE) {
                    found(Found::Picture(payload, i + 1));
                } else if let Some(rest) = osc.strip_prefix(b"133;B") {
                    let height = std::str::from_utf8(rest).ok().and_then(|r| r.strip_prefix(';')?.parse().ok());
                    found(Found::Prompt(height.unwrap_or(1), i + 1));
                } else if let Some(path) = directory(osc) {
                    found(Found::Directory(path));
                }
                self.osc = None;
            } else if b != 0x1b {
                osc.push(b);
                let limit = if osc.starts_with(PICTURE) { LONGEST_PICTURE } else { LONGEST };
                if osc.len() > limit {
                    self.osc = None;
                }
            }
        }
    }
}

fn directory(osc: &[u8]) -> Option<PathBuf> {
    let text = std::str::from_utf8(osc).ok()?;
    if let Some(path) = text.strip_prefix("9;9;") {
        return Some(PathBuf::from(path.trim_matches('"')));
    }
    // file://máy/đường/dẫn, có mã hoá %XX.
    let url = text.strip_prefix("7;file://")?;
    let path = &url[url.find('/')?..];
    let mut out = Vec::with_capacity(path.len());
    let mut bytes = path.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    let path = String::from_utf8(out).ok()?;
    // Windows: "/C:/..." thì bỏ dấu gạch đầu.
    let drive = cfg!(windows) && path.get(2..3) == Some(":");
    Some(PathBuf::from(if drive { &path[1..] } else { &path }))
}

/// Bọc PTY: mọi thứ giữ nguyên, chỉ đọc lén và chèn ô neo sau mỗi ảnh.
pub struct Tap {
    pty: Pty,
    scanner: Scanner,
    report: Box<dyn Fn(Report) + Send>,
    pictures: picture::Store,
    /// Phần đã chèn thêm mà bộ đệm của người đọc chưa chứa hết.
    pending: Vec<u8>,
    /// Số byte đã đọc kể từ lần cuối hết dữ liệu.
    #[cfg(windows)]
    streak: usize,
    #[cfg(windows)]
    poller: Option<Arc<Poller>>,
}

impl Tap {
    pub fn new(pty: Pty, pictures: picture::Store, report: impl Fn(Report) + Send + 'static) -> Self {
        Self {
            pty,
            scanner: Scanner::default(),
            report: Box::new(report),
            pictures,
            pending: Vec::new(),
            #[cfg(windows)]
            streak: 0,
            #[cfg(windows)]
            poller: None,
        }
    }

    /// Vòng đọc của thư viện nghỉ sau 64 KB, mà ống đọc trên Windows chỉ đánh
    /// thức lại sau khi đã đọc tới hết. Không tự đánh thức thì phần còn lại nằm
    /// chờ tới khi người dùng gõ phím.
    #[cfg(windows)]
    fn wake(&mut self, read: usize) {
        use alacritty_terminal::tty::PTY_READ_WRITE_TOKEN;
        use polling::os::iocp::{CompletionPacket, PollerIocpExt};
        self.streak = if read == 0 { 0 } else { self.streak + read };
        if self.streak >= u16::MAX as usize {
            self.streak = 0;
            if let Some(poller) = &self.poller {
                let _ = poller.post(CompletionPacket::new(Event::readable(PTY_READ_WRITE_TOKEN)));
            }
        }
    }
}

impl Read for Tap {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !self.pending.is_empty() {
            let n = self.pending.len().min(buf.len());
            buf[..n].copy_from_slice(&self.pending[..n]);
            self.pending.drain(..n);
            return Ok(n);
        }
        let result = self.pty.reader().read(buf);
        #[cfg(windows)]
        self.wake(*result.as_ref().unwrap_or(&0));
        let n = result?;
        let mut inserts = Vec::new();
        let (report, pictures) = (&self.report, &self.pictures);
        self.scanner.feed(&buf[..n], |found| match found {
            Found::Directory(path) => report(Report::Directory(path)),
            Found::Picture(payload, end) => {
                if let Some(p) = picture::decode(payload) {
                    let id = pictures.lock().unwrap_or_else(|e| e.into_inner()).add(p);
                    inserts.push((end, picture::marker(id)));
                }
            }
            Found::Prompt(height, end) => {
                report(Report::Prompt);
                inserts.push((end, prompt::marker(height).to_string()));
            }
        });
        if inserts.is_empty() {
            return Ok(n);
        }
        let mut out = buf[..n].to_vec();
        for (at, marker) in inserts.into_iter().rev() {
            out.splice(at..at, marker.into_bytes());
        }
        let fits = out.len().min(buf.len());
        buf[..fits].copy_from_slice(&out[..fits]);
        self.pending = out.split_off(fits);
        Ok(fits)
    }
}

impl EventedReadWrite for Tap {
    type Reader = Self;
    type Writer = <Pty as EventedReadWrite>::Writer;

    unsafe fn register(&mut self, poll: &Arc<Poller>, interest: Event, mode: PollMode) -> io::Result<()> {
        #[cfg(windows)]
        {
            self.poller = Some(poll.clone());
        }
        // SAFETY: chuyển tiếp nguyên cam kết của người gọi cho PTY bên trong.
        unsafe { self.pty.register(poll, interest, mode) }
    }

    fn reregister(&mut self, poll: &Arc<Poller>, interest: Event, mode: PollMode) -> io::Result<()> {
        self.pty.reregister(poll, interest, mode)
    }

    fn deregister(&mut self, poll: &Arc<Poller>) -> io::Result<()> {
        self.pty.deregister(poll)
    }

    fn reader(&mut self) -> &mut Self {
        self
    }

    fn writer(&mut self) -> &mut Self::Writer {
        self.pty.writer()
    }
}

impl EventedPty for Tap {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        self.pty.next_child_event()
    }
}

impl OnResize for Tap {
    fn on_resize(&mut self, size: WindowSize) {
        self.pty.on_resize(size);
    }
}

pub fn pid(pty: &Pty) -> Option<u32> {
    #[cfg(windows)]
    {
        pty.child_watcher().pid().map(|p| p.get())
    }
    #[cfg(unix)]
    {
        Some(pty.child().id())
    }
}

/// PowerShell không đổi thư mục của tiến trình khi `cd`, nên nhờ dấu nhắc báo.
/// Bọc dấu nhắc sẵn có (kể cả oh-my-posh) và giữ nguyên `$?` cho nó.
const POWERSHELL_PROMPT: &str = "$global:__terminarus_prompt = $function:prompt; \
function global:prompt { $ok = $?; \
$at = $executionContext.SessionState.Path.CurrentLocation; \
if ($at.Provider.Name -eq 'FileSystem') { [Console]::Write([string][char]27 + ']9;9;' + $at.ProviderPath + [char]7) }; \
if (-not $ok) { Write-Error 'terminarus' -ErrorAction Ignore }; \
$p = -join (& $global:__terminarus_prompt); \
if (-not $p) { $p = 'PS> ' }; \
$p + [char]27 + ']133;B;' + $p.Split([char]10).Count + [char]7 }";

/// Tham số thêm khi mở PowerShell mà người dùng không đưa tham số riêng.
pub fn integration(program: &str, args: &[String]) -> Vec<String> {
    let name = std::path::Path::new(program)
        .file_stem()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let own = args.iter().all(|a| a.eq_ignore_ascii_case("-nologo"));
    if !own || !matches!(name.as_str(), "pwsh" | "powershell") {
        return args.to_vec();
    }
    let mut out = args.to_vec();
    out.extend(["-NoExit".into(), "-Command".into(), POWERSHELL_PROMPT.into()]);
    out
}

/// Biến môi trường để cmd và Git Bash báo thư mục trong dấu nhắc.
pub fn environment(program: &str) -> Vec<(String, String)> {
    let name = std::path::Path::new(program)
        .file_stem()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match name.as_str() {
        "cmd" => vec![("PROMPT".into(), r"$E]9;9;$P$E\$P$G$E]133;B$E\".into())],
        // File rc của người dùng vẫn có thể ghi đè.
        "bash" if cfg!(windows) => {
            vec![("PROMPT_COMMAND".into(), r#"printf '\033]9;9;%s\007' "$(cygpath -w "$PWD")"; case $PS1 in *'133;B'*) ;; *) PS1="$PS1"'\[\e]133;B\a\]';; esac"#.into())]
        }
        _ => Vec::new(),
    }
}

/// Thư mục của tiến trình shell, khi shell không tự báo (Linux).
pub fn process_directory(pid: u32) -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(chunks: &[&[u8]]) -> Vec<PathBuf> {
        let mut scanner = Scanner::default();
        let mut out = Vec::new();
        for chunk in chunks {
            scanner.feed(chunk, |f| {
                if let Found::Directory(p) = f {
                    out.push(p);
                }
            });
        }
        out
    }

    #[test]
    fn reads_directory_reports_split_across_reads() {
        let found = scan(&[b"abc\x1b]9;9;D:\\du an\x07x\x1b", b"]7;file://may/home/a/th%C6%B0\x1b", b"\\"]);
        assert_eq!(found, [PathBuf::from("D:\\du an"), PathBuf::from("/home/a/thư")]);
        assert!(scan(&[b"\x1b]0;title\x07\x1b[31m9;9;no\x07"]).is_empty());
    }

    #[test]
    fn integration_only_touches_plain_powershell() {
        assert_eq!(integration("pwsh.exe", &["-NoLogo".into()]).len(), 4);
        assert_eq!(integration("/x/powershell.exe", &[]).len(), 3);
        assert_eq!(integration("pwsh", &["-File".into(), "a.ps1".into()]).len(), 2);
        assert!(integration("cmd.exe", &[]).is_empty());
    }
}
