//! Ảnh nền: đọc ảnh, làm nhoè, tính vùng vẽ, và ghi lựa chọn vào file cấu hình.
use std::path::Path;

use image::imageops::FilterType;

use crate::config::{BackgroundConfig, SAMPLE};

/// Cạnh dài nhất giữ lại; đủ cho màn 2K mà không tốn RAM thừa.
const MAX_SIDE: u32 = 2560;

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn load(config: &BackgroundConfig) -> Result<Picture, String> {
    let mut img = image::open(&config.image).map_err(|e| format!("could not open background image {}: {e}", config.image))?;
    if img.width().max(img.height()) > MAX_SIDE {
        img = img.resize(MAX_SIDE, MAX_SIDE, FilterType::Triangle);
    }
    let mut rgba = img.to_rgba8();
    if config.blur > 0.0 {
        // Thu nhỏ rồi mới làm nhoè: nhanh hơn và texture cũng nhẹ hơn.
        let k = (config.blur / 3.0).max(1.0);
        let (w, h) = (((rgba.width() as f32 / k) as u32).max(1), ((rgba.height() as f32 / k) as u32).max(1));
        rgba = image::imageops::resize(&rgba, w, h, FilterType::Triangle);
        rgba = image::imageops::fast_blur(&rgba, config.blur / k);
    }
    // Ảnh nền luôn đặc: bỏ độ trong suốt của PNG.
    for p in rgba.pixels_mut() {
        p[3] = 255;
    }
    Ok(Picture { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() })
}

/// Vùng vẽ [x, y, rộng, cao] và toạ độ ảnh [u0, v0, u1, v1] cho cửa sổ `win`.
pub fn place(fit: &str, win: (f32, f32), img: (f32, f32)) -> ([f32; 4], [f32; 4]) {
    let full = [0.0, 0.0, win.0, win.1];
    match fit {
        "tile" => (full, [0.0, 0.0, win.0 / img.0, win.1 / img.1]),
        "contain" => {
            let k = (win.0 / img.0).min(win.1 / img.1);
            let (w, h) = (img.0 * k, img.1 * k);
            ([(win.0 - w) / 2.0, (win.1 - h) / 2.0, w, h], [0.0, 0.0, 1.0, 1.0])
        }
        // cover: phủ kín, cắt đều hai bên
        _ => {
            let k = (win.0 / img.0).max(win.1 / img.1);
            let (u, v) = (win.0 / (img.0 * k), win.1 / (img.1 * k));
            (full, [(1.0 - u) / 2.0, (1.0 - v) / 2.0, (1.0 + u) / 2.0, (1.0 + v) / 2.0])
        }
    }
}

pub fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["jpg", "jpeg", "png"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Đặt hoặc bỏ một khoá, giữ nguyên chú thích và các mục khác.
/// `section` rỗng là phần đầu file.
pub fn with_value(text: &str, section: &str, key: &str, value: Option<toml_edit::Value>) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("the config file has an error: {e}"))?;
    let table: &mut dyn toml_edit::TableLike = if section.is_empty() {
        doc.as_table_mut()
    } else {
        let item = doc.entry(section).or_insert(toml_edit::table());
        item.as_table_like_mut().ok_or(format!("[{section}] is not a table"))?
    };
    match value {
        // Giữ chú thích đứng cùng dòng với giá trị cũ.
        Some(mut value) => match table.get_mut(key).and_then(|i| i.as_value_mut()) {
            Some(old) => {
                *value.decor_mut() = old.decor().clone();
                *old = value;
            }
            None => {
                table.insert(key, toml_edit::Item::Value(value));
            }
        },
        None => {
            table.remove(key);
        }
    }
    Ok(doc.to_string())
}

pub fn save_value(config_path: &Path, section: &str, key: &str, value: Option<toml_edit::Value>) -> Result<(), String> {
    let text = match std::fs::read_to_string(config_path) {
        Ok(t) => t.trim_start_matches('\u{feff}').to_string(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => SAMPLE.to_string(),
        Err(e) => return Err(e.to_string()),
    };
    let next = with_value(&text, section, key, value)?;
    let write = || {
        if let Some(dir) = config_path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(config_path, next)
    };
    write().map_err(|e| format!("could not write the config file: {e}"))
}

pub fn save_image(config_path: &Path, image: Option<&str>) -> Result<(), String> {
    save_value(config_path, "background", "image", image.map(Into::into))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_crops_evenly() {
        let (rect, uv) = place("cover", (100.0, 100.0), (200.0, 100.0));
        assert_eq!(rect, [0.0, 0.0, 100.0, 100.0]);
        assert_eq!(uv, [0.25, 0.0, 0.75, 1.0]);
        assert_eq!(place("contain", (100.0, 100.0), (200.0, 100.0)).0, [0.0, 25.0, 100.0, 50.0]);
    }

    #[test]
    fn setting_the_image_keeps_comments() {
        let text = "# ghi chu cua toi\ntheme = \"light\"\n\n[background]\ndim = 0.3 # toi\n";
        let set = with_value(text, "background", "image", Some("D:\\anh.jpg".into())).unwrap();
        assert!(set.contains("# ghi chu cua toi") && set.contains("dim = 0.3 # toi"));
        assert!(crate::config::Config::parse(&set).is_ok_and(|c| c.background.image == "D:\\anh.jpg"));
        let cleared = with_value(&set, "background", "image", None).unwrap();
        assert!(!cleared.contains("image"));
        let themed = with_value(&cleared, "", "theme", Some("gruvbox".into())).unwrap();
        let coloured = with_value(&themed, "colors", "cursor", Some("#ffffff".into())).unwrap();
        let parsed = crate::config::Config::parse(&coloured).expect("still valid");
        assert!(parsed.theme == "gruvbox" && parsed.colors.cursor.as_deref() == Some("#ffffff"));
    }
}
