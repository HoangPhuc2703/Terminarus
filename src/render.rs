//! Vẽ bằng OpenGL: mọi thứ là hình chữ nhật, gom lại một lần vẽ.
use std::collections::HashMap;

use alacritty_terminal::vte::ansi::Rgb;
use glow::HasContext;

use crate::font::{Fonts, Raster};

const ATLAS: u32 = 1024;
const FLOATS: usize = 13;

const VERTEX: &str = r#"#version 330 core
layout(location = 0) in vec2 pos;
layout(location = 1) in vec2 uv;
layout(location = 2) in vec4 color;
layout(location = 3) in float mode;
layout(location = 4) in vec4 shape;
out vec4 v_shape;
uniform vec2 screen;
out vec2 v_uv;
out vec4 v_color;
flat out int v_mode;
void main() {
    gl_Position = vec4(pos.x / screen.x * 2.0 - 1.0, 1.0 - pos.y / screen.y * 2.0, 0.0, 1.0);
    v_uv = uv;
    v_color = color;
    v_mode = int(mode);
    v_shape = shape;
}
"#;

const FRAGMENT: &str = r#"#version 330 core
in vec2 v_uv;
in vec4 v_color;
flat in int v_mode;
in vec4 v_shape;
uniform sampler2D atlas;
out vec4 frag;
void main() {
    if (v_mode == 0) frag = v_color;
    else if (v_mode == 1) frag = v_color * texture(atlas, v_uv).a;
    else if (v_mode == 2) frag = texture(atlas, v_uv) * v_color.a;
    else {
        // Hình bo góc: uv = vị trí so với tâm, shape = nửa rộng, nửa cao, bán kính, viền.
        vec2 q = abs(v_uv) - v_shape.xy + v_shape.z;
        float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - v_shape.z;
        float cover = clamp(0.5 - d, 0.0, 1.0);
        if (v_shape.w > 0.0) {
            // Viền kính: sáng ở mép trên, mờ dần xuống dưới, loé nhẹ ở đáy.
            cover -= clamp(0.5 - (d + v_shape.w), 0.0, 1.0);
            float t = v_uv.y / v_shape.y * 0.5 + 0.5;
            cover *= mix(1.0, 0.2, smoothstep(0.0, 0.6, t)) + 0.35 * smoothstep(0.75, 1.0, t);
        }
        frag = v_color * cover;
    }
}
"#;

#[derive(Clone, Copy)]
struct Glyph {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    left: i32,
    top: i32,
    colored: bool,
}

pub struct Renderer {
    gl: glow::Context,
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    texture: glow::Texture,
    screen: Option<glow::UniformLocation>,
    vertices: Vec<f32>,
    glyphs: HashMap<(char, bool, bool, bool), Option<Glyph>>,
    /// Chữ ghép, tra theo mã hình thay vì ký tự.
    ligatures: HashMap<(u16, bool, bool), Option<Glyph>>,
    /// Vị trí trống tiếp theo trong atlas: x, y, chiều cao hàng.
    shelf: (u32, u32, u32),
    atlas_full: bool,
    /// Bánh răng đã nạp vào atlas, theo cạnh (pixel).
    gear: Option<(u32, Glyph)>,
    size: (u32, u32),
    /// Độ hiện của những gì sắp vẽ (1 = đậm đủ).
    pub fade: f32,
    /// Ảnh trong terminal đã nạp lên GPU, kèm cờ "khung hình này có dùng".
    textures: HashMap<(u64, u64), (glow::Texture, bool)>,
    /// Đoạn đỉnh cần vẽ bằng texture riêng.
    switches: Vec<(usize, glow::Texture)>,
    /// Ảnh nền: texture, rộng, cao.
    image: Option<(glow::Texture, u32, u32)>,
    image_fit: String,
}

fn premultiplied(c: Rgb, a: f32) -> [f32; 4] {
    [c.r as f32 / 255.0 * a, c.g as f32 / 255.0 * a, c.b as f32 / 255.0 * a, a]
}

unsafe fn shader(gl: &glow::Context, kind: u32, src: &str) -> Result<glow::Shader, String> {
    let s = gl.create_shader(kind)?;
    gl.shader_source(s, src);
    gl.compile_shader(s);
    if !gl.get_shader_compile_status(s) {
        return Err(gl.get_shader_info_log(s));
    }
    Ok(s)
}

impl Renderer {
    pub fn new(gl: glow::Context) -> Result<Self, String> {
        // SAFETY: context GL đang current trên luồng này.
        unsafe {
            let program = gl.create_program()?;
            for (kind, src) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, FRAGMENT)] {
                let s = shader(&gl, kind, src)?;
                gl.attach_shader(program, s);
                gl.delete_shader(s);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let stride = (FLOATS * 4) as i32;
            for (i, (len, offset)) in [(2, 0), (2, 2), (4, 4), (1, 8), (4, 9)].into_iter().enumerate() {
                gl.enable_vertex_attrib_array(i as u32);
                gl.vertex_attrib_pointer_f32(i as u32, len, glow::FLOAT, false, stride, offset * 4);
            }
            let texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                ATLAS as i32,
                ATLAS as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            let screen = gl.get_uniform_location(program, "screen");
            Ok(Self {
                gl,
                program,
                vao,
                vbo,
                texture,
                screen,
                vertices: Vec::new(),
                glyphs: HashMap::new(),
                ligatures: HashMap::new(),
                shelf: (0, 0, 0),
                atlas_full: false,
                gear: None,
                size: (1, 1),
                fade: 1.0,
                textures: HashMap::new(),
                switches: Vec::new(),
                image: None,
                image_fit: String::new(),
            })
        }
    }

    /// Gọi khi đổi font: bỏ toàn bộ ký tự đã lưu.
    pub fn clear_glyphs(&mut self) {
        self.glyphs.clear();
        self.ligatures.clear();
        self.gear = None;
        self.shelf = (0, 0, 0);
        self.atlas_full = false;
    }

    /// Tên card đồ hoạ đang vẽ.
    pub fn gpu_name(&self) -> String {
        // SAFETY: context đang current.
        unsafe { self.gl.get_parameter_string(glow::RENDERER) }
    }

    pub fn has_background(&self) -> bool {
        self.image.is_some()
    }

    /// Thay ảnh nền. Bản sao trong RAM được giải phóng ngay sau khi nạp lên GPU.
    pub fn set_background(&mut self, picture: Option<crate::background::Picture>, fit: &str) {
        self.image_fit = fit.to_string();
        // SAFETY: context current; dữ liệu đúng width*height*4 byte.
        unsafe {
            if let Some((old, _, _)) = self.image.take() {
                self.gl.delete_texture(old);
            }
            let Some(p) = picture else { return };
            let Ok(texture) = self.gl.create_texture() else { return };
            self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            self.gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                p.width as i32,
                p.height as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&p.rgba)),
            );
            let wrap = if fit == "tile" { glow::REPEAT } else { glow::CLAMP_TO_EDGE };
            for (name, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, wrap),
                (glow::TEXTURE_WRAP_T, wrap),
            ] {
                self.gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
            }
            self.image = Some((texture, p.width, p.height));
        }
    }

    /// Vẽ ảnh nền và lớp phủ; gọi ngay sau `begin`.
    pub fn background(&mut self, tint: Rgb, dim: f32) {
        let Some((_, w, h)) = self.image else { return };
        let win = (self.size.0 as f32, self.size.1 as f32);
        let (r, uv) = crate::background::place(&self.image_fit, win, (w as f32, h as f32));
        // Sáu đỉnh đầu tiên được vẽ riêng với texture ảnh.
        self.quad(r[0], r[1], r[2], r[3], uv, [1.0; 4], 2.0);
        self.rect(r[0], r[1], r[2], r[3], tint, dim);
    }

    pub fn begin(&mut self, width: u32, height: u32) {
        self.size = (width, height);
        self.vertices.clear();
        self.switches.clear();
        if self.atlas_full {
            self.clear_glyphs();
        }
    }

    /// Vẽ phần `uv` của một ảnh vào khung cho trước. `key` để khỏi nạp lại.
    pub fn picture(&mut self, key: (u64, u64), p: &crate::picture::Picture, rect: [f32; 4], uv: [f32; 4]) {
        let texture = match self.textures.get_mut(&key) {
            Some((texture, used)) => {
                *used = true;
                *texture
            }
            None => {
                // SAFETY: context current; dữ liệu đúng width*height*4 byte.
                let Some(texture) = (unsafe { self.upload_picture(p) }) else { return };
                self.textures.insert(key, (texture, true));
                texture
            }
        };
        self.switches.push((self.vertices.len() / FLOATS, texture));
        self.quad(rect[0], rect[1], rect[2], rect[3], uv, [1.0; 4], 2.0);
    }

    unsafe fn upload_picture(&self, p: &crate::picture::Picture) -> Option<glow::Texture> {
        let gl = &self.gl;
        let texture = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            p.width as i32,
            p.height as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&p.rgba)),
        );
        for (name, value) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
        }
        Some(texture)
    }

    #[allow(clippy::too_many_arguments)]
    fn quad(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], color: [f32; 4], mode: f32) {
        let [u0, v0, u1, v1] = uv;
        let color = color.map(|c| c * self.fade);
        let corners = [
            (x, y, u0, v0),
            (x + w, y, u1, v0),
            (x, y + h, u0, v1),
            (x + w, y, u1, v0),
            (x + w, y + h, u1, v1),
            (x, y + h, u0, v1),
        ];
        for (px, py, u, v) in corners {
            self.vertices.extend_from_slice(&[px, py, u, v, color[0], color[1], color[2], color[3], mode]);
            self.vertices.extend_from_slice(&[0.0; 4]);
        }
    }

    /// Hình chữ nhật bo góc. `border` > 0 thì chỉ vẽ viền.
    #[allow(clippy::too_many_arguments)]
    pub fn round(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, border: f32, color: Rgb, alpha: f32) {
        let start = self.vertices.len();
        let (hw, hh) = (w / 2.0, h / 2.0);
        self.quad(x, y, w, h, [-hw, -hh, hw, hh], premultiplied(color, alpha), 3.0);
        let radius = radius.min(hw).min(hh);
        for v in self.vertices[start..].chunks_mut(FLOATS) {
            v[9..].copy_from_slice(&[hw, hh, radius, border]);
        }
    }

    /// Đa giác lồi, mỗi đỉnh (x, y, độ đậm).
    pub fn polygon(&mut self, points: &[(f32, f32, f32)], color: Rgb, alpha: f32) {
        for i in 1..points.len().saturating_sub(1) {
            for (x, y, weight) in [points[0], points[i], points[i + 1]] {
                let c = premultiplied(color, alpha * weight).map(|c| c * self.fade);
                self.vertices.extend_from_slice(&[x, y, 0.0, 0.0, c[0], c[1], c[2], c[3], 0.0]);
                self.vertices.extend_from_slice(&[0.0; 4]);
            }
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgb, alpha: f32) {
        self.quad(x, y, w, h, [0.0; 4], premultiplied(color, alpha), 0.0);
    }

    fn glyph(&mut self, fonts: &mut Fonts, key: (char, bool, bool, bool)) -> Option<Glyph> {
        if let Some(g) = self.glyphs.get(&key) {
            return *g;
        }
        let glyph = fonts.rasterize(key.0, key.1, key.2, key.3).and_then(|r| self.upload(r));
        // Atlas đầy thì đừng ghi nhớ "không có", để khung sau vẽ lại được.
        if glyph.is_some() || !self.atlas_full {
            self.glyphs.insert(key, glyph);
        }
        glyph
    }

    /// Chép một hình vào chỗ trống kế tiếp của atlas.
    fn upload(&mut self, r: Raster) -> Option<Glyph> {
        let (mut x, mut y, mut row) = self.shelf;
        if r.width >= ATLAS || r.height >= ATLAS {
            return None;
        }
        if x + r.width + 1 > ATLAS {
            (x, y, row) = (0, y + row + 1, 0);
        }
        if y + r.height > ATLAS {
            self.atlas_full = true;
            return None;
        }
        self.shelf = (x + r.width + 1, y, row.max(r.height));
        // SAFETY: vùng ghi nằm trong atlas, dữ liệu đủ width*height*4 byte.
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            self.gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                x as i32,
                y as i32,
                r.width as i32,
                r.height as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&r.pixels)),
            );
        }
        Some(Glyph { x, y, width: r.width, height: r.height, left: r.left, top: r.top, colored: r.colored })
    }

    /// Vẽ icon bánh răng trong ô vuông cạnh `side`, tâm tại (cx, cy).
    pub fn gear(&mut self, cx: f32, cy: f32, side: f32, color: Rgb, alpha: f32) {
        let side = side.round().max(1.0) as u32;
        let glyph = match self.gear {
            Some((cached, g)) if cached == side => g,
            _ => {
                let Some(g) = self.upload(crate::gear::rasterize(side)) else { return };
                self.gear = Some((side, g));
                g
            }
        };
        let a = ATLAS as f32;
        let uv = [glyph.x as f32 / a, glyph.y as f32 / a, (glyph.x + glyph.width) as f32 / a, (glyph.y + glyph.height) as f32 / a];
        let half = side as f32 / 2.0;
        self.quad((cx - half).round(), (cy - half).round(), side as f32, side as f32, uv, premultiplied(color, alpha), 1.0);
    }

    /// Vẽ một hình chữ ghép. Hình được phép rộng hơn một ô nên không thu nhỏ.
    #[allow(clippy::too_many_arguments)]
    pub fn ligature(&mut self, fonts: &mut Fonts, id: u16, bold: bool, italic: bool, x: f32, y: f32, color: Rgb) {
        let key = (id, bold, italic);
        let glyph = match self.ligatures.get(&key) {
            Some(g) => *g,
            None => {
                let g = fonts.rasterize_glyph(id, bold, italic).and_then(|r| self.upload(r));
                if g.is_some() || !self.atlas_full {
                    self.ligatures.insert(key, g);
                }
                g
            }
        };
        let Some(g) = glyph else { return };
        let a = ATLAS as f32;
        let uv = [g.x as f32 / a, g.y as f32 / a, (g.x + g.width) as f32 / a, (g.y + g.height) as f32 / a];
        let (gx, gy) = ((x + g.left as f32).round(), y + fonts.baseline - g.top as f32);
        let mode = if g.colored { 2.0 } else { 1.0 };
        self.quad(gx, gy, g.width as f32, g.height as f32, uv, premultiplied(color, 1.0), mode);
    }

    /// Vẽ một ký tự vào ô có góc trên trái (x, y), rộng `cells` ô.
    #[allow(clippy::too_many_arguments)]
    pub fn text_cell(&mut self, fonts: &mut Fonts, c: char, bold: bool, italic: bool, x: f32, y: f32, cells: f32, color: Rgb) {
        if c == ' ' || c.is_control() {
            return;
        }
        let (cw, ch) = (fonts.cell_width, fonts.cell_height);
        if self.boxed(c, x, y, cw, ch, color) {
            return;
        }
        let Some(g) = self.glyph(fonts, (c, bold, italic, false)) else { return };
        let (mut gx, mut gy) = (x + g.left as f32, y + fonts.baseline - g.top as f32);
        let (mut w, mut h) = (g.width as f32, g.height as f32);
        // Emoji và ký tự font dự phòng quá cỡ thì thu vừa ô.
        let room = cw * cells;
        if w > room * 1.15 || h > ch * 1.15 {
            let k = (room / w).min(ch / h);
            (w, h) = (w * k, h * k);
            (gx, gy) = (x + (room - w) / 2.0, y + (ch - h) / 2.0);
        }
        let a = ATLAS as f32;
        let uv = [g.x as f32 / a, g.y as f32 / a, (g.x + g.width) as f32 / a, (g.y + g.height) as f32 / a];
        let mode = if g.colored { 2.0 } else { 1.0 };
        self.quad(gx, gy, w, h, uv, premultiplied(color, 1.0), mode);
    }

    /// Chữ giao diện (font tỉ lệ), cắt bằng "…" nếu dài quá `max` pixel.
    #[allow(clippy::too_many_arguments)]
    pub fn label(&mut self, fonts: &mut Fonts, text: &str, x: f32, y: f32, max: f32, color: Rgb, alpha: f32) {
        let full: f32 = text.chars().map(|c| fonts.ui_advance(c)).sum();
        let limit = if full > max { max - fonts.ui_advance('…') } else { max };
        let mut pen = x;
        let mut shown: Vec<char> = Vec::new();
        let mut used = 0.0;
        for c in text.chars() {
            used += fonts.ui_advance(c);
            if used > limit {
                break;
            }
            shown.push(c);
        }
        if full > max {
            shown.push('…');
        }
        for c in shown {
            if c != ' ' {
                if let Some(g) = self.glyph(fonts, (c, false, false, true)) {
                    let a = ATLAS as f32;
                    let uv = [g.x as f32 / a, g.y as f32 / a, (g.x + g.width) as f32 / a, (g.y + g.height) as f32 / a];
                    let (gx, gy) = (pen + g.left as f32, y + fonts.baseline - g.top as f32);
                    let mode = if g.colored { 2.0 } else { 1.0 };
                    self.quad(gx, gy, g.width as f32, g.height as f32, uv, premultiplied(color, alpha), mode);
                }
            }
            pen += fonts.ui_advance(c);
        }
    }

    /// Ký tự kẻ khung và khối vẽ bằng hình để các ô nối liền nhau.
    fn boxed(&mut self, c: char, x: f32, y: f32, w: f32, h: f32, color: Rgb) -> bool {
        // trái, phải, lên, xuống
        let arms = match c {
            '─' | '━' => [true, true, false, false],
            '│' | '┃' => [false, false, true, true],
            '┌' => [false, true, false, true],
            '┐' => [true, false, false, true],
            '└' => [false, true, true, false],
            '┘' => [true, false, true, false],
            '├' => [false, true, true, true],
            '┤' => [true, false, true, true],
            '┬' => [true, true, false, true],
            '┴' => [true, true, true, false],
            '┼' => [true, true, true, true],
            _ => return self.block(c, x, y, w, h, color),
        };
        let light = (h / 16.0).round().max(1.0);
        let t = if c == '━' || c == '┃' { light * 2.0 } else { light };
        let (mx, my) = (x + ((w - t) / 2.0).floor(), y + ((h - t) / 2.0).floor());
        let [left, right, up, down] = arms;
        if left {
            self.rect(x, my, mx + t - x, t, color, 1.0);
        }
        if right {
            self.rect(mx, my, x + w - mx, t, color, 1.0);
        }
        if up {
            self.rect(mx, y, t, my + t - y, color, 1.0);
        }
        if down {
            self.rect(mx, my, t, y + h - my, color, 1.0);
        }
        true
    }

    fn block(&mut self, c: char, x: f32, y: f32, w: f32, h: f32, color: Rgb) -> bool {
        let n = c as u32;
        match n {
            0x2580 => self.rect(x, y, w, (h / 2.0).round(), color, 1.0),
            // ▁ .. █: phần dưới, theo phần tám
            0x2581..=0x2588 => {
                let part = (h * (n - 0x2580) as f32 / 8.0).round();
                self.rect(x, y + h - part, w, part, color, 1.0);
            }
            // ▉ .. ▏: phần trái
            0x2589..=0x258F => self.rect(x, y, (w * (0x2590 - n) as f32 / 8.0).round(), h, color, 1.0),
            0x2590 => self.rect(x + (w / 2.0).round(), y, w - (w / 2.0).round(), h, color, 1.0),
            0x2591..=0x2593 => self.rect(x, y, w, h, color, (n - 0x2590) as f32 * 0.25),
            0x2594 => self.rect(x, y, w, (h / 8.0).round(), color, 1.0),
            0x2595 => {
                let part = (w / 8.0).round();
                self.rect(x + w - part, y, part, h, color, 1.0);
            }
            0x2596..=0x259F => {
                let (mx, my) = ((w / 2.0).round(), (h / 2.0).round());
                let quads = [(x, y, mx, my), (x + mx, y, w - mx, my), (x, y + my, mx, h - my), (x + mx, y + my, w - mx, h - my)];
                for (i, (qx, qy, qw, qh)) in quads.into_iter().enumerate() {
                    if quadrants(c) & (1 << i) != 0 {
                        self.rect(qx, qy, qw, qh, color, 1.0);
                    }
                }
            }
            _ => return false,
        }
        true
    }

    pub fn finish(&mut self, clear: Rgb, alpha: f32) {
        let [r, g, b, a] = premultiplied(clear, alpha);
        // SAFETY: context current; mảng float được đọc đúng bằng kích thước byte của nó.
        unsafe {
            let gl = &self.gl;
            gl.viewport(0, 0, self.size.0 as i32, self.size.1 as i32);
            gl.clear_color(r, g, b, a);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.use_program(Some(self.program));
            gl.uniform_2_f32(self.screen.as_ref(), self.size.0 as f32, self.size.1 as f32);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let bytes = std::slice::from_raw_parts(self.vertices.as_ptr().cast::<u8>(), self.vertices.len() * 4);
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
            let total = (self.vertices.len() / FLOATS) as i32;
            let mut first = 0;
            if let (Some((image, _, _)), true) = (self.image, total >= 6) {
                gl.bind_texture(glow::TEXTURE_2D, Some(image));
                gl.draw_arrays(glow::TRIANGLES, 0, 6);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
                first = 6;
            }
            // Mỗi ảnh là sáu đỉnh dùng texture riêng, xen giữa phần còn lại.
            let mut at = first;
            for &(start, texture) in &self.switches {
                let start = start as i32;
                gl.draw_arrays(glow::TRIANGLES, at, start - at);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.draw_arrays(glow::TRIANGLES, start, 6);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
                at = start + 6;
            }
            gl.draw_arrays(glow::TRIANGLES, at, total - at);
            // Ảnh không còn trên màn hình thì trả bộ nhớ GPU.
            self.textures.retain(|_, (texture, used)| {
                let keep = std::mem::replace(used, false);
                if !keep {
                    gl.delete_texture(*texture);
                }
                keep
            });
        }
    }

    /// Đọc khung hình hiện tại ra file BMP (dùng cho --screenshot).
    pub fn save_bmp(&self, path: &std::path::Path) -> std::io::Result<()> {
        let (w, h) = self.size;
        let mut px = vec![0u8; (w * h * 4) as usize];
        // SAFETY: bộ đệm đúng w*h*4 byte.
        unsafe {
            self.gl.read_pixels(
                0,
                0,
                w as i32,
                h as i32,
                glow::BGRA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut px)),
            );
        }
        let mut out = Vec::with_capacity(54 + px.len());
        out.extend_from_slice(b"BM");
        for v in [54 + px.len() as u32, 0, 54, 40, w, h] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&[1, 0, 32, 0]);
        out.extend_from_slice(&[0; 24]);
        out.extend_from_slice(&px);
        std::fs::write(path, out)
    }
}

/// Các phần tư được tô: 1 trên trái, 2 trên phải, 4 dưới trái, 8 dưới phải.
fn quadrants(c: char) -> u8 {
    match c {
        '▘' => 1,
        '▝' => 2,
        '▖' => 4,
        '▗' => 8,
        '▚' => 1 | 8,
        '▞' => 2 | 4,
        '▛' => 1 | 2 | 4,
        '▜' => 1 | 2 | 8,
        '▙' => 1 | 4 | 8,
        '▟' => 2 | 4 | 8,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_quadrant_character_is_drawn() {
        for n in 0x2596..=0x259F {
            assert_ne!(quadrants(char::from_u32(n).unwrap()), 0, "U+{n:04X}");
        }
        assert_eq!(quadrants('▛') | quadrants('▗'), 15);
    }
}
