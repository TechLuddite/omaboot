//! Linux `/dev/fb0` framebuffer device driver with stride-aware blitting and rotation support.
//!
//! Handles portrait-mounted handheld panels (such as the Odin 2 Portal 1080x1920 panel with
//! `stride = 4352` bytes) by rotating a logical landscape `Canvas` cleanly onto physical scanlines.

use crate::render::Canvas;
use crate::sys::{self, FbBitfield, FbFixScreeninfo, FbVarScreeninfo};
use std::fs::OpenOptions;
use std::io::{self, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::slice;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rotation {
    Deg0,
    /// 90 degrees counter-clockwise (matches Wayland/Hyprland `transform = 1`).
    Deg90,
    Deg180,
    /// 270 degrees counter-clockwise (matches Wayland/Hyprland `transform = 3`).
    Deg270,
}

impl Rotation {
    pub fn from_degrees(deg: u32) -> Option<Self> {
        match deg % 360 {
            0 => Some(Self::Deg0),
            90 => Some(Self::Deg90),
            180 => Some(Self::Deg180),
            270 => Some(Self::Deg270),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FbGeometry {
    pub phys_width: usize,
    pub phys_height: usize,
    pub stride_bytes: usize,
    pub bytes_per_pixel: usize,
    pub red: FbBitfield,
    pub green: FbBitfield,
    pub blue: FbBitfield,
}

impl FbGeometry {
    pub fn logical_dimensions(&self, rotation: Rotation) -> (usize, usize) {
        match rotation {
            Rotation::Deg0 | Rotation::Deg180 => (self.phys_width, self.phys_height),
            Rotation::Deg90 | Rotation::Deg270 => (self.phys_height, self.phys_width),
        }
    }

    pub fn map_pixel(&self, lx: usize, ly: usize, rotation: Rotation) -> (usize, usize) {
        match rotation {
            Rotation::Deg0 => (lx, ly),
            Rotation::Deg90 => (ly, self.phys_height - 1 - lx),
            Rotation::Deg180 => (self.phys_width - 1 - lx, self.phys_height - 1 - ly),
            Rotation::Deg270 => (self.phys_width - 1 - ly, lx),
        }
    }

    fn pack_pixel(&self, r: u8, g: u8, b: u8) -> u32 {
        let pack_ch = |val: u8, bf: FbBitfield| -> u32 {
            if bf.length == 0 {
                return 0;
            }
            let scaled = if bf.length >= 8 {
                u32::from(val)
            } else {
                u32::from(val) >> (8 - bf.length)
            };
            scaled << bf.offset
        };
        pack_ch(r, self.red) | pack_ch(g, self.green) | pack_ch(b, self.blue)
    }
}

/// Blit an RGBA `Canvas` into a raw framebuffer byte slice honoring `stride_bytes`, pixel format,
/// and panel `rotation`.
pub fn blit_canvas_to_slice(
    canvas: &Canvas,
    geom: &FbGeometry,
    rotation: Rotation,
    dst: &mut [u8],
) {
    let (lw, lh) = geom.logical_dimensions(rotation);
    let draw_w = canvas.width.min(lw);
    let draw_h = canvas.height.min(lh);
    let bpp = geom.bytes_per_pixel;

    for ly in 0..draw_h {
        let src_row = ly * canvas.width * 4;
        for lx in 0..draw_w {
            let off = src_row + lx * 4;
            let r = canvas.pixels[off];
            let g = canvas.pixels[off + 1];
            let b = canvas.pixels[off + 2];

            let (px, py) = geom.map_pixel(lx, ly, rotation);
            let dst_off = py * geom.stride_bytes + px * bpp;
            if dst_off + bpp > dst.len() {
                continue;
            }
            let packed = geom.pack_pixel(r, g, b);
            match bpp {
                4 => {
                    let bytes = (packed | 0xFF00_0000).to_le_bytes();
                    dst[dst_off..dst_off + 4].copy_from_slice(&bytes);
                }
                3 => {
                    let bytes = packed.to_le_bytes();
                    dst[dst_off..dst_off + 3].copy_from_slice(&bytes[..3]);
                }
                2 => {
                    let bytes = (packed as u16).to_le_bytes();
                    dst[dst_off..dst_off + 2].copy_from_slice(&bytes);
                }
                _ => {}
            }
        }
    }
}

pub struct Framebuffer {
    file: std::fs::File,
    tty_file: Option<std::fs::File>,
    restore_text_on_drop: bool,
    mmap_ptr: Option<*mut u8>,
    len: usize,
    backbuf: Vec<u8>,
    pub geom: FbGeometry,
    pub rotation: Rotation,
}

impl Framebuffer {
    /// Open `/dev/fb0` (or `path`), query geometry, allocate a stride-accurate backbuffer, and
    /// choose rotation. Portrait panels (`phys_h > phys_w`) default to `Deg90` when not overridden.
    pub fn open(path: &str, rotation_override: Option<Rotation>) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        let fd = file.as_raw_fd();
        sys::fb_unblank(fd);
        let var: FbVarScreeninfo = sys::fb_get_var_info(fd)?;
        let fix: FbFixScreeninfo = sys::fb_get_fix_info(fd)?;

        let bpp = (var.bits_per_pixel / 8) as usize;
        if !(2..=4).contains(&bpp) || var.xres == 0 || var.yres == 0 {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!(
                    "unsupported framebuffer format {}x{} {}bpp",
                    var.xres, var.yres, var.bits_per_pixel
                ),
            ));
        }

        let stride_bytes = if fix.line_length > 0 {
            fix.line_length as usize
        } else {
            var.xres as usize * bpp
        };
        let frame_len = stride_bytes * var.yres as usize;
        let mmap_len = (fix.smem_len as usize).max(frame_len);
        let mmap_ptr = sys::mmap_rw(fd, mmap_len).ok();

        // Silence kernel fbcon VT cursor while Omaboot owns the framebuffer.
        let tty_file = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/tty0")
            .ok();
        if let Some(ref tty) = tty_file {
            sys::tty_set_graphics_mode(tty.as_raw_fd(), true);
        }

        let geom = FbGeometry {
            phys_width: var.xres as usize,
            phys_height: var.yres as usize,
            stride_bytes,
            bytes_per_pixel: bpp,
            red: var.red,
            green: var.green,
            blue: var.blue,
        };

        let default_rotation = if geom.phys_height > geom.phys_width {
            Rotation::Deg90
        } else {
            Rotation::Deg0
        };
        let rotation = rotation_override.unwrap_or(default_rotation);

        Ok(Self {
            file,
            tty_file,
            restore_text_on_drop: true,
            mmap_ptr,
            len: mmap_len,
            backbuf: vec![0u8; frame_len],
            geom,
            rotation,
        })
    }

    /// Leave `/dev/tty0` in `KD_GRAPHICS` on drop so `fbcon` does not overwrite the final handoff
    /// splash across `switch_root` before Plymouth or a Wayland compositor takes DRM master.
    pub fn retain_splash_on_drop(&mut self) {
        self.restore_text_on_drop = false;
    }

    pub fn logical_size(&self) -> (usize, usize) {
        self.geom.logical_dimensions(self.rotation)
    }

    /// Blit `canvas` into the stride-accurate backbuffer and flush to `/dev/fb0`.
    ///
    /// Uses `write_all` at offset 0 first because Linux DRM fbdev emulation (`simpledrm`,
    /// `drm_msm`) flushes dirty damage regions synchronously on `fb_write`, whereas `mmap`
    /// writes rely on deferred-I/O timers that can miss short boot screens.
    pub fn present(&mut self, canvas: &Canvas) -> io::Result<&'static str> {
        blit_canvas_to_slice(canvas, &self.geom, self.rotation, &mut self.backbuf);

        let write_res = self
            .file
            .seek(SeekFrom::Start(0))
            .and_then(|_| self.file.write_all(&self.backbuf));

        if write_res.is_ok() {
            return Ok("write");
        }

        if let Some(ptr) = self.mmap_ptr {
            let copy_len = self.backbuf.len().min(self.len);
            let dst = unsafe { slice::from_raw_parts_mut(ptr, copy_len) };
            dst.copy_from_slice(&self.backbuf[..copy_len]);
            return Ok("mmap");
        }

        Err(write_res.unwrap_err())
    }
}

impl Drop for Framebuffer {
    fn drop(&mut self) {
        if self.restore_text_on_drop {
            if let Some(ref tty) = self.tty_file {
                sys::tty_set_graphics_mode(tty.as_raw_fd(), false);
            }
        }
        if let Some(ptr) = self.mmap_ptr {
            let _ = sys::munmap_raw(ptr, self.len);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logo::Rgba;

    #[test]
    fn portrait_panel_with_row_padding_rotates_cleanly() {
        // Mirrors Odin 2 Portal stride padding concept on a small 4x6 portrait panel (stride = 20).
        let geom = FbGeometry {
            phys_width: 4,
            phys_height: 6,
            stride_bytes: 20, // 4 pixels * 4 bytes = 16, plus 4 bytes row padding
            bytes_per_pixel: 4,
            red: FbBitfield {
                offset: 16,
                length: 8,
                msb_right: 0,
            },
            green: FbBitfield {
                offset: 8,
                length: 8,
                msb_right: 0,
            },
            blue: FbBitfield {
                offset: 0,
                length: 8,
                msb_right: 0,
            },
        };
        assert_eq!(geom.logical_dimensions(Rotation::Deg90), (6, 4));

        let mut canvas = Canvas::new(6, 4, Rgba::rgb(0, 0, 0));
        // Logical top-left (0, 0) -> red
        canvas.set_pixel(0, 0, Rgba::rgb(0xAA, 0xBB, 0xCC));

        let mut fb = vec![0u8; geom.stride_bytes * geom.phys_height];
        blit_canvas_to_slice(&canvas, &geom, Rotation::Deg90, &mut fb);

        // Deg90 maps (0, 0) -> (px = 0, py = 5)
        let off = 5 * geom.stride_bytes;
        assert_eq!(&fb[off..off + 4], &[0xCC, 0xBB, 0xAA, 0xFF]);
    }
}
