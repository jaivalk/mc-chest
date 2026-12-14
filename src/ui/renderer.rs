use crate::ui::font;
use crate::vault::{Vault, ICON_SIZE};
use image::imageops::FilterType;
use std::collections::HashSet;

pub const COLS: usize = 9;
pub const ROWS: usize = 3;
pub const SLOTS_PER_PAGE: usize = COLS * ROWS;

pub const SLOT_SIZE: i32 = 42;
pub const SLOT_GAP: i32 = 2;
pub const GRID_PAD_X: i32 = 16;
pub const HEADER_H: i32 = 42;
pub const FOOTER_H: i32 = 32;

pub const WIN_W: i32 = GRID_PAD_X * 2 + COLS as i32 * SLOT_SIZE + (COLS as i32 - 1) * SLOT_GAP;
pub const WIN_H: i32 =
    HEADER_H + ROWS as i32 * SLOT_SIZE + (ROWS as i32 - 1) * SLOT_GAP + FOOTER_H + 10;

pub const CLOSE_BTN_RECT: (i32, i32, i32, i32) = (WIN_W - 28, 11, 18, 18);
pub const PREV_BTN_RECT: (i32, i32, i32, i32) = (WIN_W - 96, 11, 20, 18);
pub const NEXT_BTN_RECT: (i32, i32, i32, i32) = (WIN_W - 52, 11, 20, 18);

pub fn book_btn_rect(total_pages: usize) -> (i32, i32, i32, i32) {
    if total_pages > 1 {
        (WIN_W - 122, 10, 20, 20)
    } else {
        (WIN_W - 54, 10, 20, 20)
    }
}

pub struct ChestUiState {
    pub page: usize,
    pub hovered_slot: Option<usize>,
    pub hovered_book_btn: bool,
    pub is_drag_over: bool,
    pub search_query: String,
    pub chest_sprite_20: Vec<u8>,
    pub writable_book_18: Vec<u8>,
    pub selection_ring_48: Vec<u8>,
    /// `(from_global_slot, item_id, cursor_x, cursor_y)` while rearranging inside the chest.
    pub held_item: Option<(usize, u64, i32, i32)>,
    pub selected_ids: HashSet<u64>,
    pub marquee_px: i32,
}

impl ChestUiState {
    pub fn new() -> Self {
        let png = include_bytes!("../../assets/chest.png");
        let chest_sprite_20 = if let Ok(img) = image::load_from_memory(png) {
            img.resize_exact(20, 20, FilterType::Nearest)
                .to_rgba8()
                .into_raw()
        } else {
            vec![0u8; 20 * 20 * 4]
        };
        let book_png = include_bytes!("../../assets/items/writable_book.png");
        let writable_book_18 = if let Ok(img) = image::load_from_memory(book_png) {
            img.resize_exact(18, 18, FilterType::Nearest)
                .to_rgba8()
                .into_raw()
        } else {
            vec![0u8; 18 * 18 * 4]
        };
        let ring_png = include_bytes!("../../assets/hotbar_selection.png");
        let selection_ring_48 = if let Ok(img) = image::load_from_memory(ring_png) {
            img.resize_exact(48, 48, FilterType::Nearest)
                .to_rgba8()
                .into_raw()
        } else {
            vec![0u8; 48 * 48 * 4]
        };
        Self {
            page: 0,
            hovered_slot: None,
            hovered_book_btn: false,
            is_drag_over: false,
            search_query: String::new(),
            chest_sprite_20,
            writable_book_18,
            selection_ring_48,
            held_item: None,
            selected_ids: HashSet::new(),
            marquee_px: 0,
        }
    }

    pub fn total_pages(&self, max_slot: usize) -> usize {
        (max_slot / SLOTS_PER_PAGE) + 1
    }

    pub fn clamp_page(&mut self, max_slot: usize) {
        let max_p = self.total_pages(max_slot).saturating_sub(1);
        if self.page > max_p {
            self.page = max_p;
        }
    }
}

pub fn slot_rect(slot_idx: usize) -> (i32, i32, i32, i32) {
    let col = (slot_idx % COLS) as i32;
    let row = (slot_idx / COLS) as i32;
    let x = GRID_PAD_X + col * (SLOT_SIZE + SLOT_GAP);
    let y = HEADER_H + row * (SLOT_SIZE + SLOT_GAP);
    (x, y, SLOT_SIZE, SLOT_SIZE)
}

pub fn slot_at_point(px: i32, py: i32) -> Option<usize> {
    for i in 0..SLOTS_PER_PAGE {
        let (x, y, w, h) = slot_rect(i);
        if px >= x && px < x + w && py >= y && py < y + h {
            return Some(i);
        }
    }
    None
}

pub fn point_in_rect(px: i32, py: i32, r: (i32, i32, i32, i32)) -> bool {
    px >= r.0 && px < r.0 + r.2 && py >= r.1 && py < r.1 + r.3
}

/// Renders the entire Minecraft Chest UI into a top-down BGRA buffer (`WIN_W * WIN_H * 4`).
pub fn render(buf: &mut [u8], vault: &mut Vault, ui: &ChestUiState) {
    let w = WIN_W;
    let h = WIN_H;

    // 1. Classic Minecraft #C6C6C6 panel with black outer border + 3D bevel.
    fill_rect(buf, w, h, 0, 0, w, h, rgb(0xC6, 0xC6, 0xC6));
    stroke_rect(buf, w, h, 0, 0, w, h, 2, rgb(0x00, 0x00, 0x00));

    // Top & Left white highlight
    fill_rect(buf, w, h, 2, 2, w - 4, 3, rgb(0xFF, 0xFF, 0xFF));
    fill_rect(buf, w, h, 2, 2, 3, h - 4, rgb(0xFF, 0xFF, 0xFF));
    // Bottom & Right dark shadow
    fill_rect(buf, w, h, 2, h - 5, w - 4, 3, rgb(0x55, 0x55, 0x55));
    fill_rect(buf, w, h, w - 5, 2, 3, h - 4, rgb(0x55, 0x55, 0x55));

    // Drag-over emerald glow border
    if ui.is_drag_over {
        stroke_rect(buf, w, h, 4, 4, w - 8, h - 8, 3, rgb(0x44, 0xDD, 0x44));
    }

    // 2. Header: Chest icon + Item count / Search + Page buttons + Close button
    blit_rgba(buf, w, h, 14, 10, 20, 20, &ui.chest_sprite_20, 255);
    let count_label = if vault.items.len() == 1 {
        "1 item".to_string()
    } else {
        format!("{} items", vault.items.len())
    };
    if !ui.search_query.is_empty() {
        let q: String = format!("{count_label} | {}", ui.search_query)
            .chars()
            .take(26)
            .collect();
        draw_text(buf, w, h, 42, 16, &q, 1, rgb(0x1E, 0x5A, 0x1E), None);
    } else {
        draw_text(
            buf,
            w,
            h,
            42,
            16,
            &count_label,
            1,
            rgb(0x40, 0x40, 0x40),
            None,
        );
    }

    // Book & Quill button + conditional Pagination buttons (only shown when > 1 page) + Close button
    let total_pages = ui.total_pages(vault.max_slot());
    let b_rect = book_btn_rect(total_pages);
    if ui.hovered_book_btn {
        fill_rect(buf, w, h, b_rect.0, b_rect.1, b_rect.2, b_rect.3, rgb(0xE0, 0xE0, 0xE0));
        stroke_rect(buf, w, h, b_rect.0, b_rect.1, b_rect.2, b_rect.3, 1, rgb(0x55, 0x55, 0x55));
    }
    blit_rgba(buf, w, h, b_rect.0 + 1, b_rect.1 + 1, 18, 18, &ui.writable_book_18, 255);

    if total_pages > 1 {
        draw_mc_button(buf, w, h, PREV_BTN_RECT, "<");
        let page_lbl = format!("{}/{}", ui.page + 1, total_pages);
        draw_text(
            buf,
            w,
            h,
            PREV_BTN_RECT.0 + 24,
            16,
            &page_lbl,
            1,
            rgb(0x40, 0x40, 0x40),
            None,
        );
        draw_mc_button(buf, w, h, NEXT_BTN_RECT, ">");
    }
    draw_mc_button(buf, w, h, CLOSE_BTN_RECT, "X");

    // 3. 9x3 Inventory Slots
    let start_idx = ui.page * SLOTS_PER_PAGE;
    let query_lower = ui.search_query.to_ascii_lowercase();
    let held_from_slot = ui.held_item.map(|(s, _, _, _)| s);

    for slot in 0..SLOTS_PER_PAGE {
        let (sx, sy, sw, sh) = slot_rect(slot);
        // Recessed slot bevel
        fill_rect(buf, w, h, sx, sy, sw, sh, rgb(0x8B, 0x8B, 0x8B));
        fill_rect(buf, w, h, sx, sy, sw - 2, 2, rgb(0x37, 0x37, 0x37));
        fill_rect(buf, w, h, sx, sy, 2, sh - 2, rgb(0x37, 0x37, 0x37));
        fill_rect(buf, w, h, sx + 2, sy + sh - 2, sw - 2, 2, rgb(0xFF, 0xFF, 0xFF));
        fill_rect(buf, w, h, sx + sw - 2, sy + 2, 2, sh - 2, rgb(0xFF, 0xFF, 0xFF));

        let global_slot = start_idx + slot;
        if held_from_slot != Some(global_slot) {
            if let Some(item) = vault.item_at_slot(global_slot).cloned() {
                let matches_search =
                    query_lower.is_empty() || item.name.to_ascii_lowercase().contains(&query_lower);
                let alpha = if matches_search { 255 } else { 70 };
                let icon = vault.get_icon_rgba(item.id);
                blit_rgba(
                    buf,
                    w,
                    h,
                    sx + (sw - ICON_SIZE as i32) / 2,
                    sy + (sh - ICON_SIZE as i32) / 2,
                    ICON_SIZE as i32,
                    ICON_SIZE as i32,
                    icon,
                    alpha,
                );

                // Stack count badge for folders with > 1 items
                if item.item_count > 1 && matches_search {
                    let badge = if item.item_count > 99 {
                        "99+".to_string()
                    } else {
                        item.item_count.to_string()
                    };
                    let tw = font::text_width(&badge, 1);
                    draw_text(
                        buf,
                        w,
                        h,
                        sx + sw - tw - 2,
                        sy + sh - 10,
                        &badge,
                        1,
                        rgb(0xFF, 0xFF, 0xFF),
                        Some(rgb(0x3F, 0x3F, 0x3F)),
                    );
                }
            }
        }

        if ui.hovered_slot == Some(slot) {
            blend_rect(buf, w, h, sx + 2, sy + 2, sw - 4, sh - 4, [255, 255, 255, 110]);
        }
    }

    // Draw official Minecraft hotbar_selection.png ring on selected slots.
    for slot in 0..SLOTS_PER_PAGE {
        let global_slot = start_idx + slot;
        if held_from_slot != Some(global_slot) {
            if let Some(item) = vault.item_at_slot(global_slot) {
                if ui.selected_ids.contains(&item.id) {
                    let (sx, sy, _sw, _sh) = slot_rect(slot);
                    blit_rgba(buf, w, h, sx - 3, sy - 3, 48, 48, &ui.selection_ring_48, 255);
                }
            }
        }
    }

    // 4. Footer status / marquee name bar
    let fy = WIN_H - FOOTER_H + 2;
    let footer_max_w = WIN_W - GRID_PAD_X * 2;
    let mut is_hover_name = false;
    let footer_text = if ui.held_item.is_some() {
        if ui.selected_ids.len() > 1 {
            format!("Dragging {} selected items outside chest", ui.selected_ids.len())
        } else {
            "Release on any slot to place, or drag outside chest".to_string()
        }
    } else if ui.is_drag_over {
        "Drop on any slot to pin in Chest (no extra disk space)".to_string()
    } else if ui.hovered_book_btn {
        "Open Book & Quill Notes".to_string()
    } else if let Some(slot) = ui.hovered_slot {
        let g = start_idx + slot;
        if let Some(it) = vault.item_at_slot(g) {
            is_hover_name = true;
            it.name.clone()
        } else if !ui.selected_ids.is_empty() {
            format!(
                "{} selected | Drag out, Ctrl+C, Del, or Esc",
                ui.selected_ids.len()
            )
        } else {
            "Empty slot - Drag files, text, or Ctrl+V".to_string()
        }
    } else if !ui.selected_ids.is_empty() {
        format!(
            "{} selected | Drag out, Ctrl+C, Del, or Esc",
            ui.selected_ids.len()
        )
    } else {
        "Drag files/links here | Type to search | Ctrl+V paste".to_string()
    };

    if is_hover_name && font::text_width(&footer_text, 1) > footer_max_w {
        let gap = "   -   ";
        let loop_text = format!("{footer_text}{gap}");
        let loop_w = font::text_width(&loop_text, 1).max(1);
        let offset = ui.marquee_px.rem_euclid(loop_w);
        let full = format!("{loop_text}{footer_text}");
        draw_text_clipped(
            buf,
            w,
            h,
            GRID_PAD_X - offset,
            fy + 6,
            GRID_PAD_X,
            GRID_PAD_X + footer_max_w,
            &full,
            1,
            rgb(0x40, 0x40, 0x40),
            None,
        );
    } else {
        draw_text_clipped(
            buf,
            w,
            h,
            GRID_PAD_X,
            fy + 6,
            GRID_PAD_X,
            GRID_PAD_X + footer_max_w,
            &footer_text,
            1,
            rgb(0x40, 0x40, 0x40),
            None,
        );
    }

    // 5. Draw held item floating under cursor when rearranging inside the chest
    if let Some((_, item_id, cx, cy)) = ui.held_item {
        let icon = vault.get_icon_rgba(item_id);
        blit_rgba(
            buf,
            w,
            h,
            cx - (ICON_SIZE as i32) / 2,
            cy - (ICON_SIZE as i32) / 2,
            ICON_SIZE as i32,
            ICON_SIZE as i32,
            icon,
            235,
        );
    }
}

pub(crate) fn draw_mc_button(
    buf: &mut [u8],
    w: i32,
    h: i32,
    r: (i32, i32, i32, i32),
    label: &str,
) {
    let (bx, by, bw, bh) = r;
    fill_rect(buf, w, h, bx, by, bw, bh, rgb(0xC6, 0xC6, 0xC6));
    stroke_rect(buf, w, h, bx, by, bw, bh, 1, rgb(0x37, 0x37, 0x37));
    fill_rect(buf, w, h, bx + 1, by + 1, bw - 2, 1, rgb(0xFF, 0xFF, 0xFF));
    fill_rect(buf, w, h, bx + 1, by + 1, 1, bh - 2, rgb(0xFF, 0xFF, 0xFF));
    let lw = font::text_width(label, 1);
    draw_text(
        buf,
        w,
        h,
        bx + (bw - lw) / 2,
        by + (bh - 7) / 2,
        label,
        1,
        rgb(0x40, 0x40, 0x40),
        None,
    );
}

#[inline]
pub(crate) fn rgb(r: u8, g: u8, b: u8) -> [u8; 4] {
    [b, g, r, 255] // BGRA
}

pub(crate) fn fill_rect(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    x: i32,
    y: i32,
    rw: i32,
    rh: i32,
    bgra: [u8; 4],
) {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + rw).min(bw);
    let y1 = (y + rh).min(bh);
    for py in y0..y1 {
        let row = (py * bw) as usize * 4;
        for px in x0..x1 {
            let idx = row + (px as usize) * 4;
            buf[idx..idx + 4].copy_from_slice(&bgra);
        }
    }
}

fn blend_rect(buf: &mut [u8], bw: i32, bh: i32, x: i32, y: i32, rw: i32, rh: i32, rgba: [u8; 4]) {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + rw).min(bw);
    let y1 = (y + rh).min(bh);
    let a = rgba[3] as u32;
    let inv = 255 - a;
    for py in y0..y1 {
        let row = (py * bw) as usize * 4;
        for px in x0..x1 {
            let idx = row + (px as usize) * 4;
            buf[idx] = ((buf[idx] as u32 * inv + rgba[2] as u32 * a) / 255) as u8;
            buf[idx + 1] = ((buf[idx + 1] as u32 * inv + rgba[1] as u32 * a) / 255) as u8;
            buf[idx + 2] = ((buf[idx + 2] as u32 * inv + rgba[0] as u32 * a) / 255) as u8;
        }
    }
}

pub(crate) fn stroke_rect(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    x: i32,
    y: i32,
    rw: i32,
    rh: i32,
    t: i32,
    bgra: [u8; 4],
) {
    fill_rect(buf, bw, bh, x, y, rw, t, bgra);
    fill_rect(buf, bw, bh, x, y + rh - t, rw, t, bgra);
    fill_rect(buf, bw, bh, x, y, t, rh, bgra);
    fill_rect(buf, bw, bh, x + rw - t, y, t, rh, bgra);
}

pub(crate) fn blit_rgba(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    dx: i32,
    dy: i32,
    sw: i32,
    sh: i32,
    src_rgba: &[u8],
    alpha_mul: u8,
) {
    for sy in 0..sh {
        let py = dy + sy;
        if py < 0 || py >= bh {
            continue;
        }
        for sx in 0..sw {
            let px = dx + sx;
            if px < 0 || px >= bw {
                continue;
            }
            let s_idx = ((sy * sw + sx) as usize) * 4;
            if s_idx + 3 >= src_rgba.len() {
                continue;
            }
            let sa = ((src_rgba[s_idx + 3] as u32) * (alpha_mul as u32)) / 255;
            if sa == 0 {
                continue;
            }
            let d_idx = ((py * bw + px) as usize) * 4;
            if sa == 255 {
                buf[d_idx] = src_rgba[s_idx + 2];
                buf[d_idx + 1] = src_rgba[s_idx + 1];
                buf[d_idx + 2] = src_rgba[s_idx];
                buf[d_idx + 3] = 255;
            } else {
                let inv = 255 - sa;
                buf[d_idx] = ((buf[d_idx] as u32 * inv + src_rgba[s_idx + 2] as u32 * sa) / 255) as u8;
                buf[d_idx + 1] =
                    ((buf[d_idx + 1] as u32 * inv + src_rgba[s_idx + 1] as u32 * sa) / 255) as u8;
                buf[d_idx + 2] =
                    ((buf[d_idx + 2] as u32 * inv + src_rgba[s_idx] as u32 * sa) / 255) as u8;
            }
        }
    }
}

pub(crate) fn draw_text_clipped(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    x: i32,
    y: i32,
    clip_min_x: i32,
    clip_max_x: i32,
    text: &str,
    scale: i32,
    fg: [u8; 4],
    shadow: Option<[u8; 4]>,
) {
    let mut cx = x;
    for ch in text.chars() {
        let (g, adv) = font::glyph(ch);
        let char_w = adv * scale;
        if cx + char_w > clip_min_x && cx < clip_max_x {
            if let Some(sh_col) = shadow {
                draw_glyph_clipped(buf, bw, bh, cx + scale, y + scale, clip_min_x, clip_max_x, g, scale, sh_col);
            }
            draw_glyph_clipped(buf, bw, bh, cx, y, clip_min_x, clip_max_x, g, scale, fg);
        }
        cx += char_w;
        if cx >= clip_max_x {
            break;
        }
    }
}

fn draw_glyph_clipped(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    x: i32,
    y: i32,
    clip_min_x: i32,
    clip_max_x: i32,
    rows: [u8; 8],
    scale: i32,
    bgra: [u8; 4],
) {
    for (r, bits) in rows.iter().enumerate() {
        for c in 0..8 {
            if (bits & (1 << (7 - c))) != 0 {
                let rx = x + (c as i32) * scale;
                let rx1 = (rx + scale).min(clip_max_x);
                let rx0 = rx.max(clip_min_x);
                if rx1 > rx0 {
                    fill_rect(
                        buf,
                        bw,
                        bh,
                        rx0,
                        y + (r as i32) * scale,
                        rx1 - rx0,
                        scale,
                        bgra,
                    );
                }
            }
        }
    }
}

pub(crate) fn draw_text(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    x: i32,
    y: i32,
    text: &str,
    scale: i32,
    fg: [u8; 4],
    shadow: Option<[u8; 4]>,
) {
    let mut cx = x;
    for ch in text.chars() {
        let (g, adv) = font::glyph(ch);
        if let Some(sh_col) = shadow {
            draw_glyph(buf, bw, bh, cx + scale, y + scale, g, scale, sh_col);
        }
        draw_glyph(buf, bw, bh, cx, y, g, scale, fg);
        cx += adv * scale;
    }
}

fn draw_glyph(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    x: i32,
    y: i32,
    rows: [u8; 8],
    scale: i32,
    bgra: [u8; 4],
) {
    for (r, bits) in rows.iter().enumerate() {
        for c in 0..8 {
            if (bits & (1 << (7 - c))) != 0 {
                fill_rect(
                    buf,
                    bw,
                    bh,
                    x + (c as i32) * scale,
                    y + (r as i32) * scale,
                    scale,
                    scale,
                    bgra,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_hit_test_works() {
        let (x, y, w, h) = slot_rect(0);
        assert_eq!(slot_at_point(x + 2, y + 2), Some(0));
        assert_eq!(slot_at_point(x + w - 1, y + h - 1), Some(0));
        assert_eq!(slot_at_point(0, 0), None);
        assert_eq!(slot_at_point(x + 2, y + h + SLOT_GAP + 2), Some(COLS));
    }
}
