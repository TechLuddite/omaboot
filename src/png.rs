//! Zero-dependency PNG encoder (uncompressed RFC 1951 stored DEFLATE inside valid zlib stream)
//! used to render matching Plymouth theme assets directly from Omaboot's own Rust renderer.

use crate::render::Canvas;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

/// Encode a `Canvas` as a valid 8-bit RGBA PNG file with zero external dependencies.
pub fn write_png(canvas: &Canvas, path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let width = canvas.width as u32;
    let height = canvas.height as u32;
    let row_bytes = canvas.width * 4;

    // Build filtered scanlines (filter type 0 = None per row).
    let mut raw = Vec::with_capacity((row_bytes + 1) * canvas.height);
    for y in 0..canvas.height {
        raw.push(0u8);
        let start = y * row_bytes;
        raw.extend_from_slice(&canvas.pixels[start..start + row_bytes]);
    }

    let zstream = zlib_stored(&raw);

    let mut out = Vec::with_capacity(zstream.len() + 128);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // color type RGBA
    ihdr[10] = 0; // compression
    ihdr[11] = 0; // filter
    ihdr[12] = 0; // interlace
    push_chunk(&mut out, b"IHDR", &ihdr);
    push_chunk(&mut out, b"IDAT", &zstream);
    push_chunk(&mut out, b"IEND", &[]);

    let mut f = File::create(path)?;
    f.write_all(&out)?;
    Ok(())
}

/// Rotate an RGBA `Canvas` 90 degrees counter-clockwise (matches Wayland/Hyprland `transform = 1`).
pub fn rotate_ccw_90(src: &Canvas) -> Canvas {
    let dst_w = src.height;
    let dst_h = src.width;
    let mut pixels = vec![0u8; dst_w * dst_h * 4];
    for y in 0..src.height {
        for x in 0..src.width {
            let src_off = (y * src.width + x) * 4;
            let dx = y;
            let dy = src.width - 1 - x;
            let dst_off = (dy * dst_w + dx) * 4;
            pixels[dst_off..dst_off + 4].copy_from_slice(&src.pixels[src_off..src_off + 4]);
        }
    }
    Canvas {
        width: dst_w,
        height: dst_h,
        pixels,
    }
}

fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let crc = crc32(tag, data);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    // Standard zlib header: CMF=0x78 (32K deflate), FLG=0x01 (check bits valid, no dict).
    let mut z = Vec::with_capacity(data.len() + (data.len() / 65535 + 1) * 5 + 6);
    z.push(0x78);
    z.push(0x01);

    let mut offset = 0usize;
    let total = data.len();
    loop {
        let remaining = total - offset;
        let chunk_len = remaining.min(65535);
        let is_final = offset + chunk_len == total;
        z.push(if is_final { 0x01 } else { 0x00 });
        let len16 = chunk_len as u16;
        z.extend_from_slice(&len16.to_le_bytes());
        z.extend_from_slice(&(!len16).to_le_bytes());
        z.extend_from_slice(&data[offset..offset + chunk_len]);
        offset += chunk_len;
        if is_final {
            break;
        }
    }

    z.extend_from_slice(&adler32(data).to_be_bytes());
    z
}

fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

fn crc32(tag: &[u8; 4], data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in tag.iter().chain(data.iter()) {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logo::Rgba;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn writes_valid_png_signature_and_rotates() {
        let mut c = Canvas::new(4, 2, Rgba::rgb(0x18, 0x14, 0x14));
        c.set_pixel(0, 0, Rgba::rgb(0xf3, 0x8d, 0x70));
        let rot = rotate_ccw_90(&c);
        assert_eq!((rot.width, rot.height), (2, 4));
        // (0, 0) -> (dx=0, dy=3)
        let off = (3 * 2) * 4;
        assert_eq!(&rot.pixels[off..off + 4], &[0xf3, 0x8d, 0x70, 0xff]);

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let out = std::env::temp_dir().join(format!("omaboot-png-test-{nonce}.png"));
        write_png(&rot, &out).unwrap();
        let bytes = fs::read(&out).unwrap();
        fs::remove_file(&out).unwrap();
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(bytes.ends_with(b"IEND\xae\x42\x60\x82"));
    }
}
