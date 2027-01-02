// Bản release trên Windows không mở kèm cửa sổ console.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod awake;
mod background;
mod chrome;
mod config;
mod control;
mod dialog;
mod font;
mod gear;
mod gpu;
mod keys;
mod layout;
mod links;
mod mcp;
mod menu;
mod pane;
mod picture;
mod profiles;
mod prompt;
mod quake;
mod reflow;
mod render;
mod screen;
mod search;
mod session;
mod shell;
mod sound;
mod splash;
mod trail;
mod view;

use std::path::PathBuf;
use std::time::Duration;

use winit::event_loop::EventLoop;

const HELP: &str = "terminarus mcp | --register-menu | --unregister-menu\nterminarus [--cwd DIR] [--config FILE] [--send LINE]... [--screenshot FILE.bmp [--after MS]]";

fn options() -> Result<app::Options, String> {
    let mut o = app::Options {
        config_path: config::Config::default_path(),
        cwd: None,
        send: Vec::new(),
        screenshot: None,
        screenshot_after: Duration::from_millis(6000),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("missing value for {arg}"));
        match arg.as_str() {
            "--config" => o.config_path = PathBuf::from(value()?),
            // Chuẩn hoá để bỏ "\." mà menu Explorer thêm vào.
            "--cwd" => o.cwd = std::path::absolute(value()?).ok().filter(|p| p.is_dir()),
            "--send" => o.send.push(value()?),
            "--screenshot" => o.screenshot = Some(PathBuf::from(value()?)),
            "--after" => o.screenshot_after = Duration::from_millis(value()?.parse().map_err(|_| HELP)?),
            _ => return Err(HELP.to_string()),
        }
    }
    Ok(o)
}

/// Theo dõi file cấu hình, đổi thì báo cho giao diện.
fn watch(path: PathBuf, proxy: winit::event_loop::EventLoopProxy<pane::UserEvent>) {
    std::thread::spawn(move || {
        let stamp = |p: &PathBuf| std::fs::metadata(p).and_then(|m| Ok((m.modified()?, m.len()))).ok();
        let mut last = stamp(&path);
        loop {
            std::thread::sleep(Duration::from_millis(700));
            let now = stamp(&path);
            if now != last {
                last = now;
                if proxy.send_event(pane::UserEvent::ConfigChanged).is_err() {
                    return;
                }
            }
        }
    });
}

fn run() -> Result<(), String> {
    // Máy chủ MCP chạy không cửa sổ.
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        return mcp::run();
    }
    match std::env::args().nth(1).as_deref() {
        // "-explorer" là tên cũ, từ khi mới chỉ có trên Windows.
        Some("--register-menu" | "--register-explorer") => return menu::register(),
        Some("--unregister-menu" | "--unregister-explorer") => return menu::unregister(),
        _ => {}
    }
    let options = options()?;
    alacritty_terminal::tty::setup_env();
    // Để gõ được `imgcat` trong mọi shell mở từ đây.
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        let old = std::env::var_os("PATH").unwrap_or_default();
        if let Ok(path) = std::env::join_paths(std::iter::once(dir).chain(std::env::split_paths(&old))) {
            // SAFETY: chưa có luồng nào khác đọc biến môi trường.
            unsafe { std::env::set_var("PATH", path) };
        }
    }
    // SAFETY: chưa có luồng nào khác đọc biến môi trường.
    unsafe { std::env::set_var("TERM", "xterm-256color") };
    let event_loop = EventLoop::<pane::UserEvent>::with_user_event().build().map_err(|e| e.to_string())?;
    let proxy = event_loop.create_proxy();
    watch(options.config_path.clone(), proxy.clone());
    let mut app = app::App::new(options, proxy);
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.failure.map_or(Ok(()), Err)
}

fn main() {
    if let Err(e) = run() {
        eprintln!("terminarus: {e}");
        // Không có console thì ghi ra file để còn tra được.
        let _ = std::fs::write(std::env::temp_dir().join("terminarus-error.log"), &e);
        std::process::exit(1);
    }
}
