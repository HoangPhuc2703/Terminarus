//! Cửa sổ, sự kiện và điều phối các tab.
mod confirm;
mod copy_mode;
mod dropdown;
mod menu;
mod alerts;
mod remote;
mod restore;
mod settings;
mod windows;

use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use alacritty_terminal::event::{Event, WindowSize};
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::{viewport_to_point, TermMode};
use glutin::config::{ConfigTemplateBuilder, GlConfig};
use glutin::context::{ContextApi, ContextAttributesBuilder, GlProfile, PossiblyCurrentContext, Version};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::prelude::{NotCurrentGlContext, PossiblyCurrentGlContext};
use glutin::surface::{GlSurface, Surface, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::WindowAttributes;
use winit::window::{CursorIcon, Fullscreen, ResizeDirection, Window, WindowId};

use crate::awake::Awake;
use crate::trail::{self, Trail};
use crate::prompt;
use crate::session;
use crate::background;
use crate::chrome::{short_title, Bar, Hit};
use crate::config::{BackgroundConfig, Config, Theme, SAMPLE};
use crate::control::Server;
use crate::font::Fonts;
use crate::keys::{self, Action, Keymap};
use crate::layout::{Divider, Node, Rect};
use crate::links::{self, Link};
use crate::pane::{term_config, Pane, Size, UserEvent};
use crate::profiles::Profile;
use crate::render::Renderer;
use crate::search::Search;
use crate::splash::Splash;
use crate::view::{draw_pane, draw_text, indexed, mix};

const BLINK: Duration = Duration::from_millis(530);
const FRAME: Duration = Duration::from_millis(8);

/// Tuỳ chọn dòng lệnh, chủ yếu để kiểm thử tự động.
pub struct Options {
    pub config_path: PathBuf,
    pub cwd: Option<PathBuf>,
    pub send: Vec<String>,
    pub screenshot: Option<PathBuf>,
    pub screenshot_after: Duration,
}

struct Tab {
    root: Node,
    focus: u64,
    /// Ô đang chọn tạm chiếm cả tab.
    zoomed: bool,
    /// Tên người dùng đặt.
    name: Option<String>,
}

impl Tab {
    fn new(id: u64) -> Self {
        Self { root: Node::Leaf(id), focus: id, zoomed: false, name: None }
    }
}

/// Đường chia đang được kéo bằng chuột.
struct Drag {
    path: Vec<bool>,
    side_by_side: bool,
    area: Rect,
}

/// Thứ người dùng muốn đóng.
#[derive(Clone, Copy, PartialEq)]
enum Closing {
    Pane(u64),
    Tab(usize),
    Window,
}

struct Gfx {
    renderer: Renderer,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    window: Window,
}

/// Trạng thái riêng của một cửa sổ. Shell, cấu hình thì dùng chung.
struct Win {
    gfx: Option<Gfx>,
    fonts: Option<Fonts>,
    zoom: f32,
    /// Cỡ cửa sổ gần nhất khi chưa thu nhỏ.
    size: (u32, u32),
    tabs: Vec<Tab>,
    active: usize,
    mouse: (f32, f32),
    hover: Option<Hit>,
    splash: Option<Splash>,
    /// Cấu hình ảnh nền đang hiển thị.
    background: BackgroundConfig,
    /// Vị trí viên kính của tab đang chọn, để trượt mượt.
    pill_x: Option<f32>,
    bar_click: Instant,
    pressed: Option<MouseButton>,
    selecting: bool,
    search: Option<Search>,
    /// Liên kết đang được trỏ tới khi giữ Ctrl, kèm ô chứa nó.
    link: Option<(u64, Link)>,
    drag: Option<Drag>,
    notice: Option<(String, Instant)>,
    /// Hộp thoại hỏi đóng đang mở.
    confirm: Option<confirm::Confirm>,
    trail: Option<Trail>,
    menu: Option<menu::Menu>,
    /// Tab đang đổi tên và chữ đã gõ.
    renaming: Option<(usize, String)>,
    /// Bảng cài đặt đang mở.
    settings: bool,
    /// Cửa sổ đang ở dạng trượt từ trên xuống.
    dropped_down: bool,
    slide: Option<dropdown::Slide>,
    tab_drag: Option<usize>,
    tab_click: (usize, Instant),
    divider_click: Instant,
    last_click: (Instant, u8),
    reported_cell: (usize, usize),
    scroll_rest: f32,
    focused: bool,
    dirty: bool,
    animating: bool,
}

impl Win {
    fn new() -> Self {
        Self {
            gfx: None,
            fonts: None,
            zoom: 0.0,
            size: (1, 1),
            tabs: Vec::new(),
            active: 0,
            mouse: (0.0, 0.0),
            hover: None,
            splash: None,
            background: BackgroundConfig::default(),
            pill_x: None,
            bar_click: Instant::now(),
            pressed: None,
            selecting: false,
            search: None,
            link: None,
            drag: None,
            notice: None,
            confirm: None,
            trail: None,
            menu: None,
            renaming: None,
            settings: false,
            dropped_down: false,
            slide: None,
            tab_drag: None,
            tab_click: (usize::MAX, Instant::now()),
            divider_click: Instant::now() - BLINK,
            last_click: (Instant::now(), 0),
            reported_cell: (usize::MAX, usize::MAX),
            scroll_rest: 0.0,
            focused: true,
            dirty: true,
            animating: false,
        }
    }
}

pub struct App {
    options: Options,
    proxy: EventLoopProxy<UserEvent>,
    /// Cửa sổ đang xử lý; các cửa sổ khác nằm trong `others`.
    win: Win,
    others: Vec<Win>,
    /// Ô đang chờ người dùng ngó tới.
    alerts: HashSet<u64>,
    /// Lần phát âm báo gần nhất.
    sounded: Option<Instant>,
    store: Option<session::Store>,
    save_at: Instant,
    config: Config,
    theme: Theme,
    keymap: Keymap,
    error: Option<String>,
    panes: HashMap<u64, Pane>,
    next_id: u64,
    mods: ModifiersState,
    /// Hộp thoại chọn ảnh đang mở.
    picking: bool,
    control: Option<Server>,
    /// Ô do kênh điều khiển mở; chỉ những ô này nó được đóng.
    opened_by_control: HashSet<u64>,
    /// Ô vừa bị chương trình khác gõ vào, và lúc gỡ nhãn.
    marks: HashMap<u64, Instant>,
    awake: Option<Awake>,
    hotkey: Option<crate::quake::Hotkey>,
    hotkey_text: String,
    clipboard: Option<arboard::Clipboard>,
    blink_on: bool,
    blink_at: Instant,
    started: Instant,
    /// --send: dòng kế tiếp, và lúc được gõ nó.
    sent: usize,
    send_after: Duration,
    pub failure: Option<String>,
}

impl App {
    pub fn new(options: Options, proxy: EventLoopProxy<UserEvent>) -> Self {
        let (config, error) = match Config::load(&options.config_path) {
            Ok(c) => (c, None),
            Err(e) => (Config::default(), Some(format!("Config error, using defaults: {e}"))),
        };
        let theme = config.theme().expect("config was validated");
        let keymap = Keymap::new(&config.keys).expect("config was validated");
        Self {
            options,
            proxy,
            win: Win::new(),
            others: Vec::new(),
            alerts: HashSet::new(),
            sounded: None,
            store: None,
            save_at: Instant::now() + BLINK,
            config,
            theme,
            keymap,
            error,
            panes: HashMap::new(),
            next_id: 1,
            mods: ModifiersState::empty(),
            picking: false,
            control: None,
            opened_by_control: HashSet::new(),
            marks: HashMap::new(),
            awake: None,
            hotkey: None,
            hotkey_text: String::new(),
            clipboard: None,
            blink_on: true,
            blink_at: Instant::now() + BLINK,
            started: Instant::now(),
            sent: 0,
            send_after: Duration::from_millis(2500),
            failure: None,
        }
    }

    fn scale(&self) -> f32 {
        self.win.gfx.as_ref().map_or(1.0, |g| g.window.scale_factor() as f32)
    }

    fn padding(&self) -> f32 {
        (self.config.window.padding * self.scale()).round()
    }

    fn load_fonts(&mut self, scale: f32) -> Result<Fonts, String> {
        // cỡ chữ tính bằng point, quy ra pixel theo 96 DPI
        let size = (self.config.font.size + self.win.zoom).clamp(5.0, 72.0);
        let px = size * scale * if cfg!(target_os = "macos") { 1.0 } else { 96.0 / 72.0 };
        let font = &self.config.font;
        match Fonts::new(&font.family, px, font.line_height, font.ligatures) {
            Ok(f) => Ok(f),
            Err(e) => {
                self.error = Some(format!("{e}; using the default font"));
                Fonts::new("", px, self.config.font.line_height, self.config.font.ligatures)
            }
        }
    }

    fn rebuild_fonts(&mut self) {
        let scale = self.scale();
        match self.load_fonts(scale) {
            Ok(f) => self.win.fonts = Some(f),
            Err(e) => self.error = Some(e),
        }
        if let Some(g) = &mut self.win.gfx {
            g.renderer.clear_glyphs();
        }
        self.relayout();
    }

    /// Dựng cửa sổ và OpenGL cho `self.win`, chưa hiện.
    fn build_window(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let scale = el.primary_monitor().map_or(1.0, |m| m.scale_factor()) as f32;
        let fonts = self.load_fonts(scale)?;
        let w = &self.config.window;
        let pad = w.padding * scale * 2.0;
        let size = PhysicalSize::new(
            (fonts.cell_width * w.columns as f32 + pad) as u32,
            (fonts.cell_height * w.rows as f32 + pad + fonts.cell_height * 1.6) as u32,
        );
        let transparent = w.opacity < 1.0;
        let attributes = Window::default_attributes()
            .with_title("Terminarus")
            .with_inner_size(size)
            .with_transparent(transparent)
            .with_blur(w.blur)
            .with_visible(false);
        let attributes = platform_window(attributes, w.titlebar != "native", w.blur && transparent);
        if w.gpu == "low-power" {
            crate::gpu::prefer_low_power();
        }
        let template = ConfigTemplateBuilder::new().with_alpha_size(8).with_transparency(transparent);
        let (window, gl_config) = DisplayBuilder::new()
            .with_window_attributes(Some(attributes))
            .build(el, template, |configs| {
                configs
                    .reduce(|a, b| {
                        let better_alpha = transparent
                            && b.supports_transparency().unwrap_or(false)
                            && !a.supports_transparency().unwrap_or(false);
                        if better_alpha || b.num_samples() < a.num_samples() { b } else { a }
                    })
                    .expect("no OpenGL configuration available")
            })
            .map_err(|e| e.to_string())?;
        let window = window.ok_or("could not create the window")?;
        let raw = window.window_handle().map_err(|e| e.to_string())?.as_raw();
        let attrs = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
            .with_profile(GlProfile::Core)
            .build(Some(raw));
        let display = gl_config.display();
        let surface_attrs = window.build_surface_attributes(Default::default()).map_err(|e| e.to_string())?;
        // SAFETY: handle cửa sổ còn sống suốt thời gian dùng surface và context.
        let (surface, context) = unsafe {
            let context = display.create_context(&gl_config, &attrs).map_err(|e| e.to_string())?;
            let surface = display.create_window_surface(&gl_config, &surface_attrs).map_err(|e| e.to_string())?;
            let context = context.make_current(&surface).map_err(|e| e.to_string())?;
            (surface, context)
        };
        let _ = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN));
        // SAFETY: con trỏ hàm lấy từ display của context đang current.
        let gl = unsafe { glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s)) };
        let renderer = Renderer::new(gl)?;
        window.set_ime_allowed(true);
        window.set_cursor(CursorIcon::Text);
        self.win.fonts = Some(fonts);
        self.win.gfx = Some(Gfx { renderer, surface, context, window });
        // Màn hình thật có thể khác màn chính.
        if (self.scale() - scale).abs() > 0.01 {
            self.rebuild_fonts();
        }
        self.apply_background();
        Ok(())
    }

    fn create_window(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        self.build_window(el)?;
        self.apply_control();
        self.apply_quake();
        // Mở kèm thư mục hay lệnh cụ thể thì không đụng tới phiên đã lưu.
        let plain = self.options.cwd.is_none() && self.options.send.is_empty() && self.options.screenshot.is_none();
        if plain || std::env::var_os("TERMINARUS_SESSION").is_some() {
            self.store = session::Store::default_path().and_then(session::Store::open);
        }
        self.restore_session(el);
        if self.win.tabs.is_empty() {
            self.new_tab();
        }
        if self.win.tabs.is_empty() {
            return Err(self.error.clone().unwrap_or_else(|| "could not start the shell".into()));
        }
        // Chạy kiểm thử bằng --send thì bỏ qua màn chào.
        if self.config.window.splash && self.options.send.is_empty() {
            let hint = if self.config.window.language == "vi" { "gõ phím bất kỳ để bắt đầu" } else { "press any key to start" };
            self.win.splash = Some(Splash::new(self.splash_info(), hint));
        }
        self.show_window();
        Ok(())
    }

    fn glass(&self) -> bool {
        self.config.window.titlebar != "native"
    }

    fn bar_height(&self) -> f32 {
        match &self.win.fonts {
            Some(f) if self.glass() || self.config.tab_bar.always_show || self.win.tabs.len() > 1 => {
                (f.cell_height + 18.0 * self.scale()).round()
            }
            _ => 0.0,
        }
    }

    fn bar(&self) -> Bar {
        let scale = self.scale();
        let mac = cfg!(target_os = "macos");
        let fullscreen = self.win.gfx.as_ref().is_some_and(|g| g.window.fullscreen().is_some());
        Bar {
            width: self.window_size().0 as f32,
            height: self.bar_height(),
            scale,
            tabs: self.win.tabs.len(),
            lights: self.glass() && !mac,
            inset: if self.glass() && mac && !fullscreen { 80.0 * scale } else { 0.0 },
        }
    }

    /// Mép cửa sổ không khung: trả về hướng kéo giãn.
    fn edge(&self, x: f32, y: f32) -> Option<ResizeDirection> {
        let window = &self.win.gfx.as_ref()?.window;
        if !self.glass() || cfg!(target_os = "macos") || window.is_maximized() || window.fullscreen().is_some() {
            return None;
        }
        use ResizeDirection::*;
        let (w, h) = self.window_size();
        let m = 6.0 * self.scale();
        let (left, right, top, bottom) = (x < m, x > w as f32 - m, y < m, y > h as f32 - m);
        Some(match (left, right, top, bottom) {
            (true, _, true, _) => NorthWest,
            (_, true, true, _) => NorthEast,
            (true, _, _, true) => SouthWest,
            (_, true, _, true) => SouthEast,
            (true, ..) => West,
            (_, true, ..) => East,
            (_, _, true, _) => North,
            (.., true) => South,
            _ => return None,
        })
    }

    fn window_size(&self) -> (u32, u32) {
        self.win.gfx.as_ref().map_or((1, 1), |g| {
            // Thu nhỏ thì Windows báo một khung tí hon; chia ô theo nó sẽ làm
            // hỏng màn hình của chương trình đang chạy.
            if g.window.is_minimized() == Some(true) {
                return self.win.size;
            }
            let s = g.window.inner_size();
            (s.width.max(1), s.height.max(1))
        })
    }

    fn content_rect(&self) -> Rect {
        let (w, h) = self.window_size();
        let bar = self.bar_height();
        Rect { x: 0.0, y: bar, w: w as f32, h: (h as f32 - bar).max(1.0) }
    }

    fn pane_rects(&self) -> Vec<(u64, Rect)> {
        let mut out = Vec::new();
        if let Some(tab) = self.win.tabs.get(self.win.active) {
            if tab.zoomed {
                out.push((tab.focus, self.content_rect()));
            } else {
                tab.root.layout(self.content_rect(), &mut out);
            }
        }
        out
    }

    fn grid_size(&self, rect: Rect) -> Size {
        let fonts = self.win.fonts.as_ref().expect("font is loaded");
        let pad = self.padding() * 2.0;
        Size {
            cols: (((rect.w - pad) / fonts.cell_width) as usize).max(2),
            rows: (((rect.h - pad) / fonts.cell_height) as usize).max(1),
            cell_width: fonts.cell_width as u16,
            cell_height: fonts.cell_height as u16,
        }
    }

    fn relayout(&mut self) {
        if self.win.fonts.is_none() {
            return;
        }
        let content = self.content_rect();
        for tab in &self.win.tabs {
            let mut rects = Vec::new();
            if tab.zoomed {
                // Các ô bị che giữ nguyên kích thước.
                rects.push((tab.focus, content));
            } else {
                tab.root.layout(content, &mut rects);
            }
            for (id, rect) in rects {
                let size = self.grid_size(rect);
                if let Some(p) = self.panes.get_mut(&id) {
                    p.resize(size);
                    p.cursor_at = None;
                }
            }
        }
        self.win.dirty = true;
    }

    /// Thư mục cho ô mới: theo ô `from`, ô đầu tiên thì theo `--cwd`.
    fn directory_for(&self, from: Option<u64>) -> Option<PathBuf> {
        match from.and_then(|id| self.panes.get(&id)) {
            Some(p) if self.config.shell.inherit_directory => p.current_directory(),
            Some(_) => None,
            None => self.options.cwd.clone(),
        }
    }

    /// `profile` = None thì theo loại shell của ô `from` khi chia, còn tab mới
    /// dùng shell trong cấu hình.
    fn spawn_pane(&mut self, from: Option<u64>, profile: Option<Profile>) -> Option<u64> {
        let directory = self.directory_for(from);
        self.spawn_at(directory, profile)
    }

    fn spawn_at(&mut self, directory: Option<PathBuf>, profile: Option<Profile>) -> Option<u64> {
        let id = self.next_id;
        self.next_id += 1;
        let size = self.grid_size(self.content_rect());
        match Pane::spawn(id, &self.config, size, self.proxy.clone(), directory, profile) {
            Ok(p) => {
                self.panes.insert(id, p);
                Some(id)
            }
            Err(e) => {
                self.error = Some(format!("could not start the shell: {e}"));
                self.win.dirty = true;
                None
            }
        }
    }

    fn new_tab(&mut self) {
        self.new_tab_with(None);
    }

    fn new_tab_with(&mut self, profile: Option<Profile>) {
        if let Some(id) = self.spawn_pane(self.focused_id(), profile) {
            self.push_tab(Tab::new(id));
        }
    }

    fn split(&mut self, side_by_side: bool) {
        if self.win.tabs.is_empty() {
            return;
        }
        let profile = self.focused_pane().and_then(|p| p.profile.clone());
        if let Some(id) = self.spawn_pane(self.focused_id(), profile) {
            let tab = &mut self.win.tabs[self.win.active];
            tab.root.split(tab.focus, id, side_by_side);
            tab.focus = id;
            tab.zoomed = false;
            self.relayout();
        }
    }

    fn close_pane(&mut self, el: &ActiveEventLoop, id: u64) {
        self.switch_to_pane(id);
        self.alerts.remove(&id);
        if self.panes.remove(&id).is_none() {
            return;
        }
        if let Some(i) = self.win.tabs.iter().position(|t| t.root.leaves().contains(&id)) {
            let tab = self.win.tabs.remove(i);
            match tab.root.remove(id) {
                Some(root) => {
                    let focus = if tab.focus == id { root.leaves()[0] } else { tab.focus };
                    self.win.tabs.insert(i, Tab { root, focus, zoomed: false, name: tab.name });
                }
                None if self.win.active > i || self.win.active >= self.win.tabs.len() => {
                    self.win.active = self.win.active.saturating_sub(1);
                }
                None => {}
            }
        }
        // Cây đã đổi, đường chia đang kéo không còn đúng nữa.
        self.win.drag = None;
        // Số thứ tự tab có thể đã đổi.
        self.win.menu = None;
        self.win.confirm = None;
        self.win.renaming = None;
        self.win.tab_drag = None;
        if self.win.tabs.is_empty() {
            self.close_window(el);
        } else {
            self.relayout();
        }
    }

    fn focused_id(&self) -> Option<u64> {
        self.win.tabs.get(self.win.active).map(|t| t.focus)
    }

    fn focused_pane(&self) -> Option<&Pane> {
        self.panes.get(&self.focused_id()?)
    }

    fn mode(&self) -> TermMode {
        self.focused_pane().map_or(TermMode::empty(), |p| *p.term.lock().mode())
    }

    fn clipboard(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        self.clipboard.as_mut()
    }

    fn selection_text(&self) -> Option<String> {
        self.focused_pane()?.term.lock().selection_to_string().map(prompt::strip).filter(|s| !s.is_empty())
    }

    fn copy(&mut self) -> bool {
        let Some(text) = self.selection_text() else { return false };
        if let Some(c) = self.clipboard() {
            let _ = c.set_text(text);
        }
        true
    }

    fn clear_selection(&mut self) {
        if let Some(p) = self.focused_pane() {
            p.term.lock().selection = None;
        }
        self.win.dirty = true;
    }

    fn paste(&mut self) {
        let Some(text) = self.clipboard().and_then(|c| c.get_text().ok()).filter(|t| !t.is_empty()) else {
            // Clipboard không có chữ (thường là ảnh): chuyển Ctrl+V cho chương trình bên trong,
            // ví dụ Claude Code tự đọc ảnh từ clipboard.
            if self.win.search.is_none() {
                if let Some(p) = self.focused_pane() {
                    p.write(&b"\x16"[..]);
                }
            }
            return;
        };
        if self.win.search.is_some() {
            self.type_search(text.lines().next().unwrap_or_default());
            return;
        }
        let bracketed = self.mode().contains(TermMode::BRACKETED_PASTE);
        if let Some(p) = self.focused_pane() {
            p.term.lock().scroll_display(Scroll::Bottom);
            if bracketed {
                // Bỏ ESC để nội dung dán không thoát được khỏi khung dán.
                p.write(format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "")).into_bytes());
            } else {
                p.write(text.replace("\r\n", "\r").replace('\n', "\r").into_bytes());
            }
        }
        self.win.dirty = true;
    }

    fn scroll(&mut self, scroll: Scroll) {
        if let Some(p) = self.focused_pane() {
            p.term.lock().scroll_display(scroll);
        }
        self.win.dirty = true;
    }

    fn run(&mut self, el: &ActiveEventLoop, action: Action) {
        match action {
            Action::NewTab => self.new_tab(),
            Action::ProfileMenu => {
                let (x, y) = (self.bar().tab_x(self.win.tabs.len()), self.bar_height());
                self.open_profile_menu(x, y);
            }
            Action::RenameTab => self.start_rename(self.win.active),
            Action::CopyMode => self.toggle_copy_mode(),
            Action::ClosePane => {
                if let Some(id) = self.focused_id() {
                    self.request_close(el, Closing::Pane(id));
                }
            }
            Action::NextTab | Action::PrevTab => {
                let n = self.win.tabs.len().max(1);
                let step = if action == Action::NextTab { 1 } else { n - 1 };
                self.win.active = (self.win.active + step) % n;
                self.relayout();
            }
            Action::Tab(i) => {
                if i < self.win.tabs.len() {
                    self.win.active = i;
                    self.relayout();
                }
            }
            Action::SplitRight => self.split(true),
            Action::SplitDown => self.split(false),
            Action::FocusNext => {
                if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                    let leaves = tab.root.leaves();
                    let i = leaves.iter().position(|&l| l == tab.focus).unwrap_or(0);
                    tab.focus = leaves[(i + 1) % leaves.len()];
                    if tab.zoomed {
                        self.relayout();
                    }
                }
            }
            Action::ZoomPane => {
                if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
                    tab.zoomed = !tab.zoomed && matches!(tab.root, Node::Split { .. });
                    self.relayout();
                }
            }
            Action::Search => {
                self.win.search = match (&self.win.search, self.focused_id()) {
                    (None, Some(pane)) => Some(Search::new(pane)),
                    _ => None,
                };
            }
            Action::Copy | Action::CopyOrInterrupt => {
                if self.copy() {
                    self.clear_selection();
                } else if action == Action::CopyOrInterrupt {
                    if let Some(p) = self.focused_pane() {
                        p.write(&b"\x03"[..]);
                    }
                }
            }
            Action::Paste => self.paste(),
            Action::FontBigger | Action::FontSmaller | Action::FontReset => {
                self.win.zoom = match action {
                    Action::FontBigger => (self.win.zoom + 1.0).min(40.0),
                    Action::FontSmaller => (self.win.zoom - 1.0).max(-6.0),
                    _ => 0.0,
                };
                self.rebuild_fonts();
            }
            Action::ScrollPageUp => self.scroll(Scroll::PageUp),
            Action::ScrollPageDown => self.scroll(Scroll::PageDown),
            Action::ScrollTop => self.scroll(Scroll::Top),
            Action::ScrollBottom => self.scroll(Scroll::Bottom),
            Action::Fullscreen => {
                if let Some(g) = &self.win.gfx {
                    let next = g.window.fullscreen().is_none().then_some(Fullscreen::Borderless(None));
                    g.window.set_fullscreen(next);
                }
            }
            Action::OpenConfig => self.open_config(),
            Action::Settings => self.toggle_settings(),
            Action::NewWindow => self.new_window(el),
            Action::DetachTab => self.detach_tab(el, self.win.active),
            Action::ClearBackground => self.choose_background(None),
            Action::ChooseBackground => self.pick_background(),
            Action::PrevPrompt | Action::NextPrompt => {
                let back = action == Action::PrevPrompt;
                let lines = self.focused_pane().and_then(|p| prompt::jump(&p.term.lock(), back));
                if let Some(lines) = lines {
                    self.scroll(Scroll::Delta(lines));
                }
            }
            Action::CopyOutput => {
                let text = self.focused_pane().and_then(|p| prompt::last_output(&p.term.lock()));
                if let (Some(text), Some(clipboard)) = (text, self.clipboard()) {
                    let _ = clipboard.set_text(text);
                }
            }
            Action::KeepAwake => {
                let on = self.awake.is_none();
                let vi = self.config.window.language == "vi";
                match self.set_awake(on) {
                    Ok(()) => self.notify(
                        match (on, vi) {
                            (true, false) => "The computer will stay awake (Ctrl+Shift+K to stop)",
                            (false, false) => "The computer may sleep again",
                            (true, true) => "Máy sẽ không ngủ (Ctrl+Shift+K để tắt)",
                            (false, true) => "Máy được ngủ trở lại",
                        }
                        .into(),
                    ),
                    Err(e) => self.error = Some(e),
                }
            }
        }
        self.win.dirty = true;
    }

    /// Ô tìm kiếm chỉ thuộc về một ô; chuyển sang ô khác thì đóng.
    fn drop_stale_search(&mut self) {
        if self.win.search.as_ref().is_some_and(|s| Some(s.pane) != self.focused_id()) {
            self.win.search = None;
            self.win.dirty = true;
        }
    }

    /// Sửa từ khoá hoặc nhảy kết quả, rồi cuộn tới kết quả đang chọn.
    fn update_search(&mut self, change: impl FnOnce(&mut Search) -> bool) {
        let Some(search) = &mut self.win.search else { return };
        let Some(pane) = self.panes.get(&search.pane) else { return };
        let mut term = pane.term.lock();
        if change(search) {
            search.scan(&term, false);
        } else if search.stale {
            search.scan(&term, true);
        }
        search.reveal(&mut term);
        self.win.dirty = true;
    }

    fn type_search(&mut self, text: &str) {
        self.update_search(|s| {
            let before = s.query.len();
            s.query.extend(text.chars().filter(|c| !c.is_control()));
            s.query.len() != before
        });
    }

    /// Phím gõ khi ô tìm kiếm đang mở. Trả về false nếu để phím tắt xử lý.
    fn search_key(&mut self, key: &Key, base: &Key, text: Option<&str>) -> bool {
        if self.win.search.is_none() {
            return false;
        }
        match key {
            Key::Named(NamedKey::Escape) => self.win.search = None,
            Key::Named(NamedKey::Enter) => {
                let older = !self.mods.shift_key();
                self.update_search(|s| {
                    s.step(older);
                    false
                });
            }
            Key::Named(NamedKey::Backspace) => {
                let all = self.mods.control_key();
                self.update_search(|s| {
                    if all {
                        s.query.clear();
                    } else {
                        s.query.pop();
                    }
                    true
                });
            }
            _ => {
                if self.keymap.lookup(base, self.mods).is_some() {
                    return false;
                }
                let command = (self.mods.control_key() && !self.mods.alt_key()) || self.mods.super_key();
                if let (Some(text), false) = (text, command) {
                    self.type_search(text);
                }
            }
        }
        self.win.dirty = true;
        true
    }

    /// Đường chia nằm dưới con trỏ chuột.
    fn divider_at(&self, x: f32, y: f32) -> Option<Divider> {
        let tab = self.win.tabs.get(self.win.active).filter(|t| !t.zoomed)?;
        let slack = 4.0 * self.scale();
        tab.root.dividers(self.content_rect()).into_iter().find(|d| {
            let l = d.line;
            x >= l.x - slack && x < l.x + l.w + slack && y >= l.y - slack && y < l.y + l.h + slack
        })
    }

    fn drag_divider(&mut self) {
        let Some(drag) = &self.win.drag else { return };
        let (at, start, extent, cell) = match &self.win.fonts {
            Some(f) if drag.side_by_side => (self.win.mouse.0, drag.area.x, drag.area.w, f.cell_width),
            Some(f) => (self.win.mouse.1, drag.area.y, drag.area.h, f.cell_height),
            None => return,
        };
        // Mỗi bên chừa đủ chỗ cho vài ô chữ.
        let smallest = ((self.padding() * 2.0 + cell * 4.0) / extent.max(1.0)).min(0.5);
        let ratio = ((at - start) / extent.max(1.0)).clamp(smallest, 1.0 - smallest);
        if let Some(tab) = self.win.tabs.get_mut(self.win.active) {
            tab.root.set_ratio(&drag.path, ratio);
            self.relayout();
        }
    }

    /// Liên kết dưới con trỏ chuột, chỉ khi đang giữ Ctrl (Cmd trên macOS).
    fn link_under_mouse(&self) -> Option<(u64, Link)> {
        let held = if cfg!(target_os = "macos") { self.mods.super_key() } else { self.mods.control_key() };
        if !held || self.win.pressed.is_some() || self.win.drag.is_some() {
            return None;
        }
        let (x, y) = self.win.mouse;
        let (id, rect) = self.pane_rects().into_iter().find(|(_, r)| r.contains(x, y))?;
        let (pane, fonts) = (self.panes.get(&id)?, self.win.fonts.as_ref()?);
        let fx = (x - rect.x - self.padding()) / fonts.cell_width;
        let fy = (y - rect.y - self.padding()) / fonts.cell_height;
        let (col, row) = (fx as usize, fy as usize);
        if fx < 0.0 || fy < 0.0 || col >= pane.size.cols || row >= pane.size.rows {
            return None;
        }
        let term = pane.term.lock();
        let point = viewport_to_point(term.grid().display_offset(), Point::new(row, Column(col)));
        Some((id, links::at(&term, point)?))
    }

    fn update_link(&mut self) {
        let link = self.link_under_mouse();
        if link != self.win.link {
            self.win.link = link;
            self.win.dirty = true;
        }
    }

    fn open_config(&mut self) {
        let path = &self.options.config_path;
        if !path.exists() {
            let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(path, SAMPLE));
            if let Err(e) = made {
                self.error = Some(format!("could not create the config file: {e}"));
                return;
            }
        }
        let opener = if cfg!(windows) {
            "notepad"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        if let Err(e) = std::process::Command::new(opener).arg(path).spawn() {
            self.error = Some(format!("could not open {}: {e}", path.display()));
        }
    }

    fn splash_info(&self) -> Vec<(String, String)> {
        let shell = &self.config.shell.program;
        let vi = self.config.window.language == "vi";
        let pick = |en: &'static str, v: &'static str| if vi { v } else { en };
        let shell = if shell.is_empty() { pick("system default", "mặc định của hệ thống") } else { shell.as_str() };
        let gpu = self.win.gfx.as_ref().map(|g| g.renderer.gpu_name()).unwrap_or_default();
        let theme = if self.config.theme.is_empty() { "terminarus" } else { &self.config.theme };
        let primary = if cfg!(target_os = "macos") { "Cmd+T" } else { "Ctrl+Shift+T" };
        [
            ("Terminarus", concat!("v", env!("CARGO_PKG_VERSION")).to_string()),
            (pick("System", "Hệ điều hành"), format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)),
            ("Shell", shell.to_string()),
            ("GPU", gpu.split('/').next().unwrap_or_default().to_string()),
            ("Theme", theme.to_string()),
            (pick("New tab", "Tab mới"), primary.to_string()),
            (pick("Split", "Chia khung"), "Ctrl+Shift+E / Ctrl+Shift+O".to_string()),
            (pick("Settings", "Cấu hình"), "Ctrl+,".to_string()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }

    fn dismiss_splash(&mut self) {
        if let Some(s) = &mut self.win.splash {
            s.dismiss();
            self.win.dirty = true;
        }
    }

    fn apply_background(&mut self) {
        let wanted = self.config.background.clone();
        let Some(g) = &mut self.win.gfx else { return };
        // Chỉ đọc lại ảnh khi ảnh hoặc cách vẽ thực sự đổi.
        let same = wanted.image == self.win.background.image
            && wanted.blur == self.win.background.blur
            && wanted.fit == self.win.background.fit;
        if !same || (!wanted.image.is_empty() && !g.renderer.has_background()) {
            let picture = match (!wanted.image.is_empty()).then(|| background::load(&wanted)) {
                Some(Ok(p)) => Some(p),
                Some(Err(e)) => {
                    self.error = Some(e);
                    None
                }
                None => None,
            };
            g.renderer.set_background(picture, &wanted.fit);
        }
        self.win.background = wanted;
        self.win.dirty = true;
    }

    fn choose_background(&mut self, image: Option<&str>) {
        match background::save_image(&self.options.config_path, image) {
            Ok(()) => self.reload(),
            Err(e) => self.error = Some(e),
        }
        self.win.dirty = true;
    }

    /// Mở hộp thoại ở luồng riêng để terminal vẫn chạy; kết quả về qua `PicturePicked`.
    fn pick_background(&mut self) {
        if std::mem::replace(&mut self.picking, true) {
            return;
        }
        let title = if self.config.window.language == "vi" { "Chọn ảnh nền" } else { "Choose a background image" };
        let owner = match self.win.gfx.as_ref().and_then(|g| g.window.window_handle().ok()).map(|h| h.as_raw()) {
            Some(RawWindowHandle::Win32(h)) => h.hwnd.get(),
            _ => 0,
        };
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let _ = proxy.send_event(UserEvent::PicturePicked(crate::dialog::pick_picture(owner, title)));
        });
    }

    pub(super) fn pick_sound(&mut self) {
        if std::mem::replace(&mut self.picking, true) {
            return;
        }
        let title = if self.config.window.language == "vi" { "Chọn âm báo" } else { "Choose a sound" };
        let owner = match self.win.gfx.as_ref().and_then(|g| g.window.window_handle().ok()).map(|h| h.as_raw()) {
            Some(RawWindowHandle::Win32(h)) => h.hwnd.get(),
            _ => 0,
        };
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let _ = proxy.send_event(UserEvent::SoundPicked(crate::dialog::pick_sound(owner, title)));
        });
    }

    fn sound_picked(&mut self, result: Result<Option<PathBuf>, String>) {
        self.picking = false;
        let failed = match result {
            Ok(Some(path)) => match path.to_str() {
                Some(text) if crate::sound::is_sound(&path) => {
                    let value = Some(text.into());
                    let saved = background::save_value(&self.options.config_path, "notify", "sound", value);
                    if saved.is_ok() {
                        self.reload();
                        crate::sound::play(text);
                    }
                    saved.err()
                }
                _ => Some("choose a WAV or MP3 file".into()),
            },
            Ok(None) => None,
            Err(e) => Some(e),
        };
        if failed.is_some() {
            self.error = failed;
        }
        self.win.dirty = true;
    }

    fn picture_picked(&mut self, result: Result<Option<PathBuf>, String>) {
        self.picking = false;
        match result {
            Ok(Some(path)) => match path.to_str() {
                Some(text) => self.choose_background(Some(text)),
                None => self.error = Some("the file path is not valid Unicode".into()),
            },
            Ok(None) => {}
            Err(e) => self.error = Some(e),
        }
        self.win.dirty = true;
    }

    /// Thả file vào cửa sổ: giữ Shift + ảnh thì đặt làm nền, còn lại dán đường dẫn.
    fn dropped(&mut self, path: PathBuf) {
        let Some(text) = path.to_str() else { return };
        if shift_down(self.mods) && background::is_picture(&path) {
            self.choose_background(Some(text));
        } else if let Some(p) = self.focused_pane() {
            let quoted = if text.contains(' ') { format!("\"{text}\" ") } else { format!("{text} ") };
            p.write(quoted.into_bytes());
        }
    }

    fn reload(&mut self) {
        match Config::load(&self.options.config_path) {
            Ok(config) => {
                self.theme = config.theme().expect("validated");
                self.keymap = Keymap::new(&config.keys).expect("validated");
                self.config = config;
                self.error = None;
                for p in self.panes.values() {
                    p.term.lock().set_options(term_config(&self.config));
                }
                self.each_window(|app| {
                    app.rebuild_fonts();
                    app.apply_background();
                });
                self.apply_control();
                self.apply_quake();
            }
            Err(e) => self.error = Some(format!("Config error, keeping the previous config: {e}")),
        }
        self.win.dirty = true;
    }

    fn draw(&mut self) {
        let rects = self.pane_rects();
        // Đã nhìn tới thì gỡ chấm.
        if self.win.focused {
            for (id, _) in &rects {
                self.alerts.remove(id);
            }
        }
        let focus = self.focused_id();
        let (width, height) = self.window_size();
        let chrome = self.bar();
        let bar = chrome.height;
        let titles: Vec<String> = self
            .win.tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if let Some((_, typed)) = self.win.renaming.as_ref().filter(|(tab, _)| *tab == i) {
                    return format!("{typed}_");
                }
                let dot = if t.root.leaves().iter().any(|l| self.alerts.contains(l)) { "● " } else { "" };
                if let Some(name) = &t.name {
                    return if t.zoomed { format!("[zoom] {name}") } else { format!("{dot}{name}") };
                }
                let title = short_title(self.panes.get(&t.focus).map_or("", |p| p.title.as_str()));
                if t.zoomed { format!("[zoom] {title}") } else { format!("{dot}{title}") }
            })
            .collect();
        let target = chrome.tab_x(self.win.active);
        let pill_x = match self.win.pill_x {
            Some(x) if (x - target).abs() > 0.5 => x + (target - x) * 0.28,
            _ => target,
        };
        self.win.pill_x = Some(pill_x);
        let padding = self.padding();
        let smooth = if self.config.cursor.smooth { 0.35 } else { 1.0 };
        let content = self.content_rect();
        self.drop_stale_search();
        // Nội dung có thể vừa cuộn hoặc đổi dưới con trỏ.
        self.win.link = self.link_under_mouse();
        // Có chữ mới thì dò lại, nhưng không tự cuộn đi chỗ người dùng đang xem.
        if let Some(search) = self.win.search.as_mut().filter(|s| s.stale) {
            if let Some(pane) = self.panes.get(&search.pane) {
                search.scan(&pane.term.lock(), true);
            }
        }
        if self.win.splash.as_ref().is_some_and(Splash::done) {
            self.win.splash = None;
        }
        let (Some(gfx), Some(fonts)) = (self.win.gfx.as_mut(), self.win.fonts.as_mut()) else { return };
        let (renderer, theme) = (&mut gfx.renderer, &self.theme);
        renderer.begin(width, height);
        renderer.background(theme.bg, self.config.background.dim);
        self.win.animating = pill_x != target;

        for &(id, rect) in &rects {
            if let Some(pane) = self.panes.get_mut(&id) {
                pane.acknowledge();
                let focused = self.win.focused && focus == Some(id);
                let marks = self.win.search.as_ref().filter(|s| s.pane == id);
                let link = self.win.link.as_ref().filter(|(p, _)| *p == id).map(|(_, l)| &l.range);
                self.win.animating |=
                    draw_pane(renderer, fonts, theme, pane, rect, padding, focused, self.blink_on, smooth, marks, link, id);
            }
        }

        let head = focus.and_then(|id| self.panes.get(&id)).and_then(|p| p.cursor_box);
        match head.filter(|_| self.config.cursor.trail) {
            Some(head) => {
                let trail = self.win.trail.get_or_insert_with(|| Trail::new(head));
                if let Some(tail) = trail.follow(head, fonts.cell_width * 1.5) {
                    renderer.polygon(&trail::outline(tail, head), theme.cursor, 0.6);
                    self.win.animating = true;
                }
            }
            None => self.win.trail = None,
        }

        // Đường phân ô, và vạch màu trên ô đang chọn khi có nhiều ô.
        if rects.len() > 1 {
            for &(id, r) in &rects {
                let line = mix(theme.bg, theme.muted, 0.5);
                if r.x > 0.0 {
                    renderer.rect(r.x - 1.0, r.y, 1.0, r.h, line, 1.0);
                }
                if r.y > bar {
                    renderer.rect(r.x, r.y - 1.0, r.w, 1.0, line, 1.0);
                }
                if focus == Some(id) {
                    renderer.rect(r.x, r.y, r.w, 2.0, theme.accent, 1.0);
                }
            }
        }

        // Ô tìm kiếm nổi ở góc trên phải của ô đang tìm.
        if let Some(s) = &self.win.search {
            if let Some(&(_, r)) = rects.iter().find(|(id, _)| *id == s.pane) {
                let (cw, ch) = (fonts.cell_width, fonts.cell_height);
                let margin = (ch * 0.4).round();
                let h = (ch * 1.6).round();
                let w = (cw * 36.0).min(r.w - margin * 2.0);
                let (x, y) = (r.x + r.w - w - margin, r.y + margin);
                let ty = y + ((h - ch) / 2.0).round();
                renderer.round(x, y, w, h, h / 2.0, 0.0, mix(theme.bg, theme.fg, 0.12), 0.97);
                renderer.round(x, y, w, h, h / 2.0, 1.0, theme.fg, 0.35);

                let counter = s.counter();
                let counter_w = counter.len() as f32 * cw;
                let counter_x = x + w - h / 2.0 - counter_w;
                draw_text(renderer, fonts, &counter, counter_x, ty, counter.len(), theme.muted, false);

                let left = x + h / 2.0;
                let room = (((counter_x - left) / cw) as usize).saturating_sub(2);
                let length = s.query.chars().count();
                // Từ khoá dài thì hiện phần cuối, chỗ đang gõ.
                let tail: String = s.query.chars().skip(length.saturating_sub(room)).collect();
                if length == 0 {
                    let hint = if self.config.window.language == "vi" { "Tìm…" } else { "Search…" };
                    draw_text(renderer, fonts, hint, left + cw * 0.5, ty, room, theme.muted, false);
                } else {
                    draw_text(renderer, fonts, &tail, left, ty, room, theme.fg, false);
                }
                let caret = left + tail.chars().count() as f32 * cw;
                renderer.rect(caret, ty, (cw * 0.15).max(1.0), ch, theme.cursor, 1.0);
            }
        }

        // Địa chỉ thật ở góc dưới trái, để biết sẽ mở gì trước khi nhấp.
        if let Some((_, link)) = &self.win.link {
            let (cw, ch) = (fonts.cell_width, fonts.cell_height);
            let max = ((width as f32 / cw) as usize).saturating_sub(4);
            let w = (link.url.chars().count().min(max) as f32 + 2.0) * cw;
            let h = (ch * 1.4).round();
            let y = height as f32 - h - 4.0;
            renderer.round(4.0, y, w, h, h / 4.0, 0.0, mix(theme.bg, theme.fg, 0.12), 0.97);
            draw_text(renderer, fonts, &link.url, 4.0 + cw, y + ((h - ch) / 2.0).round(), max, theme.fg, false);
        }

        // Nhãn góc dưới phải: chế độ chép, hoặc chương trình khác vừa gõ vào.
        for &(id, r) in &rects {
            let copying = self.panes.get(&id).is_some_and(|p| p.term.lock().mode().contains(TermMode::VI));
            let label = if copying {
                "COPY"
            } else if self.marks.contains_key(&id) {
                "AI"
            } else {
                continue;
            };
            let (cw, ch) = (fonts.cell_width, fonts.cell_height);
            let (w, h) = (cw * (label.len() as f32 + 2.0), (ch * 1.3).round());
            let (x, y) = (r.x + r.w - w - 6.0, r.y + r.h - h - 6.0);
            renderer.round(x, y, w, h, h / 2.0, 0.0, theme.accent, 0.92);
            draw_text(renderer, fonts, label, x + cw, y + ((h - ch) / 2.0).round(), label.len(), theme.bg, true);
        }

        if let Some(splash) = &self.win.splash {
            splash.draw(renderer, fonts, theme, content);
            self.win.animating |= splash.moving();
        }

        if bar > 0.0 {
            // Lớp phủ nhẹ để thanh tách khỏi nội dung mà vẫn thấy nền mờ.
            renderer.rect(0.0, 0.0, width as f32, bar, theme.bar, 0.25);
            chrome.draw(renderer, fonts, theme, &titles, self.win.active, pill_x, self.win.hover, self.win.focused);
            if self.awake.is_some() {
                let x = width as f32 - fonts.cell_width * 7.0;
                let y = ((bar - fonts.cell_height) / 2.0).round();
                draw_text(renderer, fonts, "awake", x, y, 5, theme.accent, false);
            }
        }

        if let Some((message, _)) = &self.win.notice {
            let (cw, ch) = (fonts.cell_width, fonts.cell_height);
            let max = ((width as f32 / cw) as usize).saturating_sub(6);
            // Chữ rộng gấp đôi (CJK) có thể dài hơn khung, chấp nhận.
            let w = (message.chars().count().min(max) as f32 + 3.0) * cw;
            let h = (ch * 1.7).round();
            let (x, y) = (((width as f32 - w) / 2.0).round(), bar + 10.0);
            renderer.round(x, y, w, h, h / 2.0, 0.0, mix(theme.bg, theme.fg, 0.14), 0.97);
            renderer.round(x, y, w, h, h / 2.0, 1.0, theme.accent, 0.8);
            draw_text(renderer, fonts, message, x + cw * 1.5, y + ((h - ch) / 2.0).round(), max, theme.fg, false);
        }

        if let Some(error) = &self.error {
            let h = fonts.cell_height * 1.5;
            let y = height as f32 - h;
            let red = theme.ansi[1];
            renderer.rect(0.0, y, width as f32, h, mix(theme.bg, red, 0.3), 1.0);
            let max = (width as f32 / fonts.cell_width) as usize;
            draw_text(renderer, fonts, error, fonts.cell_width, y + fonts.cell_height * 0.25, max.saturating_sub(2), theme.fg, false);
        }

        if let Some(menu) = &self.win.menu {
            menu.draw(renderer, fonts, theme, (width, height));
        }

        if self.win.settings {
            settings::draw(renderer, fonts, theme, (width, height), &self.config);
        }
        if let Some(confirm) = &self.win.confirm {
            let many = !self.others.is_empty();
            confirm.draw(renderer, fonts, theme, (width, height), self.config.window.language == "vi", many);
        }

        renderer.finish(theme.bg, self.config.window.opacity.clamp(0.2, 1.0));
        if let Some(path) = &self.options.screenshot {
            if self.started.elapsed() >= self.options.screenshot_after {
                if let Err(e) = renderer.save_bmp(path) {
                    self.failure = Some(e.to_string());
                }
            }
        }
        let _ = gfx.surface.swap_buffers(&gfx.context);
        self.win.dirty = false;
    }

    /// Ô (cột, dòng) trong khung nhìn của pane đang chọn, kèm nửa trái/phải.
    fn cell_at(&self, x: f32, y: f32) -> Option<(usize, usize, Side)> {
        let id = self.focused_id()?;
        let rect = self.pane_rects().into_iter().find(|(p, _)| *p == id)?.1;
        let pane = self.panes.get(&id)?;
        let fonts = self.win.fonts.as_ref()?;
        let fx = ((x - rect.x - self.padding()) / fonts.cell_width).max(0.0);
        let fy = ((y - rect.y - self.padding()) / fonts.cell_height).max(0.0);
        let side = if fx.fract() < 0.5 && (fx as usize) < pane.size.cols { Side::Left } else { Side::Right };
        Some(((fx as usize).min(pane.size.cols - 1), (fy as usize).min(pane.size.rows - 1), side))
    }

    fn grid_point(&self, col: usize, row: usize) -> Option<Point> {
        let offset = self.focused_pane()?.term.lock().grid().display_offset();
        Some(viewport_to_point(offset, Point::new(row, Column(col))))
    }

    /// Ứng dụng (vim, htop...) đang tự xử lý chuột; giữ Shift để chọn chữ.
    fn mouse_grabbed(&self) -> bool {
        !self.mods.shift_key() && self.mode().intersects(TermMode::MOUSE_MODE)
    }

    fn report_mouse(&mut self, code: u8, pressed: bool) {
        let Some((col, row, _)) = self.cell_at(self.win.mouse.0, self.win.mouse.1) else { return };
        let sgr = self.mode().contains(TermMode::SGR_MOUSE);
        let code = code + 4 * self.mods.shift_key() as u8 + 8 * self.mods.alt_key() as u8 + 16 * self.mods.control_key() as u8;
        let bytes = if sgr {
            format!("\x1b[<{code};{};{}{}", col + 1, row + 1, if pressed { 'M' } else { 'm' }).into_bytes()
        } else if col < 223 && row < 223 {
            let code = if pressed { code } else { 3 };
            vec![0x1b, b'[', b'M', 32 + code, 33 + col as u8, 33 + row as u8]
        } else {
            return;
        };
        if let Some(p) = self.focused_pane() {
            p.write(bytes);
        }
    }

    fn mouse_down(&mut self, el: &ActiveEventLoop, button: MouseButton) {
        let (x, y) = self.win.mouse;
        if self.confirm_click(el) {
            return;
        }
        if self.settings_click() {
            return;
        }
        if self.menu_click(el) {
            return;
        }
        // Bấm ra ngoài thanh thì giữ tên đang gõ.
        if y >= self.bar_height() {
            self.finish_rename();
        }
        if button == MouseButton::Left {
            if let (Some(direction), Some(g)) = (self.edge(x, y), &self.win.gfx) {
                let _ = g.window.drag_resize_window(direction);
                return;
            }
        }
        if y < self.bar_height() {
            self.bar_down(el, button);
            return;
        }
        if button == MouseButton::Left {
            if let Some(d) = self.divider_at(x, y) {
                // Nhấp đúp vào đường chia: trả về chia đôi.
                if self.win.divider_click.elapsed() < Duration::from_millis(400) {
                    self.win.tabs[self.win.active].root.set_ratio(&d.path, 0.5);
                    self.relayout();
                } else {
                    self.win.drag = Some(Drag { path: d.path, side_by_side: d.side_by_side, area: d.area });
                }
                self.win.divider_click = Instant::now();
                return;
            }
        }
        if let Some((id, _)) = self.pane_rects().into_iter().find(|(_, r)| r.contains(x, y)) {
            self.win.tabs[self.win.active].focus = id;
            self.win.dirty = true;
        }
        if button == MouseButton::Left {
            if let Some((_, link)) = self.link_under_mouse() {
                if let Err(e) = links::open(&link.url) {
                    self.error = Some(format!("cannot open link: {e}"));
                    self.win.dirty = true;
                }
                return;
            }
        }
        self.drop_stale_search();
        self.win.pressed = Some(button);
        if self.mouse_grabbed() {
            let code = match button {
                MouseButton::Left => 0,
                MouseButton::Middle => 1,
                MouseButton::Right => 2,
                _ => return,
            };
            self.report_mouse(code, true);
            return;
        }
        match button {
            MouseButton::Left => {
                let Some((col, row, side)) = self.cell_at(x, y) else { return };
                let Some(point) = self.grid_point(col, row) else { return };
                let (at, count) = self.win.last_click;
                let count = if at.elapsed() < Duration::from_millis(400) { count % 3 + 1 } else { 1 };
                self.win.last_click = (Instant::now(), count);
                let kind = match count {
                    2 => SelectionType::Semantic,
                    3 => SelectionType::Lines,
                    _ if self.mods.control_key() => SelectionType::Block,
                    _ => SelectionType::Simple,
                };
                if let Some(p) = self.focused_pane() {
                    p.term.lock().selection = Some(Selection::new(kind, point, side));
                }
                self.win.selecting = true;
                self.win.dirty = true;
            }
            // Chuột phải: có vùng chọn thì chép, không thì dán.
            MouseButton::Right => {
                if self.copy() {
                    self.clear_selection();
                } else {
                    self.paste();
                }
            }
            _ => {}
        }
    }

    fn bar_down(&mut self, el: &ActiveEventLoop, button: MouseButton) {
        let hit = self.bar().hit(self.win.mouse.0, self.win.mouse.1);
        if button == MouseButton::Middle {
            if let Hit::Tab(i) = hit {
                self.request_close(el, Closing::Tab(i));
            }
            return;
        }
        if button == MouseButton::Right {
            match hit {
                Hit::NewTab => self.open_profile_menu(self.win.mouse.0, self.bar_height()),
                Hit::Tab(i) if i < self.win.tabs.len() => self.open_tab_menu(i, self.win.mouse.0, self.bar_height()),
                _ => {}
            }
            return;
        }
        if button != MouseButton::Left {
            return;
        }
        if !matches!(hit, Hit::Tab(_)) {
            self.finish_rename();
        }
        match hit {
            Hit::Close => self.request_close(el, Closing::Window),
            Hit::Minimize => {
                if let Some(g) = &self.win.gfx {
                    g.window.set_minimized(true);
                }
            }
            Hit::Maximize => self.toggle_maximize(),
            Hit::Tab(i) => {
                if self.win.renaming.as_ref().is_some_and(|(tab, _)| *tab != i) {
                    self.finish_rename();
                }
                self.press_tab(i);
            }
            Hit::NewTab => self.new_tab(),
            Hit::Settings => self.toggle_settings(),
            Hit::Drag => {
                if self.win.bar_click.elapsed() < Duration::from_millis(400) {
                    self.toggle_maximize();
                } else if let Some(g) = &self.win.gfx {
                    let _ = g.window.drag_window();
                }
                self.win.bar_click = Instant::now();
            }
        }
    }

    fn toggle_maximize(&self) {
        if let Some(g) = &self.win.gfx {
            g.window.set_maximized(!g.window.is_maximized());
        }
    }

    /// Cập nhật trạng thái rê chuột trên thanh và hình con trỏ.
    fn hover(&mut self) {
        let (x, y) = self.win.mouse;
        let edge = self.edge(x, y);
        let hover = (edge.is_none() && y < self.bar_height()).then(|| self.bar().hit(x, y));
        let divider = self.win.drag.as_ref().map(|d| d.side_by_side).or_else(|| {
            (edge.is_none() && hover.is_none() && self.win.pressed.is_none())
                .then(|| self.divider_at(x, y).map(|d| d.side_by_side))
                .flatten()
        });
        let link = edge.is_none() && hover.is_none() && self.link_under_mouse().is_some();
        if let Some(g) = &self.win.gfx {
            g.window.set_cursor(match edge {
                Some(d) => CursorIcon::from(d),
                None if divider == Some(true) => CursorIcon::ColResize,
                None if divider == Some(false) => CursorIcon::RowResize,
                None if hover.is_some() => CursorIcon::Default,
                None if link => CursorIcon::Pointer,
                None => CursorIcon::Text,
            });
        }
        if hover != self.win.hover {
            self.win.hover = hover;
            self.win.dirty = true;
        }
    }

    fn mouse_up(&mut self, el: &ActiveEventLoop, button: MouseButton) {
        if button == MouseButton::Left {
            // Kéo tab ra khỏi thanh thì tách thành cửa sổ riêng.
            if let Some(tab) = self.win.tab_drag.take() {
                let ((x, y), (w, _)) = (self.win.mouse, self.window_size());
                if x < 0.0 || x > w as f32 || y < 0.0 || y > self.bar_height() * 3.0 {
                    self.detach_tab(el, tab);
                    return;
                }
            }
        }
        if button == MouseButton::Left && self.win.drag.take().is_some() {
            return;
        }
        if self.win.selecting && button == MouseButton::Left {
            self.win.selecting = false;
            if self.config.selection.copy_on_select {
                self.copy();
            }
        } else if self.win.pressed == Some(button) && self.mouse_grabbed() {
            let code = match button {
                MouseButton::Left => 0,
                MouseButton::Middle => 1,
                MouseButton::Right => 2,
                _ => return,
            };
            self.report_mouse(code, false);
        }
        self.win.pressed = None;
    }

    fn mouse_move(&mut self) {
        let Some((col, row, side)) = self.cell_at(self.win.mouse.0, self.win.mouse.1) else { return };
        if self.win.selecting {
            let Some(point) = self.grid_point(col, row) else { return };
            if let Some(p) = self.focused_pane() {
                if let Some(s) = p.term.lock().selection.as_mut() {
                    s.update(point, side);
                }
            }
            self.win.dirty = true;
        } else if self.mouse_grabbed() && self.win.reported_cell != (col, row) {
            self.win.reported_cell = (col, row);
            let mode = self.mode();
            match self.win.pressed {
                Some(MouseButton::Left) if mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION) => {
                    self.report_mouse(32, true)
                }
                None if mode.contains(TermMode::MOUSE_MOTION) => self.report_mouse(35, true),
                _ => {}
            }
        }
    }

    fn wheel(&mut self, delta: MouseScrollDelta) {
        let ch = self.win.fonts.as_ref().map_or(16.0, |f| f.cell_height);
        self.win.scroll_rest += match delta {
            MouseScrollDelta::LineDelta(_, y) => y * 3.0,
            MouseScrollDelta::PixelDelta(p) => p.y as f32 / ch,
        };
        let lines = self.win.scroll_rest.trunc() as i32;
        if lines == 0 {
            return;
        }
        self.win.scroll_rest -= lines as f32;
        let mode = self.mode();
        if self.mouse_grabbed() {
            for _ in 0..lines.abs() {
                self.report_mouse(if lines > 0 { 64 } else { 65 }, true);
            }
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) && !self.mods.shift_key() {
            let key = if lines > 0 { b"\x1bOA" } else { b"\x1bOB" };
            if let Some(p) = self.focused_pane() {
                p.write(key.repeat(lines.unsigned_abs() as usize));
            }
        } else {
            self.scroll(Scroll::Delta(lines));
        }
    }

    fn term_event(&mut self, el: &ActiveEventLoop, id: u64, event: Event) {
        let Some(pane) = self.panes.get_mut(&id) else { return };
        match event {
            Event::Wakeup | Event::MouseCursorDirty | Event::CursorBlinkingChange => {
                if let Some(s) = self.win.search.as_mut().filter(|s| s.pane == id) {
                    s.stale = true;
                }
                self.win.dirty = true;
            }
            Event::Title(t) => {
                pane.title = t;
                self.win.dirty = true;
            }
            Event::ResetTitle => {
                pane.title.clear();
                self.win.dirty = true;
            }
            Event::PtyWrite(text) => pane.write(text.into_bytes()),
            Event::ColorRequest(i, format) => {
                let color = indexed(i, &self.theme, Some(pane.term.lock().colors()));
                pane.write(format(color).into_bytes());
            }
            Event::TextAreaSizeRequest(format) => {
                let size: WindowSize = pane.size.into();
                pane.write(format(size).into_bytes());
            }
            // Chỉ cho ứng dụng ghi clipboard (OSC 52), không cho đọc.
            Event::ClipboardStore(_, text) => {
                if let Some(c) = self.clipboard() {
                    let _ = c.set_text(text);
                }
            }
            Event::Bell => self.bell(id),
            Event::ClipboardLoad(..) | Event::ChildExit(_) => {}
            Event::Exit => self.close_pane(el, id),
        }
    }
}

/// Khi đang kéo thả, cửa sổ chưa có focus nên Windows phải hỏi thẳng bàn phím.
fn shift_down(mods: ModifiersState) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
        // SAFETY: hàm chỉ đọc trạng thái phím.
        if unsafe { GetAsyncKeyState(VK_SHIFT as i32) } < 0 {
            return true;
        }
    }
    mods.shift_key()
}

/// Tuỳ chỉnh cửa sổ riêng theo hệ điều hành.
#[allow(unused_variables)]
fn platform_window(attributes: WindowAttributes, glass: bool, blur: bool) -> WindowAttributes {
    #[cfg(windows)]
    let attributes = {
        use winit::platform::windows::{BackdropType, CornerPreference, WindowAttributesExtWindows};
        let attributes = if blur { attributes.with_system_backdrop(BackdropType::TransientWindow) } else { attributes };
        if glass {
            attributes
                .with_decorations(false)
                .with_undecorated_shadow(true)
                .with_corner_preference(CornerPreference::Round)
        } else {
            attributes
        }
    };
    #[cfg(target_os = "macos")]
    let attributes = {
        use winit::platform::macos::WindowAttributesExtMacOS;
        if glass {
            attributes.with_titlebar_transparent(true).with_fullsize_content_view(true).with_title_hidden(true)
        } else {
            attributes
        }
    };
    // Icon cửa sổ: Windows lấy từ tài nguyên trong exe, Linux nạp điểm ảnh thô.
    // macOS lấy icon từ gói .app (assets/terminarus.icns).
    #[cfg(windows)]
    let attributes = {
        use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
        let icon = |size| winit::window::Icon::from_resource(1, Some(winit::dpi::PhysicalSize::new(size, size))).ok();
        attributes.with_window_icon(icon(32)).with_taskbar_icon(icon(256))
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let attributes = {
        let pixels = include_bytes!("../assets/icon-128.rgba").to_vec();
        attributes.with_window_icon(winit::window::Icon::from_rgba(pixels, 128, 128).ok())
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let attributes = if glass { attributes.with_decorations(false) } else { attributes };
    attributes
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.gfx.is_none() {
            if let Err(e) = self.create_window(el) {
                self.failure = Some(e);
                el.exit();
            }
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Term(id, event) => {
                if self.switch_to_pane(id) {
                    self.term_event(el, id, event);
                }
            }
            UserEvent::ConfigChanged => self.reload(),
            UserEvent::PicturePicked(result) => self.picture_picked(result),
            UserEvent::SoundPicked(result) => self.sound_picked(result),
            UserEvent::Directory(id, path) => {
                if let Some(p) = self.panes.get_mut(&id) {
                    p.directory = Some(path);
                }
            }
            UserEvent::Prompt(id) => self.command_finished(id),
            UserEvent::Summon => self.summon(),
            UserEvent::Control(request) => self.control_request(request),
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        // Gõ `exit` ở ô cuối thì lần sau mở trống.
        self.save_session();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if !self.switch_to_window(id) {
            return;
        }
        match event {
            WindowEvent::CloseRequested => self.request_close(el, Closing::Window),
            WindowEvent::DroppedFile(path) => self.dropped(path),
            WindowEvent::Resized(size) => {
                if let (Some(g), Some(w), Some(h)) =
                    (&self.win.gfx, NonZeroU32::new(size.width), NonZeroU32::new(size.height))
                {
                    debug_assert!(g.context.is_current());
                    g.surface.resize(&g.context, w, h);
                    if g.window.is_minimized() != Some(true) {
                        self.win.size = (size.width, size.height);
                    }
                    self.relayout();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => self.rebuild_fonts(),
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Focused(f) => {
                self.win.focused = f || self.options.screenshot.is_some();
                self.win.dirty = true;
                if self.mode().contains(TermMode::FOCUS_IN_OUT) {
                    if let Some(p) = self.focused_pane() {
                        p.write(if f { &b"\x1b[I"[..] } else { &b"\x1b[O"[..] });
                    }
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.mods = m.state();
                self.hover();
                self.update_link();
            }
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } if event.state == ElementState::Pressed => {
                self.blink_on = true;
                self.blink_at = Instant::now() + BLINK;
                self.dismiss_splash();
                let base = event.key_without_modifiers();
                if self.confirm_key(el, &event.logical_key) {
                    return;
                }
                if self.settings_key(&event.logical_key) {
                    return;
                }
                if self.overlay_key(el, &event.logical_key, event.text.as_deref()) {
                    return;
                }
                if self.search_key(&event.logical_key, &base, event.text.as_deref()) {
                    return;
                }
                if self.copy_mode_key(&event.logical_key, &base) {
                    return;
                }
                if let Some(action) = self.keymap.lookup(&base, self.mods) {
                    self.run(el, action);
                } else if let Some(bytes) =
                    keys::encode(&event.logical_key, &base, event.text.as_deref(), self.mods, self.mode())
                {
                    if event.logical_key == Key::Named(NamedKey::Enter) && self.mods.is_empty() {
                        if let Some(id) = self.focused_id() {
                            self.started_command(id);
                        }
                    }
                    if let Some(p) = self.focused_pane() {
                        let mut term = p.term.lock();
                        term.selection = None;
                        term.scroll_display(Scroll::Bottom);
                        drop(term);
                        p.write(bytes);
                    }
                    self.win.dirty = true;
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => {
                if self.win.confirm.is_some() || self.win.settings {
                    return;
                }
                if self.win.renaming.is_some() {
                    self.type_name(&text);
                } else if self.win.search.is_some() {
                    self.type_search(&text);
                } else if let Some(p) = self.focused_pane() {
                    p.write(text.into_bytes());
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.win.mouse = (position.x as f32, position.y as f32);
                if self.confirm_hover() || self.settings_hover() {
                    return;
                }
                if self.win.menu.is_some() {
                    self.menu_hover();
                    return;
                }
                self.drag_tab();
                self.hover();
                self.update_link();
                if self.win.drag.is_some() {
                    self.drag_divider();
                } else if self.win.pressed.is_some() || self.win.hover.is_none() {
                    self.mouse_move();
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => {
                self.dismiss_splash();
                self.mouse_down(el, button);
            }
            WindowEvent::MouseInput { state: ElementState::Released, button, .. } => self.mouse_up(el, button),
            WindowEvent::MouseWheel { delta, .. } if !self.win.settings => {
                self.dismiss_splash();
                self.wheel(delta);
            }
            WindowEvent::CursorLeft { .. } => {
                self.win.hover = None;
                self.win.dirty = true;
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let mut wake: Option<Instant> = None;
        let mut sooner = |t: Instant| wake = Some(wake.map_or(t, |w| w.min(t)));

        let mut blinking = false;
        self.each_window(|app| {
            blinking |= app.win.focused && app.focused_pane().is_some_and(|p| p.term.lock().cursor_style().blinking);
        });
        let mut blinked = false;
        if blinking {
            if now >= self.blink_at {
                self.blink_on = !self.blink_on;
                self.blink_at = now + BLINK;
                blinked = true;
            }
            sooner(self.blink_at);
        } else {
            self.blink_on = true;
        }

        while self.sent < self.options.send.len() {
            let due = self.started + self.send_after;
            if now < due {
                sooner(due);
                break;
            }
            let line = self.options.send[self.sent].clone();
            self.sent += 1;
            // "action:ten" chạy một hành động, còn lại gõ vào shell.
            match line.strip_prefix("action:") {
                Some(name) => {
                    let map = HashMap::from([("f24".to_string(), name.to_string())]);
                    let key = Key::Named(NamedKey::F24);
                    if let Ok(Some(a)) = Keymap::new(&map).map(|m| m.lookup(&key, ModifiersState::empty())) {
                        self.run(el, a);
                        // Chờ hành động xong mà không chặn vòng sự kiện: ConPTY còn đợi trả lời.
                        self.send_after = self.started.elapsed() + Duration::from_millis(1500);
                    }
                }
                None if line.starts_with("find:") => self.type_search(&line[5..]),
                None => {
                    if let Some(id) = self.focused_id() {
                        self.started_command(id);
                        self.panes[&id].write(format!("{line}\r").into_bytes());
                    }
                }
            }
        }

        if self.options.screenshot.is_some() {
            let due = self.started + self.options.screenshot_after;
            if now >= due {
                self.draw();
                el.exit();
                return;
            }
            sooner(due);
        }

        self.each_window(|app| {
            if let Some(t) = app.expire(now) {
                sooner(t);
            }
            app.win.dirty |= blinked && app.win.focused;
            if app.step_slide() {
                sooner(now + FRAME);
            }
            if let Some(s) = &app.win.splash {
                if s.moving() {
                    app.win.animating = true;
                } else {
                    sooner(s.next_change());
                }
            }
            if app.win.animating {
                sooner(now + FRAME);
                app.win.dirty = true;
            }
            if app.win.dirty {
                if let Some(g) = &app.win.gfx {
                    g.window.request_redraw();
                }
            }
        });
        self.save_session_now_and_then();
        el.set_control_flow(wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
