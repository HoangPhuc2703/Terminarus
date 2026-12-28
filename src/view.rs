//! Biến trạng thái terminal thành các hình cần vẽ.
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::term::search::Match;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Rgb};

use crate::config::Theme;
use crate::font::Fonts;
use crate::layout::Rect;
use crate::pane::Pane;
use crate::picture;
use crate::render::Renderer;
use crate::search::Search;

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Rgb { r: f(a.r, b.r), g: f(a.g, b.g), b: f(a.b, b.b) }
}

/// Màu theo chỉ số xterm 256 (kèm các màu đặc biệt của alacritty).
pub fn indexed(i: usize, theme: &Theme, overrides: Option<&Colors>) -> Rgb {
    if let Some(c) = overrides.and_then(|o| o[i]) {
        return c;
    }
    match i {
        0..=15 => theme.ansi[i],
        16..=231 => {
            let v = i - 16;
            let level = |n: usize| if n == 0 { 0 } else { (n * 40 + 55) as u8 };
            Rgb { r: level(v / 36), g: level(v / 6 % 6), b: level(v % 6) }
        }
        232..=255 => {
            let g = ((i - 232) * 10 + 8) as u8;
            Rgb { r: g, g, b: g }
        }
        i if i == NamedColor::Background as usize => theme.bg,
        i if i == NamedColor::Cursor as usize => theme.cursor,
        i if (NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize).contains(&i) => {
            mix(theme.ansi[i - NamedColor::DimBlack as usize], theme.bg, 0.35)
        }
        i if i == NamedColor::DimForeground as usize => mix(theme.fg, theme.bg, 0.35),
        _ => theme.fg,
    }
}

fn resolve(color: Color, theme: &Theme, colors: &Colors) -> Rgb {
    match color {
        Color::Spec(c) => c,
        Color::Indexed(i) => indexed(i as usize, theme, Some(colors)),
        Color::Named(n) => indexed(n as usize, theme, Some(colors)),
    }
}

/// Vẽ một ô terminal. Trả về true nếu con trỏ còn đang trượt.
#[allow(clippy::too_many_arguments)]
pub fn draw_pane(
    renderer: &mut Renderer,
    fonts: &mut Fonts,
    theme: &Theme,
    pane: &mut Pane,
    rect: Rect,
    padding: f32,
    focused: bool,
    blink_on: bool,
    smooth: f32,
    marks: Option<&Search>,
    link: Option<&Match>,
    id: u64,
) -> bool {
    let (cw, ch) = (fonts.cell_width, fonts.cell_height);
    let (ox, oy) = (rect.x + padding, rect.y + padding);
    let term = pane.term.lock();
    let content = term.renderable_content();
    let offset = content.display_offset as i32;
    let selection = content.selection;
    let cursor = content.cursor;
    let colors = content.colors;
    let blinking = term.cursor_style().blinking;

    let cursor_row = cursor.point.line.0 + offset;
    let cursor_visible = cursor.shape != CursorShape::Hidden
        && content.mode.intersects(TermMode::SHOW_CURSOR | TermMode::VI)
        && (0..pane.size.rows as i32).contains(&cursor_row);
    let solid_block = focused && cursor.shape == CursorShape::Block;

    // Vị trí con trỏ hiển thị, trượt dần tới đích.
    let mut moving = false;
    let mut at = (ox + cursor.point.column.0 as f32 * cw, oy + cursor_row as f32 * ch);
    if let (Some(prev), true) = (pane.cursor_at, smooth < 1.0) {
        let next = (prev.0 + (at.0 - prev.0) * smooth, prev.1 + (at.1 - prev.1) * smooth);
        if (next.0 - at.0).abs() > 0.5 || (next.1 - at.1).abs() > 0.5 {
            at = next;
            moving = true;
        }
    }
    pane.cursor_at = Some(at);
    let show = cursor_visible && (blink_on || !blinking || !focused);
    let beam = (ch / 16.0).round().max(1.0) * 2.0;
    pane.cursor_box = cursor_visible.then(|| match cursor.shape {
        CursorShape::Beam => [at.0, at.1, beam, ch],
        CursorShape::Underline => [at.0, at.1 + ch - beam, cw, beam],
        _ => [at.0, at.1, cw, ch],
    });

    let mut cells = Vec::with_capacity(pane.size.cols * pane.size.rows);
    for item in content.display_iter {
        let row = item.point.line.0 + offset;
        let col = item.point.column.0;
        let cell = item.cell;
        let flags = cell.flags;
        let (x, y) = (ox + col as f32 * cw, oy + row as f32 * ch);

        let mut fg = resolve(cell.fg, theme, colors);
        let mut bg = resolve(cell.bg, theme, colors);
        if flags.contains(Flags::DIM) {
            fg = mix(fg, bg, 0.35);
        }
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        let selected = selection.is_some_and(|s| s.contains(item.point));
        if selected {
            bg = theme.selection;
        }
        // Kết quả tìm kiếm: kết quả đang chọn tô đặc, còn lại tô nhạt.
        let found = marks.and_then(|s| {
            let i = s.matches.partition_point(|m| *m.end() < item.point);
            s.matches.get(i).filter(|m| m.contains(&item.point)).map(|_| i == s.current)
        });
        match found {
            Some(true) => (fg, bg) = (theme.bg, theme.accent),
            Some(false) => bg = mix(theme.bg, theme.accent, 0.35),
            None => {}
        }
        if selected || found.is_some() || bg != theme.bg {
            renderer.rect(x, y, cw, ch, bg, 1.0);
        }
        if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER | Flags::HIDDEN) {
            continue;
        }
        cells.push((item.point, x, y, fg, flags, cell.c, cell.zerowidth().map(<[char]>::to_vec)));
    }

    // Con trỏ khối nằm dưới chữ.
    if show && solid_block {
        renderer.rect(at.0, at.1, cw, ch, theme.cursor, 1.0);
    }

    let line = (ch / 16.0).round().max(1.0);
    for cell in &mut cells {
        if show && solid_block && !moving && cell.0 == cursor.point {
            cell.3 = theme.bg;
        }
    }
    // Các đoạn ký hiệu liền nhau được xếp chữ chung để ghép. Ô có con trỏ đứng riêng,
    // để khi sửa vẫn thấy đúng từng ký tự.
    let style = |f: Flags| (f.contains(Flags::BOLD), f.contains(Flags::ITALIC));
    let joins = |c: &(Point, f32, f32, Rgb, Flags, char, Option<Vec<char>>)| {
        is_symbol(c.5) && c.6.is_none() && !(cursor_visible && c.0 == cursor.point)
    };
    let mut drawn = vec![false; cells.len()];
    let mut start = 0;
    while start < cells.len() {
        let mut end = start + 1;
        if joins(&cells[start]) {
            while end < cells.len() && joins(&cells[end]) && {
                let (a, b) = (&cells[end - 1], &cells[end]);
                b.0.line == a.0.line && b.0.column.0 == a.0.column.0 + 1 && b.3 == a.3 && style(b.4) == style(a.4)
            } {
                end += 1;
            }
        }
        if end - start > 1 {
            let text: String = cells[start..end].iter().map(|c| c.5).collect();
            let (_, x, y, fg, flags, ..) = cells[start];
            let (bold, italic) = style(flags);
            let shaped = fonts.shape(&text, bold, italic);
            if !shaped.is_empty() {
                for &(column, id, dx) in shaped.iter() {
                    renderer.ligature(fonts, id, bold, italic, x + column as f32 * cw + dx, y, fg);
                }
                drawn[start..end].fill(true);
            }
        }
        start = end;
    }

    for ((point, x, y, fg, flags, c, zerowidth), drawn) in cells.into_iter().zip(drawn) {
        let wide = if flags.contains(Flags::WIDE_CHAR) { 2.0 } else { 1.0 };
        let (bold, italic) = (flags.contains(Flags::BOLD), flags.contains(Flags::ITALIC));
        if !drawn {
            renderer.text_cell(fonts, c, bold, italic, x, y, wide, fg);
        }
        for z in zerowidth.into_iter().flatten().filter(|&z| !crate::prompt::is_marker(z)) {
            renderer.text_cell(fonts, z, bold, italic, x, y, wide, fg);
        }
        if flags.intersects(Flags::ALL_UNDERLINES) || link.is_some_and(|l| l.contains(&point)) {
            renderer.rect(x, y + fonts.baseline + line, cw * wide, line, fg, 1.0);
            if flags.contains(Flags::DOUBLE_UNDERLINE) {
                renderer.rect(x, y + fonts.baseline + line * 3.0, cw * wide, line, fg, 1.0);
            }
        }
        if flags.contains(Flags::STRIKEOUT) {
            renderer.rect(x, y + (ch / 2.0).round(), cw * wide, line, fg, 1.0);
        }
    }

    if show && !solid_block {
        let (x, y) = at;
        match cursor.shape {
            CursorShape::Beam => renderer.rect(x, y, line * 2.0, ch, theme.cursor, 1.0),
            CursorShape::Underline => renderer.rect(x, y + ch - line * 2.0, cw, line * 2.0, theme.cursor, 1.0),
            // Ô không được chọn: chỉ vẽ viền.
            _ => {
                renderer.rect(x, y, cw, line, theme.cursor, 1.0);
                renderer.rect(x, y + ch - line, cw, line, theme.cursor, 1.0);
                renderer.rect(x, y, line, ch, theme.cursor, 1.0);
                renderer.rect(x + cw - line, y, line, ch, theme.cursor, 1.0);
            }
        }
    }

    draw_pictures(renderer, &term, pane, id, rect, (ox, oy), (cw, ch));

    // Thanh cuộn chỉ hiện khi đang xem lại lịch sử.
    if offset > 0 {
        let history = term.grid().history_size() as f32;
        let rows = pane.size.rows as f32;
        let h = (rect.h * rows / (rows + history)).max(24.0);
        let y = rect.y + (rect.h - h) * (1.0 - offset as f32 / history.max(1.0));
        renderer.rect(rect.x + rect.w - 4.0, y, 3.0, h, theme.muted, 0.8);
    }

    moving
}

/// Vẽ các ảnh có ô neo đang thấy được, hoặc ở ngay trên khung nhìn.
fn draw_pictures<T>(
    renderer: &mut Renderer,
    term: &Term<T>,
    pane: &Pane,
    id: u64,
    rect: Rect,
    (ox, oy): (f32, f32),
    (cw, ch): (f32, f32),
) {
    let store = pane.pictures.lock().unwrap_or_else(|e| e.into_inner());
    if store.is_empty() {
        return;
    }
    let grid = term.grid();
    let offset = grid.display_offset() as i32;
    let first = (-offset - picture::MAX_ROWS as i32).max(term.topmost_line().0);
    let last = term.screen_lines() as i32 - offset - 1;
    for line in first..=last {
        for column in 0..term.columns() {
            let Some(link) = grid[Line(line)][Column(column)].hyperlink() else { continue };
            let Some(n) = link.uri().strip_prefix(picture::ANCHOR).and_then(|n| n.parse().ok()) else { continue };
            let Some(p) = store.get(n) else { continue };
            // Vừa trong khung chương trình xin, giữ đúng tỉ lệ.
            let max_w = p.cols.map_or(p.width as f32, |c| c as f32 * cw);
            let max_h = p.rows.map_or(f32::MAX, |r| r as f32 * ch);
            let room = rect.x + rect.w - (ox + column as f32 * cw);
            let scale = (max_w.min(room) / p.width as f32).min(max_h / p.height as f32);
            let (w, h) = (p.width as f32 * scale, p.height as f32 * scale);
            let (x, y) = (ox + column as f32 * cw, oy + (line + offset) as f32 * ch);
            // Cắt phần thò ra khỏi ô.
            let (top, bottom) = (y.max(rect.y), (y + h).min(rect.y + rect.h));
            if bottom <= top {
                continue;
            }
            let uv = [0.0, (top - y) / h, 1.0, (bottom - y) / h];
            renderer.picture((id, n), &p, [x, top, w, bottom - top], uv);
        }
    }
}

/// Ký tự có thể tham gia chữ ghép khi lập trình.
fn is_symbol(c: char) -> bool {
    c.is_ascii_punctuation() && !matches!(c, '"' | '\'' | '`' | ',')
}

/// Vẽ một dòng chữ giao diện, cắt ở `max` ô.
#[allow(clippy::too_many_arguments)]
pub fn draw_text(
    renderer: &mut Renderer,
    fonts: &mut Fonts,
    text: &str,
    x: f32,
    y: f32,
    max: usize,
    color: Rgb,
    bold: bool,
) {
    let count = text.chars().count();
    let shown = if count > max { max.saturating_sub(1) } else { count };
    let tail = (count > max).then_some('…');
    for (i, c) in text.chars().take(shown).chain(tail).enumerate() {
        renderer.text_cell(fonts, c, bold, false, x + i as f32 * fonts.cell_width, y, 1.0, color);
    }
}
