//! Ảnh hiện trong terminal, theo giao thức OSC 1337 của iTerm2.
//!
//! ConPTY của Windows bỏ mã ảnh Kitty và Sixel, chỉ cho OSC 1337 đi qua.
//! Mỗi ảnh được neo vào một ô đánh dấu (hyperlink "tnimg:N") trong lưới, nên
//! cuộn, lịch sử và xoá màn hình tự đúng mà không phải theo dõi riêng.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Tiền tố hyperlink của ô neo ảnh.
pub const ANCHOR: &str = "tnimg:";
/// Ảnh cao tối đa ngần này ô.
pub const MAX_ROWS: usize = 200;
/// Tổng dung lượng điểm ảnh giữ cho một ô; vượt thì bỏ ảnh cũ nhất.
const BUDGET: usize = 96 * 1024 * 1024;
const LONGEST_SIDE: u32 = 2048;

pub struct Picture {
    /// RGBA đã nhân sẵn alpha.
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Khung mong muốn tính theo ô chữ, nếu chương trình có nói.
    pub cols: Option<usize>,
    pub rows: Option<usize>,
}

#[derive(Default)]
pub struct Pictures {
    next: u64,
    map: BTreeMap<u64, Arc<Picture>>,
    bytes: usize,
}

pub type Store = Arc<Mutex<Pictures>>;

impl Pictures {
    pub fn get(&self, id: u64) -> Option<Arc<Picture>> {
        self.map.get(&id).cloned()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn add(&mut self, picture: Picture) -> u64 {
        self.next += 1;
        self.bytes += picture.rgba.len();
        self.map.insert(self.next, Arc::new(picture));
        while self.bytes > BUDGET && self.map.len() > 1 {
            if let Some((_, old)) = self.map.pop_first() {
                self.bytes -= old.rgba.len();
            }
        }
        self.next
    }
}

/// Chuỗi đưa vào lưới để đánh dấu chỗ đặt ảnh `id`, con trỏ đứng nguyên.
pub fn marker(id: u64) -> String {
    format!("\x1b]8;;{ANCHOR}{id}\x1b\\ \x1b]8;;\x1b\\\x08")
}

fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for &c in text {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        bits = (bits << 6) | v as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

/// Giải mã phần sau "1337;File=": `khoá=giá trị;...:dữ liệu base64`.
pub fn decode(payload: &[u8]) -> Option<Picture> {
    let colon = payload.iter().position(|&b| b == b':')?;
    let header = std::str::from_utf8(&payload[..colon]).ok()?;
    let (mut inline, mut cols, mut rows) = (false, None, None);
    for pair in header.split(';') {
        let (key, value) = pair.split_once('=')?;
        match key {
            "inline" => inline = value == "1",
            // Chỉ nhận số ô; "px", "%" và "auto" thì tự tính theo ảnh.
            "width" => cols = value.parse().ok().filter(|&n| n > 0),
            "height" => rows = value.parse().ok().filter(|&n: &usize| n > 0 && n <= MAX_ROWS),
            _ => {}
        }
    }
    // inline=0 là tải file về, không phải hiện.
    if !inline {
        return None;
    }
    let data = base64(&payload[colon + 1..])?;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut picture = reader.decode().ok()?;
    if picture.width() > LONGEST_SIDE || picture.height() > LONGEST_SIDE {
        picture = picture.thumbnail(LONGEST_SIDE, LONGEST_SIDE);
    }
    let mut rgba = picture.into_rgba8();
    for p in rgba.pixels_mut() {
        let a = p[3] as u16;
        for c in 0..3 {
            p[c] = (p[c] as u16 * a / 255) as u8;
        }
    }
    let (width, height) = rgba.dimensions();
    Some(Picture { rgba: rgba.into_raw(), width, height, cols, rows })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_an_inline_png() {
        // PNG 1x1 đỏ, trong suốt một nửa.
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DQAAAEgQGALFXOsAAAAABJRU5ErkJggg==";
        let p = decode(format!("inline=1;width=4;height=2:{png}").as_bytes()).unwrap();
        assert_eq!((p.width, p.height, p.cols, p.rows), (1, 1, Some(4), Some(2)));
        assert!(decode(format!("width=4:{png}").as_bytes()).is_none(), "không inline thì bỏ");
        assert!(decode(b"inline=1:!!!").is_none());
    }

    #[test]
    fn base64_round() {
        assert_eq!(base64(b"VGVybWluYXJ1cw==").unwrap(), b"Terminarus");
    }
}
