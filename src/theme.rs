//! Theme palette and `colors.toml` parser (compatible with Omarchy's `colors.toml` format).

use crate::logo::Rgba;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct Theme {
    pub name: String,
    pub is_light: bool,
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
    // 8-bit smiley face CRT monitor palette
    pub logo_outline: Rgba,
    pub logo_bezel_light: Rgba,
    pub logo_bezel_mid: Rgba,
    pub logo_bezel_dark: Rgba,
    pub logo_screen: Rgba,
    pub logo_glint: Rgba,
    pub logo_phosphor: Rgba,
    pub logo_led: Rgba,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            name: "omaboot-default".to_string(),
            is_light: false,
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
            logo_outline: Rgba::rgb(0x11, 0x18, 0x27),
            logo_bezel_light: Rgba::rgb(0xcb, 0xd5, 0xe1),
            logo_bezel_mid: Rgba::rgb(0x64, 0x74, 0x8b),
            logo_bezel_dark: Rgba::rgb(0x33, 0x41, 0x55),
            logo_screen: Rgba::rgb(0x0b, 0x1f, 0x1c),
            logo_glint: Rgba::rgb(0x1b, 0x43, 0x3a),
            logo_phosphor: Rgba::rgb(0x6e, 0xe7, 0xb7),
            logo_led: Rgba::rgb(0xf5, 0x9e, 0x0b),
        }
    }
}

impl Theme {
    /// Map a pixel token in `LOGO_GRID` to this theme's harmonized CRT monitor color.
    pub fn logo_color(&self, token: u8) -> Option<Rgba> {
        match token {
            b'.' => None,
            b'#' => Some(self.logo_outline),
            b'L' => Some(self.logo_bezel_light),
            b'B' => Some(self.logo_bezel_mid),
            b'D' => Some(self.logo_bezel_dark),
            b'S' => Some(self.logo_screen),
            b'G' => Some(self.logo_glint),
            b'P' => Some(self.logo_phosphor),
            b'A' => Some(self.logo_led),
            _ => None,
        }
    }

    /// Parse a flat `colors.toml` palette (such as Omarchy's `colors.toml`) into an Omaboot `Theme`.
    pub fn from_colors_toml(toml_text: &str, name: Option<&str>) -> Option<Self> {
        let mut mode: Option<String> = None;
        let mut accent: Option<Rgba> = None;
        let mut selection: Option<Rgba> = None;
        let mut muted: Option<Rgba> = None;
        let mut background: Option<Rgba> = None;
        let mut dark_bg: Option<Rgba> = None;
        let mut darker_bg: Option<Rgba> = None;
        let mut lighter_bg: Option<Rgba> = None;
        let mut foreground: Option<Rgba> = None;
        let mut green: Option<Rgba> = None;
        let mut yellow: Option<Rgba> = None;

        for raw_line in toml_text.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            // Handle hex values containing `#` inside quotes by splitting on `=` first.
            let _ = line;
            let trimmed = raw_line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
                continue;
            }
            let Some((k, v)) = trimmed.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = parse_toml_string(v.trim());
            match key {
                "mode" => mode = Some(val.to_ascii_lowercase()),
                "accent" => accent = parse_hex_color(&val),
                "selection" => selection = parse_hex_color(&val),
                "muted" | "dark_foreground" => {
                    if muted.is_none() || key == "muted" {
                        muted = parse_hex_color(&val);
                    }
                }
                "background" => background = parse_hex_color(&val),
                "dark_background" => dark_bg = parse_hex_color(&val),
                "darker_background" => darker_bg = parse_hex_color(&val),
                "lighter_background" => lighter_bg = parse_hex_color(&val),
                "foreground" | "bright_foreground" => {
                    if foreground.is_none() || key == "foreground" {
                        foreground = parse_hex_color(&val);
                    }
                }
                "green" | "bright_green" => {
                    if green.is_none() || key == "green" {
                        green = parse_hex_color(&val);
                    }
                }
                "yellow" | "bright_yellow" if yellow.is_none() || key == "yellow" => {
                    yellow = parse_hex_color(&val);
                }
                _ => {}
            }
        }

        let base_bg = background?;
        let text = foreground?;
        let is_light = match mode.as_deref() {
            Some("light") => true,
            Some("dark") => false,
            _ => luminance(base_bg) > 140,
        };
        let accent_c = accent.unwrap_or_else(|| {
            if is_light {
                Rgba::rgb(0x25, 0x63, 0xeb)
            } else {
                Rgba::rgb(0x6e, 0xe7, 0xb7)
            }
        });
        let muted_c = muted.unwrap_or_else(|| blend(text, base_bg, 45));

        let bg = if is_light {
            base_bg
        } else {
            darker_bg.or(dark_bg).unwrap_or(base_bg)
        };
        let panel = if is_light {
            dark_bg.unwrap_or_else(|| blend(base_bg, text, 6))
        } else {
            base_bg
        };
        let panel_border = if is_light {
            blend(base_bg, text, 22)
        } else {
            lighter_bg.unwrap_or_else(|| blend(panel, text, 18))
        };
        let selected_bg = selection
            .map(|s| blend(s, accent_c, 16))
            .unwrap_or_else(|| blend(panel, accent_c, if is_light { 16 } else { 20 }));
        let badge_bg = if is_light {
            blend(base_bg, text, 12)
        } else {
            lighter_bg.unwrap_or_else(|| blend(panel, text, 14))
        };
        let badge_text = blend(text, muted_c, 25);

        // Keep the 8-bit CRT monitor recognizable on both dark and light themes.
        let logo_screen = if is_light {
            blend(Rgba::rgb(0x14, 0x19, 0x20), accent_c, 8)
        } else {
            blend(bg, accent_c, 8)
        };
        let logo_glint = blend(logo_screen, accent_c, 26);
        let logo_phosphor = if is_light {
            blend(accent_c, Rgba::rgb(0xff, 0xff, 0xff), 25)
        } else {
            accent_c
        };
        let logo_outline = if is_light {
            blend(text, Rgba::rgb(0x00, 0x00, 0x00), 35)
        } else {
            blend(bg, Rgba::rgb(0x00, 0x00, 0x00), 40)
        };
        let logo_bezel_light = if is_light {
            blend(base_bg, text, 18)
        } else {
            blend(text, muted_c, 20)
        };
        let logo_bezel_mid = muted_c;
        let logo_bezel_dark = if is_light {
            blend(text, base_bg, 30)
        } else {
            panel_border
        };
        let logo_led = green.or(yellow).unwrap_or(accent_c);

        Some(Self {
            name: name.unwrap_or("custom").to_string(),
            is_light,
            bg,
            panel,
            panel_border,
            accent: accent_c,
            selected_bg,
            selected_border: accent_c,
            text,
            muted: muted_c,
            badge_bg,
            badge_text,
            logo_outline,
            logo_bezel_light,
            logo_bezel_mid,
            logo_bezel_dark,
            logo_screen,
            logo_glint,
            logo_phosphor,
            logo_led,
        })
    }

    /// Load a `Theme` directly from a `colors.toml` file path, reading sibling `../theme.name` if present.
    pub fn load_from_file(path: &Path) -> Option<Self> {
        let content = fs::read_to_string(path).ok()?;
        let sibling_name = path
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| fs::read_to_string(p.join("theme.name")).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Self::from_colors_toml(&content, sibling_name.as_deref())
    }
}

/// Discover the active Omarchy `colors.toml` under a mounted Btrfs top-level root (e.g.
/// `/run/omaboot/btrfs` containing `@home/<user>/.local/state/omarchy/current/theme/colors.toml`)
/// or fallback `/boot/omaboot-theme.toml`.
pub fn discover_theme(
    btrfs_top: Option<&Path>,
    boot_root: Option<&Path>,
) -> Option<(Theme, PathBuf)> {
    let mut candidates: Vec<(SystemTime, PathBuf)> = Vec::new();

    if let Some(top) = btrfs_top {
        let home_dirs = [top.join("@home"), top.join("@/home")];
        for homes in &home_dirs {
            if let Ok(entries) = fs::read_dir(homes) {
                for entry in entries.flatten() {
                    let user_home = entry.path();
                    if !user_home.is_dir() {
                        continue;
                    }
                    for rel in [
                        ".local/state/omarchy/current/theme/colors.toml",
                        ".config/omarchy/current/theme/colors.toml",
                    ] {
                        let p = user_home.join(rel);
                        if p.is_file() {
                            let mtime = p
                                .metadata()
                                .and_then(|m| m.modified())
                                .unwrap_or(SystemTime::UNIX_EPOCH);
                            candidates.push((mtime, p));
                        }
                    }
                }
            }
        }
    }

    // Prefer most recently updated user theme file.
    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, path) in candidates {
        if let Some(theme) = Theme::load_from_file(&path) {
            return Some((theme, path));
        }
    }

    if let Some(boot) = boot_root {
        let p = boot.join("omaboot-theme.toml");
        if p.is_file() {
            if let Some(theme) = Theme::load_from_file(&p) {
                return Some((theme, p));
            }
        }
    }

    None
}

fn parse_toml_string(raw: &str) -> String {
    let s = raw.trim();
    if let Some(rest) = s.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return rest[..end].to_string();
        }
    }
    if let Some(rest) = s.strip_prefix('\'') {
        if let Some(end) = rest.find('\'') {
            return rest[..end].to_string();
        }
    }
    s.split('#').next().unwrap_or("").trim().to_string()
}

pub fn parse_hex_color(s: &str) -> Option<Rgba> {
    let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Rgba::rgb(r, g, b))
}

fn blend(base: Rgba, target: Rgba, pct_target: u16) -> Rgba {
    let p = pct_target.min(100);
    let inv = 100 - p;
    let ch = |a: u8, b: u8| -> u8 { ((u16::from(a) * inv + u16::from(b) * p) / 100) as u8 };
    Rgba::rgb(
        ch(base.r, target.r),
        ch(base.g, target.g),
        ch(base.b, target.b),
    )
}

fn luminance(c: Rgba) -> u16 {
    (u16::from(c.r) * 299 + u16::from(c.g) * 587 + u16::from(c.b) * 114) / 1000
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    #[test]
    fn parses_ristretto_dark_theme() {
        let toml = r##"
mode = "dark"
accent = "#f38d70"
selection = "#403e41"
muted = "#72696a"
background = "#2c2525"
darker_background = "#181414"
lighter_background = "#3d2f2a"
foreground = "#e6d9db"
green = "#adda78"
"##;
        let t = Theme::from_colors_toml(toml, Some("ristretto")).unwrap();
        assert_eq!(t.name, "ristretto");
        assert!(!t.is_light);
        assert_eq!(t.bg, Rgba::rgb(0x18, 0x14, 0x14));
        assert_eq!(t.panel, Rgba::rgb(0x2c, 0x25, 0x25));
        assert_eq!(t.accent, Rgba::rgb(0xf3, 0x8d, 0x70));
        assert_eq!(t.logo_phosphor, Rgba::rgb(0xf3, 0x8d, 0x70));
        assert_eq!(t.logo_led, Rgba::rgb(0xad, 0xda, 0x78));
    }

    #[test]
    fn parses_light_theme_with_dark_crt_screen() {
        let toml = r##"
mode = "light"
accent = "#1e66f5"
background = "#eff1f5"
foreground = "#4c4f69"
"##;
        let t = Theme::from_colors_toml(toml, Some("catppuccin-latte")).unwrap();
        assert!(t.is_light);
        assert_eq!(t.bg, Rgba::rgb(0xef, 0xf1, 0xf5));
        assert!(luminance(t.logo_screen) < 80);
    }

    #[test]
    fn discovers_theme_under_btrfs_home_subvol() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let top = std::env::temp_dir().join(format!("omaboot-theme-test-{nonce}"));
        let dir = top.join("@home/demo/.local/state/omarchy/current/theme");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.parent().unwrap().join("theme.name"), "ristretto\n").unwrap();
        fs::write(
            dir.join("colors.toml"),
            "mode = \"dark\"\naccent = \"#f38d70\"\nbackground = \"#2c2525\"\nforeground = \"#e6d9db\"\n",
        )
        .unwrap();

        let (theme, path) = discover_theme(Some(&top), None).expect("should find theme");
        fs::remove_dir_all(&top).unwrap();

        assert_eq!(theme.name, "ristretto");
        assert!(path.ends_with("colors.toml"));
    }
}
