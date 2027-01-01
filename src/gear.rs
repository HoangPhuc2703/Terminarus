//! Icon bánh răng (Font Awesome "gear"): đổi path SVG thành mặt nạ alpha đúng cỡ.
use crate::font::Raster;

/// Chỉ gồm các lệnh tuyệt đối M, L, C, z.
const PATH: &str = "M249.9 176.3C243.4 179.5 237.1 183.1 231.1 187.2C222.9 192.7 212.6 194.1 203.1 191L131.4 167.2L93.5 232.8L150 283.1C157.4 289.7 161.3 299.3 160.7 309.2C160.2 316.4 160.2 323.8 160.7 331C161.4 340.9 157.4 350.5 150 357.1L93.5 407.3L131.4 473L203.1 449.2C212.5 446.1 222.8 447.5 231.1 453C237.1 457 243.4 460.7 249.9 463.9C258.8 468.3 265.1 476.5 267.1 486.2L282.3 560.2L358.1 560.2L373.3 486.2C375.3 476.5 381.7 468.3 390.5 463.9C397 460.7 403.3 457.1 409.3 453C417.5 447.5 427.8 446.1 437.3 449.2L509 473L546.9 407.3L490.4 357.1C483 350.5 479.1 340.9 479.7 331C479.9 327.4 480.1 323.8 480.1 320.1C480.1 316.4 480 312.8 479.7 309.2C479 299.3 483 289.7 490.4 283.1L546.9 232.9L509 167.2L437.3 191C427.9 194.1 417.6 192.7 409.3 187.2C403.3 183.2 397 179.5 390.5 176.3C381.6 171.9 375.3 163.7 373.3 154L358.1 80L282.3 80L267.1 154C265.1 163.7 258.7 171.9 249.9 176.3zM358.2 48C373.4 48 386.5 58.7 389.5 73.5L404.7 147.5C412.5 151.3 420.1 155.7 427.3 160.6L499 136.8C513.4 132 529.2 138 536.8 151.2L574.7 216.9C582.3 230.1 579.6 246.7 568.2 256.8L511.9 307C512.5 315.6 512.5 324.5 511.9 333L568.4 383.2C579.8 393.3 582.4 410 574.9 423.1L537 488.8C529.4 502 513.6 508 499.2 503.2L427.5 479.4C420.3 484.2 412.8 488.6 404.9 492.5L389.7 566.5C386.6 581.4 373.5 592 358.4 592L282.6 592C267.4 592 254.3 581.3 251.3 566.5L236.1 492.5C228.3 488.7 220.7 484.3 213.5 479.4L141.5 503.2C127.1 508 111.3 502 103.7 488.8L65.8 423.2C58.2 410.1 60.9 393.4 72.3 383.3L128.7 333C128.1 324.4 128.1 315.5 128.7 307L72.2 256.8C60.8 246.7 58.2 230 65.7 216.9L103.7 151.2C111.3 138 127.1 132 141.5 136.8L213.2 160.6C220.4 155.8 227.9 151.4 235.8 147.5L251 73.5C254.1 58.7 267.2 48 282.4 48L358.2 48zM264.3 320C264.3 350.8 289.2 375.7 320 375.7C350.8 375.7 375.7 350.8 375.7 320C375.7 289.2 350.8 264.3 320 264.3C289.2 264.3 264.3 289.2 264.3 320zM319.7 408C271.1 407.8 231.8 368.3 232 319.7C232.2 271.1 271.7 231.8 320.3 232C368.9 232.2 408.2 271.7 408 320.3C407.8 368.9 368.3 408.2 319.7 408z";

/// Vùng vuông chứa hình trong viewBox 640: góc (48, 48), cạnh 544.
const ORIGIN: f32 = 48.0;
const SPAN: f32 = 544.0;
/// Số mẫu mỗi chiều trong một pixel, để khử răng cưa.
const SAMPLES: u32 = 4;

type Edge = [(f32, f32); 2];

/// Duỗi path thành các đoạn thẳng, theo đơn vị của viewBox.
fn edges() -> Vec<Edge> {
    let mut out = Vec::new();
    let (mut at, mut start) = ((0.0, 0.0), (0.0, 0.0));
    let mut rest = PATH;
    while let Some(i) = rest.find(|c: char| c.is_ascii_alphabetic()) {
        let command = rest.as_bytes()[i];
        rest = &rest[i + 1..];
        let end = rest.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(rest.len());
        let n: Vec<f32> = rest[..end].split_whitespace().filter_map(|v| v.parse().ok()).collect();
        match command {
            b'M' => {
                at = (n[0], n[1]);
                start = at;
            }
            b'L' => {
                for p in n.chunks_exact(2) {
                    out.push([at, (p[0], p[1])]);
                    at = (p[0], p[1]);
                }
            }
            b'C' => {
                for c in n.chunks_exact(6) {
                    let from = at;
                    for step in 1..=8 {
                        let t = step as f32 / 8.0;
                        let u = 1.0 - t;
                        let mix = |a: f32, b: f32, c: f32, d: f32| {
                            u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
                        };
                        let next = (mix(from.0, c[0], c[2], c[4]), mix(from.1, c[1], c[3], c[5]));
                        out.push([at, next]);
                        at = next;
                    }
                }
            }
            _ => {
                out.push([at, start]);
                at = start;
            }
        }
    }
    out
}

/// Ảnh `side` x `side`, độ phủ nằm ở kênh alpha; tô theo quy tắc nonzero.
pub fn rasterize(side: u32) -> Raster {
    let edges = edges();
    let unit = SPAN / (side * SAMPLES) as f32;
    let mut hits = vec![0u32; (side * side) as usize];
    let mut crossings = Vec::new();
    for row in 0..side * SAMPLES {
        let y = ORIGIN + (row as f32 + 0.5) * unit;
        crossings.clear();
        for &[a, b] in &edges {
            if (a.1 <= y) != (b.1 <= y) {
                let x = a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0);
                crossings.push((x, if b.1 > a.1 { 1 } else { -1 }));
            }
        }
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut winding, mut next) = (0, 0);
        for column in 0..side * SAMPLES {
            let x = ORIGIN + (column as f32 + 0.5) * unit;
            while next < crossings.len() && crossings[next].0 <= x {
                winding += crossings[next].1;
                next += 1;
            }
            if winding != 0 {
                hits[(row / SAMPLES * side + column / SAMPLES) as usize] += 1;
            }
        }
    }
    let pixels = hits.iter().flat_map(|&n| [255, 255, 255, (n * 255 / (SAMPLES * SAMPLES)) as u8]).collect();
    Raster { pixels, width: side, height: side, left: 0, top: 0, colored: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rim_is_filled_and_holes_are_empty() {
        let r = rasterize(544);
        // Toạ độ viewBox -> alpha.
        let alpha = |x: u32, y: u32| r.pixels[(((y - 48) * 544 + x - 48) * 4 + 3) as usize];
        assert_eq!(alpha(320, 320), 0, "lỗ trục");
        assert_eq!(alpha(320, 248), 255, "vành tròn giữa");
        assert_eq!(alpha(320, 150), 0, "khoảng rỗng trong thân");
        assert_eq!(alpha(320, 64), 255, "viền răng trên");
    }
}
