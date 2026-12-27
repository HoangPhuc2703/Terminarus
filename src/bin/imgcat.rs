//! `imgcat FILE`: hiện ảnh JPG/PNG ngay trong terminal (giao thức iTerm2).
use std::io::{Cursor, Write};

const HELP: &str = "imgcat [-w COLUMNS] FILE...   show JPG/PNG pictures in the terminal";

fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let mut b = [0u8; 3];
        b[..chunk.len()].copy_from_slice(chunk);
        let v = u32::from_be_bytes([0, b[0], b[1], b[2]]);
        for i in 0..4 {
            out.push(if i <= chunk.len() { ABC[(v >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// Số cột của màn hình, kèm bật xử lý chuỗi điều khiển trên Windows.
#[cfg(windows)]
fn columns() -> Option<u32> {
    use windows_sys::Win32::System::Console::{
        GetConsoleMode, GetConsoleScreenBufferInfo, GetStdHandle, SetConsoleMode, CONSOLE_SCREEN_BUFFER_INFO,
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_OUTPUT_HANDLE,
    };
    // SAFETY: chỉ đọc và đặt chế độ của chính console đang chạy.
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0;
        if GetConsoleMode(out, &mut mode) != 0 {
            SetConsoleMode(out, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        }
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
        (GetConsoleScreenBufferInfo(out, &mut info) != 0).then(|| (info.srWindow.Right - info.srWindow.Left + 1) as u32)
    }
}

#[cfg(not(windows))]
fn columns() -> Option<u32> {
    let tty = std::fs::File::open("/dev/tty").ok()?;
    let out = std::process::Command::new("stty").arg("size").stdin(tty).output().ok()?;
    String::from_utf8_lossy(&out.stdout).split_whitespace().nth(1)?.parse().ok()
}

fn show(path: &str, wanted: Option<u32>, cell: (u32, u32), width: u32) -> Result<(), String> {
    let picture = image::open(path).map_err(|e| format!("{path}: {e}"))?;
    let (cw, ch) = cell;
    // Không phóng to ảnh nhỏ, trừ khi người dùng đòi số cột.
    let cols = wanted.unwrap_or_else(|| picture.width().div_ceil(cw)).clamp(1, width);
    let pixels = (cols * cw).min(2048);
    let shown_height = (picture.height() as u64 * (cols * cw) as u64 / picture.width().max(1) as u64) as u32;
    let rows = shown_height.div_ceil(ch).clamp(1, 200);
    // Thu nhỏ trước khi gửi cho nhanh.
    let small = if picture.width() > pixels { picture.thumbnail(pixels, 2048) } else { picture };
    let mut data = Vec::new();
    small.write_to(&mut Cursor::new(&mut data), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let mut out = std::io::stdout().lock();
    // Xuống dòng sau ảnh để chừa chỗ cho nó.
    write!(out, "\x1b]1337;File=inline=1;width={cols};height={rows}:{}\x07{}", base64(&data), "\r\n".repeat(rows as usize))
        .and_then(|_| out.flush())
        .map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (mut files, mut wanted) = (Vec::new(), None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-w" => wanted = Some(args.next().and_then(|v| v.parse().ok()).ok_or(HELP)?),
            "-h" | "--help" => return Err(HELP.into()),
            _ => files.push(arg),
        }
    }
    if files.is_empty() {
        return Err(HELP.into());
    }
    // Terminarus cho biết cỡ ô chữ; terminal khác thì đoán.
    let cell = std::env::var("TERMINARUS_CELL")
        .ok()
        .and_then(|v| v.split_once('x').map(|(w, h)| (w.parse().ok(), h.parse().ok())))
        .and_then(|(w, h): (Option<u32>, Option<u32>)| Some((w?.max(1), h?.max(1))))
        .unwrap_or((9, 20));
    let width = columns().unwrap_or(80).saturating_sub(1).max(1);
    files.iter().try_for_each(|f| show(f, wanted, cell, width))
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
