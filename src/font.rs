//! Tìm font hệ thống và vẽ từng ký tự ra bitmap.
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use fontdb::{Database, Family, Query, Style, Weight};
use swash::scale::{image::Content, Render, ScaleContext, Source, StrikeWith};
use swash::shape::ShapeContext;
use swash::text::Script;
use swash::zeno::{Angle, Format, Transform};
use swash::{FontRef, Setting, Tag};

type Data = Arc<dyn AsRef<[u8]> + Send + Sync>;

struct Face {
    data: Data,
    index: u32,
    weight: u16,
    italic: bool,
}

impl Face {
    fn font(&self) -> Option<FontRef<'_>> {
        FontRef::from_index((*self.data).as_ref(), self.index as usize)
    }
}

pub struct Raster {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    /// RGBA đã nhân alpha.
    pub pixels: Vec<u8>,
    pub colored: bool,
}

/// Một hình chữ sau khi ghép: (ô tính từ đầu đoạn, mã hình, lệch ngang).
pub type Shaped = Rc<[(usize, u16, f32)]>;

pub struct Fonts {
    ligatures: bool,
    shaper: ShapeContext,
    /// Kết quả xếp chữ đã tính, theo (đoạn chữ, đậm, nghiêng).
    shaped: HashMap<(String, bool, bool), Shaped>,
    db: Database,
    /// thường, đậm, nghiêng, đậm nghiêng
    faces: Vec<Face>,
    fallbacks: Vec<Option<Option<Face>>>,
    /// Tên họ font dự phòng; Nerd Font (nếu có) đứng đầu để có icon.
    fallback_names: Vec<String>,
    /// Font chữ tỉ lệ cho thanh tiêu đề.
    ui: Option<Face>,
    context: ScaleContext,
    px: f32,
    pub cell_width: f32,
    pub cell_height: f32,
    pub baseline: f32,
}

const MONO: &[&str] = &[
    "Cascadia Mono", "Cascadia Code", "Consolas", "SF Mono", "Menlo", "DejaVu Sans Mono",
    "Liberation Mono", "Noto Sans Mono", "Courier New",
];

/// Font có chữ ghép, được ưu tiên khi bật `ligatures` và người dùng không chọn font.
const LIGATURE_MONO: &str = "Cascadia Code";

const UI: &[&str] = &[
    "Segoe UI Variable Text", "Segoe UI", ".AppleSystemUIFont", "Helvetica Neue", "Inter", "Cantarell", "Noto Sans",
];

const FALLBACK: &[&str] = &[
    "Segoe UI Symbol", "Segoe UI Emoji", "Microsoft YaHei", "Yu Gothic", "Malgun Gothic",
    "Apple Color Emoji", "Apple Symbols", "PingFang SC",
    "Noto Color Emoji", "Noto Sans Symbols2", "Noto Sans CJK SC", "DejaVu Sans",
];

/// Chọn một Nerd Font đã cài, ưu tiên bản Mono.
fn nerd_family(db: &Database) -> Option<String> {
    let rank = |n: &str| {
        if n.ends_with("Nerd Font Mono") || n.ends_with(" NFM") {
            Some(0)
        } else if n.contains("Nerd Font") || n.ends_with(" NF") {
            Some(1)
        } else {
            None
        }
    };
    db.faces()
        .flat_map(|f| f.families.iter())
        .filter_map(|(name, _)| rank(name).map(|r| (r, !name.starts_with("JetBrains"), name.clone())))
        .min()
        .map(|(_, _, name)| name)
}

fn load(db: &Database, family: &str, bold: bool, italic: bool) -> Option<Face> {
    let id = db.query(&Query {
        families: &[Family::Name(family)],
        weight: if bold { Weight::BOLD } else { Weight::NORMAL },
        style: if italic { Style::Italic } else { Style::Normal },
        ..Query::default()
    })?;
    load_id(db, id)
}

fn load_id(db: &Database, id: fontdb::ID) -> Option<Face> {
    let info = db.face(id)?;
    let (weight, italic) = (info.weight.0, info.style != Style::Normal);
    // SAFETY: file font được ánh xạ bộ nhớ, chỉ đọc; giả định không ai sửa file font khi đang chạy.
    let (data, index) = unsafe { db.clone().make_shared_face_data(id) }?;
    Some(Face { data, index, weight, italic })
}

impl Fonts {
    pub fn new(family: &str, px: f32, line_height: f32, ligatures: bool) -> Result<Self, String> {
        let mut db = Database::new();
        db.load_system_fonts();
        let mut names: Vec<&str> = Vec::new();
        if !family.is_empty() {
            if load(&db, family, false, false).is_none() {
                return Err(format!("font \"{family}\" not found"));
            }
            names.push(family);
        }
        if ligatures {
            names.push(LIGATURE_MONO);
        }
        names.extend_from_slice(MONO);

        let family = names.iter().find(|n| load(&db, n, false, false).is_some()).map(|n| n.to_string());
        let mut faces = Vec::new();
        for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
            let face = match &family {
                Some(f) => load(&db, f, bold, italic),
                None => db.faces().find(|f| f.monospaced).map(|f| f.id).and_then(|id| load_id(&db, id)),
            };
            faces.push(face.ok_or("no monospace font found")?);
        }

        let fallback_names: Vec<String> =
            nerd_family(&db).into_iter().chain(FALLBACK.iter().map(|s| s.to_string())).collect();
        let ui = UI.iter().find_map(|n| load(&db, n, false, false));
        let mut fonts = Self {
            ligatures,
            shaper: ShapeContext::new(),
            shaped: HashMap::new(),
            ui,
            db,
            faces,
            fallbacks: fallback_names.iter().map(|_| None).collect(),
            fallback_names,
            context: ScaleContext::new(),
            px,
            cell_width: 0.0,
            cell_height: 0.0,
            baseline: 0.0,
        };
        fonts.measure(line_height).ok_or("font hong")?;
        Ok(fonts)
    }

    fn measure(&mut self, line_height: f32) -> Option<()> {
        let font = self.faces[0].font()?;
        let m = font.metrics(&[]).scale(self.px);
        let glyph = font.charmap().map('M');
        let advance = font.glyph_metrics(&[]).scale(self.px).advance_width(glyph);
        let natural = m.ascent + m.descent + m.leading;
        self.cell_width = advance.round().max(1.0);
        self.cell_height = (natural * line_height).round().max(1.0);
        self.baseline = ((self.cell_height - m.ascent - m.descent) / 2.0 + m.ascent).round();
        Some(())
    }

    /// Bề ngang của một ký tự giao diện.
    pub fn ui_advance(&self, c: char) -> f32 {
        let font = self.ui.as_ref().and_then(Face::font);
        font.and_then(|f| {
            let g = f.charmap().map(c);
            (g != 0).then(|| f.glyph_metrics(&[]).scale(self.px).advance_width(g).round())
        })
        .unwrap_or(self.cell_width)
    }

    pub fn rasterize(&mut self, c: char, bold: bool, italic: bool, ui: bool) -> Option<Raster> {
        let style = bold as usize + 2 * italic as usize;
        let ui_glyph = if ui {
            self.ui.as_ref().and_then(Face::font).map(|f| f.charmap().map(c)).filter(|&g| g != 0)
        } else {
            None
        };
        let mut glyph = match ui_glyph {
            Some(g) => g,
            None => self.faces[style].font()?.charmap().map(c),
        };
        let mut fallback = None;
        if glyph == 0 {
            // Emoji thì hỏi font emoji trước để có màu.
            let emoji = c >= '\u{1F000}' || matches!(c, '✅' | '❌' | '❎' | '⭐' | '⚡' | '⛔' | '✨' | '❓' | '❗');
            let mut order: Vec<usize> = (0..self.fallback_names.len()).collect();
            if emoji {
                order.sort_by_key(|&i| !self.fallback_names[i].contains("Emoji"));
            }
            for i in order {
                if self.fallbacks[i].is_none() {
                    self.fallbacks[i] = Some(load(&self.db, &self.fallback_names[i], false, false));
                }
                let found = self.fallbacks[i].as_ref().and_then(|f| f.as_ref()).and_then(|f| f.font());
                if let Some(g) = found.map(|f| f.charmap().map(c)).filter(|&g| g != 0) {
                    glyph = g;
                    fallback = Some(i);
                    break;
                }
            }
        }
        let face = match fallback {
            Some(i) => self.fallbacks[i].as_ref()?.as_ref()?,
            None if ui_glyph.is_some() => self.ui.as_ref()?,
            None => &self.faces[style],
        };
        render(&mut self.context, face, glyph, self.px, bold, italic)
    }

    /// Vẽ một hình chữ theo mã trong font chính (dùng cho chữ ghép).
    pub fn rasterize_glyph(&mut self, glyph: u16, bold: bool, italic: bool) -> Option<Raster> {
        let face = &self.faces[bold as usize + 2 * italic as usize];
        render(&mut self.context, face, glyph, self.px, bold, italic)
    }

    /// Xếp một đoạn ký hiệu ASCII. Trả về rỗng nếu font không đổi hình nào,
    /// khi đó cứ vẽ từng ký tự như thường.
    pub fn shape(&mut self, text: &str, bold: bool, italic: bool) -> Shaped {
        if !self.ligatures {
            return Rc::from([]);
        }
        let key = (text.to_string(), bold, italic);
        if let Some(done) = self.shaped.get(&key) {
            return done.clone();
        }
        let mut out = Vec::new();
        let mut changed = false;
        if let Some(font) = self.faces[bold as usize + 2 * italic as usize].font() {
            let charmap = font.charmap();
            let mut shaper = self
                .shaper
                .builder(font)
                .script(Script::Latin)
                .size(self.px)
                .features([("calt", 1u16), ("liga", 1u16)])
                .build();
            shaper.add_str(text);
            shaper.shape_with(|cluster| {
                // Đoạn chỉ có ASCII nên vị trí byte cũng là vị trí ô.
                let column = cluster.source.start as usize;
                let original = text[column..].chars().next().map(|c| charmap.map(c));
                for g in cluster.glyphs {
                    changed |= original != Some(g.id);
                    out.push((column, g.id, g.x));
                }
            });
        }
        let done: Shaped = if changed { out.into() } else { Rc::from([]) };
        // Chặn trên để bộ nhớ không phình khi màn hình đầy ký hiệu ngẫu nhiên.
        if self.shaped.len() >= 4096 {
            self.shaped.clear();
        }
        self.shaped.insert(key, done.clone());
        done
    }
}

fn render(context: &mut ScaleContext, face: &Face, glyph: u16, px: f32, bold: bool, italic: bool) -> Option<Raster> {
    let font = face.font()?;
    let wght = Tag::from_be_bytes(*b"wght");
    let variable = font.variations().any(|v| v.tag() == wght);
    let mut scaler = context
        .builder(font)
        .size(px)
        .hint(false)
        .variations([Setting { tag: wght, value: if bold { 700.0 } else { 400.0 } }])
        .build();
    let mut render = Render::new(&[
        Source::ColorOutline(0),
        Source::ColorBitmap(StrikeWith::BestFit),
        Source::Outline,
    ]);
    render.format(Format::Alpha);
    if bold && !variable && face.weight < 600 {
        render.embolden(px / 32.0);
    }
    if italic && !face.italic {
        render.transform(Some(Transform::skew(Angle::from_degrees(12.0), Angle::ZERO)));
    }
    let image = render.render(&mut scaler, glyph)?;
    let (width, height) = (image.placement.width, image.placement.height);
    if width == 0 || height == 0 {
        return None;
    }
    let colored = image.content == Content::Color;
    let pixels = if colored {
        image
            .data
            .chunks_exact(4)
            .flat_map(|p| {
                let a = p[3] as u16;
                let mul = |v: u8| (v as u16 * a / 255) as u8;
                [mul(p[0]), mul(p[1]), mul(p[2]), p[3]]
            })
            .collect()
    } else {
        image.data.iter().flat_map(|&a| [a, a, a, a]).collect()
    };
    Some(Raster { left: image.placement.left, top: image.placement.top, width, height, pixels, colored })
}
