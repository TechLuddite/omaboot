//! Software RGBA framebuffer renderer for DRM/KMS, `/dev/fb0`, and offscreen PPM previews.

use crate::font::{self, GLYPH_HEIGHT, GLYPH_WIDTH};
use crate::logo::{self, Rgba, LOGO_GRID, LOGO_HEIGHT, LOGO_WIDTH};
use crate::menu::BootMenu;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

pub struct Theme {
    pub bg: Rgba,
    pub panel: Rgba,
    pub panel_border: Rgba,
    pub accent: Rgba,
    pub selected_bg: Rgba,
    pub selected_border: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub badge_bg: Rgba,
    pub badge_text: Rgba,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            bg: Rgba::rgb(0x0b, 0x0f, 0x14),
            panel: Rgba::rgb(0x13, 0x1a, 0x22),
            panel_border: Rgba::rgb(0x28, 0x35, 0x45),
            accent: Rgba::rgb(0x6e, 0xe7, 0xb7),
            selected_bg: Rgba::rgb(0x16, 0x2a, 0x26),
            selected_border: Rgba::rgb(0x6e, 0xe7, 0xb7),
            text: Rgba::rgb(0xe5, 0xed, 0xf5),
            muted: Rgba::rgb(0x94, 0xa3, 0xb8),
            badge_bg: Rgba::rgb(0x1e, 0x29, 0x3b),
            badge_text: Rgba::rgb(0xcb, 0xd5, 0xe1),
        }
    }
}

pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>, // RGBA8888
}

impl Canvas {
    pub fn new(width: usize, height: usize, fill: Rgba) -> Self {
        let mut pixels = vec![0u8; width * height * 4];
        for chunk in pixels.as_chunks_mut::<4>().0 {
            chunk[0] = fill.r;
            chunk[1] = fill.g;
            chunk[2] = fill.b;
            chunk[3] = fill.a;
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, color: Rgba) {
        if x >= self.width || y >= self.height {
            return;
        }
        let off = (y * self.width + x) * 4;
        self.pixels[off] = color.r;
        self.pixels[off + 1] = color.g;
        self.pixels[off + 2] = color.b;
        self.pixels[off + 3] = color.a;
    }

    pub fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: Rgba) {
        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);
        for py in y..y_end {
            for px in x..x_end {
                self.set_pixel(px, py, color);
            }
        }
    }

    pub fn stroke_rect(&mut self, x: usize, y: usize, w: usize, h: usize, thickness: usize, color: Rgba) {
        if w == 0 || h == 0 || thickness == 0 {
            return;
        }
        self.fill_rect(x, y, w, thickness, color);
        self.fill_rect(x, y + h.saturating_sub(thickness), w, thickness, color);
        self.fill_rect(x, y, thickness, h, color);
        self.fill_rect(x + w.saturating_sub(thickness), y, thickness, h, color);
    }

    pub fn draw_text(&mut self, x: usize, y: usize, text: &str, scale: usize, color: Rgba) {
        let mut cursor_x = x;
        for byte in text.bytes() {
            let bits = font::glyph(byte);
            for (row_idx, &row_bits) in bits.iter().enumerate() {
                for col_idx in 0..GLYPH_WIDTH {
                    if (row_bits & (1 << (7 - col_idx))) != 0 {
                        self.fill_rect(
                            cursor_x + col_idx * scale,
                            y + row_idx * scale,
                            scale,
                            scale,
                            color,
                        );
                    }
                }
            }
            cursor_x += GLYPH_WIDTH * scale;
        }
    }

    pub fn draw_logo(&mut self, x: usize, y: usize, scale: usize) {
        for (row_idx, row) in LOGO_GRID.iter().enumerate() {
            for (col_idx, &token) in row.as_bytes().iter().enumerate() {
                if let Some(color) = logo::logo_color(token) {
                    self.fill_rect(x + col_idx * scale, y + row_idx * scale, scale, scale, color);
                }
            }
        }
    }

    /// Write an offscreen binary PPM (P6) preview image for headless desktop verification.
    pub fn write_ppm(&self, path: &Path) -> io::Result<()> {
        let mut f = File::create(path)?;
        write!(f, "P6\n{} {}\n255\n", self.width, self.height)?;
        let mut rgb = Vec::with_capacity(self.width * self.height * 3);
        for rgba in self.pixels.as_chunks::<4>().0 {
            rgb.push(rgba[0]);
            rgb.push(rgba[1]);
            rgb.push(rgba[2]);
        }
        f.write_all(&rgb)?;
        Ok(())
    }

    /// Convert to 32-bit BGRA/XRGB bytes matching common Linux `/dev/fb0` 32bpp framebuffers.
    pub fn to_xrgb8888(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len());
        for rgba in self.pixels.as_chunks::<4>().0 {
            out.push(rgba[2]);
            out.push(rgba[1]);
            out.push(rgba[0]);
            out.push(0xFF);
        }
        out
    }
}

/// Render the full Omaboot menu screen onto a software `Canvas`.
pub fn render_menu(menu: &BootMenu, width: usize, height: usize, theme: &Theme) -> Canvas {
    let mut canvas = Canvas::new(width, height, theme.bg);
    let margin = (width / 16).max(32);

    // Header band with original 8-bit smiley face monitor logo.
    let logo_scale = if width >= 1600 { 5 } else { 3 };
    let logo_x = margin;
    let logo_y = margin;
    canvas.draw_logo(logo_x, logo_y, logo_scale);

    let title_x = logo_x + LOGO_WIDTH * logo_scale + 28;
    let title_scale = if width >= 1600 { 4 } else { 3 };
    let sub_scale = if width >= 1600 { 2 } else { 1 };
    canvas.draw_text(title_x, logo_y + 10, &menu.title, title_scale, theme.accent);
    canvas.draw_text(
        title_x,
        logo_y + 10 + GLYPH_HEIGHT * title_scale + 12,
        &menu.subtitle,
        sub_scale,
        theme.muted,
    );

    let status_text = match menu.countdown_secs {
        Some(secs) => format!("AUTO-BOOT IN {secs}s (PRESS ANY KEY TO PAUSE)"),
        None => "COUNTDOWN PAUSED  [SELECT ENTRY TO BOOT]".to_string(),
    };
    canvas.draw_text(
        title_x,
        logo_y + 10 + GLYPH_HEIGHT * title_scale + 12 + GLYPH_HEIGHT * sub_scale + 12,
        &status_text,
        sub_scale,
        theme.text,
    );

    // Entries panel.
    let list_top = logo_y + LOGO_HEIGHT * logo_scale + 32;
    let list_w = width.saturating_sub(margin * 2);
    let row_h = if height >= 900 { 76 } else { 54 };
    let row_gap = 12;
    let label_scale = 2;
    let detail_scale = if width >= 1600 { 2 } else { 1 };

    let footer_h = 56;
    let max_rows = height
        .saturating_sub(list_top + footer_h + margin)
        / (row_h + row_gap);
    let visible_count = max_rows.max(1);

    let scroll_start = if menu.selected >= visible_count {
        menu.selected + 1 - visible_count
    } else {
        0
    };

    let max_badge_chars = menu
        .entries
        .iter()
        .map(|e| e.badge.len())
        .max()
        .unwrap_or(4)
        .max(4);
    let badge_w = (max_badge_chars * GLYPH_WIDTH * detail_scale) + 20;

    for (slot, (idx, entry)) in menu
        .entries
        .iter()
        .enumerate()
        .skip(scroll_start)
        .take(visible_count)
        .enumerate()
    {
        let y = list_top + slot * (row_h + row_gap);
        let is_selected = idx == menu.selected;

        let fill = if is_selected { theme.selected_bg } else { theme.panel };
        let border = if is_selected {
            theme.selected_border
        } else {
            theme.panel_border
        };

        canvas.fill_rect(margin, y, list_w, row_h, fill);
        canvas.stroke_rect(margin, y, list_w, row_h, if is_selected { 3 } else { 1 }, border);

        // Text + glyph cursor indicator so selection never relies on color alone.
        let cursor = if is_selected { ">" } else { " " };
        canvas.draw_text(margin + 14, y + 14, cursor, label_scale, theme.accent);

        // Uniform-width badge box so all entry titles align cleanly.
        let badge_x = margin + 40;
        let badge_y = y + 12;
        let badge_h = GLYPH_HEIGHT * detail_scale + 12;
        let badge_text_w = entry.badge.len() * GLYPH_WIDTH * detail_scale;
        let badge_text_x = badge_x + badge_w.saturating_sub(badge_text_w) / 2;
        canvas.fill_rect(badge_x, badge_y, badge_w, badge_h, theme.badge_bg);
        canvas.draw_text(
            badge_text_x,
            badge_y + 6,
            &entry.badge,
            detail_scale,
            if is_selected { theme.accent } else { theme.badge_text },
        );

        let text_x = badge_x + badge_w + 20;
        canvas.draw_text(text_x, y + 14, &entry.label, label_scale, theme.text);
        canvas.draw_text(
            text_x,
            y + 14 + GLYPH_HEIGHT * label_scale + 10,
            &entry.detail,
            detail_scale,
            theme.muted,
        );
    }

    // Footer legend with explicit key/gamepad/button glyphs.
    let footer_y = height.saturating_sub(margin + 24);
    canvas.fill_rect(margin, footer_y.saturating_sub(14), list_w, 2, theme.panel_border);
    canvas.draw_text(
        margin,
        footer_y,
        "[D-PAD / VOL / ARROWS] Move   [A / PWR / ENTER] Boot   [R] USB Recovery",
        sub_scale,
        theme.muted,
    );

    canvas
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapper::SnapshotEntry;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn renders_offscreen_menu_and_writes_valid_ppm() {
        let snaps = vec![SnapshotEntry {
            num: 1,
            snap_type: "single".to_string(),
            date: "2026-12-11 04:00:00".to_string(),
            description: "btrfs baseline".to_string(),
            subvol: "/@/.snapshots/1/snapshot".to_string(),
            read_only: true,
        }];
        let menu = BootMenu::build("PARTLABEL=OMARCHY_ROOT", "/@", &snaps, &[], &[], Some(5));
        let canvas = render_menu(&menu, 1280, 720, &Theme::default());
        assert_eq!(canvas.pixels.len(), 1280 * 720 * 4);

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let out = std::env::temp_dir().join(format!("omaboot-preview-{nonce}.ppm"));
        canvas.write_ppm(&out).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        std::fs::remove_file(&out).unwrap();
        assert!(bytes.starts_with(b"P6\n1280 720\n255\n"));
        assert_eq!(bytes.len(), "P6\n1280 720\n255\n".len() + 1280 * 720 * 3);
    }
}
