//! Original 8-bit smiley face CRT monitor logo for Omaboot.

pub const LOGO_WIDTH: usize = 24;
pub const LOGO_HEIGHT: usize = 22;

/// 24x22 pixel-art grid for the Omaboot 8-bit smiley face monitor.
pub const LOGO_GRID: [&str; LOGO_HEIGHT] = [
    "..####################..",
    ".#LLLLLLLLLLLLLLLLLLLL#.",
    ".#L##################D#.",
    ".#L#GGSSSSSSSSSSSSSS#D#.",
    ".#L#GSSSSSSSSSSSSSSS#D#.",
    ".#L#SSSSPPSSSSPPSSSS#D#.",
    ".#L#SSSSPPSSSSPPSSSS#D#.",
    ".#L#SSSSPPSSSSPPSSSS#D#.",
    ".#L#SSSSSSSSSSSSSSSS#D#.",
    ".#L#SSPPSSSSSSSSPPSS#D#.",
    ".#L#SSSPPPSSSSPPPSSS#D#.",
    ".#L#SSSSPPPPPPPPSSSS#D#.",
    ".#L#SSSSSSSSSSSSSSSS#D#.",
    ".#L##################D#.",
    ".#BDBDBDBBBBBBBBBBAABB#.",
    ".#DDDDDDDDDDDDDDDDDDDD#.",
    "..####################..",
    ".......#DDDDDDDD#.......",
    ".......#BBBBBBBB#.......",
    "....################....",
    "...#LLLLLLLLLLLLLLLL#...",
    "...##################...",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
}

/// Map a pixel token in `LOGO_GRID` to an RGBA color, or `None` for transparent.
pub fn logo_color(token: u8) -> Option<Rgba> {
    match token {
        b'.' => None,
        b'#' => Some(Rgba::rgb(0x11, 0x18, 0x27)),
        b'L' => Some(Rgba::rgb(0xcb, 0xd5, 0xe1)),
        b'B' => Some(Rgba::rgb(0x64, 0x74, 0x8b)),
        b'D' => Some(Rgba::rgb(0x33, 0x41, 0x55)),
        b'S' => Some(Rgba::rgb(0x0b, 0x1f, 0x1c)),
        b'G' => Some(Rgba::rgb(0x1b, 0x43, 0x3a)),
        b'P' => Some(Rgba::rgb(0x6e, 0xe7, 0xb7)),
        b'A' => Some(Rgba::rgb(0xf5, 0x9e, 0x0b)),
        _ => None,
    }
}

/// Generate a crisp pixel-art SVG of the Omaboot 8-bit smiley face monitor.
pub fn render_svg(scale: usize) -> String {
    let width = LOGO_WIDTH * scale;
    let height = LOGO_HEIGHT * scale;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" shape-rendering=\"crispEdges\" role=\"img\" aria-label=\"Omaboot 8-bit smiley face monitor logo\">\n"
    );
    for (y, row) in LOGO_GRID.iter().enumerate() {
        for (x, &byte) in row.as_bytes().iter().enumerate() {
            if let Some(c) = logo_color(byte) {
                svg.push_str(&format!(
                    "  <rect x=\"{}\" y=\"{}\" width=\"{scale}\" height=\"{scale}\" fill=\"#{:02x}{:02x}{:02x}\"/>\n",
                    x * scale,
                    y * scale,
                    c.r,
                    c.g,
                    c.b
                ));
            }
        }
    }
    svg.push_str("</svg>\n");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_rows_match_declared_dimensions() {
        assert_eq!(LOGO_GRID.len(), LOGO_HEIGHT);
        for (idx, row) in LOGO_GRID.iter().enumerate() {
            assert_eq!(
                row.len(),
                LOGO_WIDTH,
                "row {idx} width mismatch: expected {LOGO_WIDTH}, got {}",
                row.len()
            );
        }
    }

    #[test]
    fn all_grid_tokens_are_valid() {
        let mut phosphor_pixels = 0usize;
        for row in LOGO_GRID {
            for &b in row.as_bytes() {
                assert!(
                    matches!(
                        b,
                        b'.' | b'#' | b'L' | b'B' | b'D' | b'S' | b'G' | b'P' | b'A'
                    ),
                    "unexpected logo token: {}",
                    b as char
                );
                if b == b'P' {
                    phosphor_pixels += 1;
                }
            }
        }
        assert!(
            phosphor_pixels >= 24,
            "smiley face should have visible phosphor pixels"
        );
    }

    #[test]
    fn svg_contains_crisp_rects() {
        let svg = render_svg(8);
        assert!(svg.starts_with("<svg "));
        assert!(svg.contains("shape-rendering=\"crispEdges\""));
        assert!(svg.contains("#6ee7b7"));
        assert!(svg.ends_with("</svg>\n"));
    }
}
