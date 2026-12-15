//! Android `boot.img` v0 parser for extracting kernel, ramdisk, and cmdline for `kexec_file_load`.

use std::fs;
use std::io;
use std::path::Path;

pub const BOOT_MAGIC: &[u8; 8] = b"ANDROID!";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AndroidBootImage {
    pub kernel: Vec<u8>,
    pub ramdisk: Vec<u8>,
    pub page_size: usize,
    pub name: String,
    pub cmdline: String,
}

fn align_up(size: usize, page_size: usize) -> usize {
    if page_size == 0 {
        return size;
    }
    let rem = size % page_size;
    if rem == 0 {
        size
    } else {
        size + (page_size - rem)
    }
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

/// Parse an Android `boot.img` v0 binary slice into its kernel, ramdisk, and cmdline.
pub fn parse_boot_img_v0(data: &[u8]) -> io::Result<AndroidBootImage> {
    if data.len() < 576 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "boot.img too small for v0 header",
        ));
    }
    if &data[..8] != BOOT_MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing ANDROID! magic",
        ));
    }

    let kernel_size = read_u32_le(data, 8).unwrap_or(0) as usize;
    let ramdisk_size = read_u32_le(data, 16).unwrap_or(0) as usize;
    let page_size = read_u32_le(data, 36).unwrap_or(0) as usize;
    let header_version = read_u32_le(data, 40).unwrap_or(0);

    if header_version != 0 {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("unsupported Android boot image header version {header_version}"),
        ));
    }
    if page_size < 576 || !page_size.is_power_of_two() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid boot.img page_size {page_size}"),
        ));
    }

    let name = read_cstr(&data[48..64]);
    let cmdline = read_cstr(&data[64..576]);

    let kernel_off = page_size;
    let kernel_end = kernel_off.saturating_add(kernel_size);
    if kernel_end > data.len() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "boot.img truncated inside kernel payload",
        ));
    }

    let ramdisk_off = kernel_off + align_up(kernel_size, page_size);
    let ramdisk_end = ramdisk_off.saturating_add(ramdisk_size);
    if ramdisk_end > data.len() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "boot.img truncated inside ramdisk payload",
        ));
    }

    Ok(AndroidBootImage {
        kernel: data[kernel_off..kernel_end].to_vec(),
        ramdisk: data[ramdisk_off..ramdisk_end].to_vec(),
        page_size,
        name,
        cmdline,
    })
}

/// Extract kernel and ramdisk from an Android `boot.img` v0 file into `stage_dir`.
pub fn extract_to_dir(
    boot_img_path: &Path,
    stage_dir: &Path,
) -> io::Result<(std::path::PathBuf, Option<std::path::PathBuf>, String)> {
    let data = fs::read(boot_img_path)?;
    let parsed = parse_boot_img_v0(&data)?;
    fs::create_dir_all(stage_dir)?;

    let kernel_path = stage_dir.join("Image");
    fs::write(&kernel_path, &parsed.kernel)?;

    let ramdisk_path = if parsed.ramdisk.is_empty() {
        None
    } else {
        let p = stage_dir.join("initrd.img");
        fs::write(&p, &parsed.ramdisk)?;
        Some(p)
    };

    Ok((kernel_path, ramdisk_path, parsed.cmdline))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synthetic_v0_boot_img() {
        let page_size = 4096usize;
        let kernel = b"FAKE_LINUX_IMAGE";
        let ramdisk = b"FAKE_CPIO_GZ";
        let mut img = vec![0u8; page_size * 3];
        img[0..8].copy_from_slice(BOOT_MAGIC);
        img[8..12].copy_from_slice(&(kernel.len() as u32).to_le_bytes());
        img[16..20].copy_from_slice(&(ramdisk.len() as u32).to_le_bytes());
        img[36..40].copy_from_slice(&(page_size as u32).to_le_bytes());
        img[48..55].copy_from_slice(b"omaboot");
        img[64..86].copy_from_slice(b"rdinit=/init console=0");
        img[page_size..page_size + kernel.len()].copy_from_slice(kernel);
        img[page_size * 2..page_size * 2 + ramdisk.len()].copy_from_slice(ramdisk);

        let parsed = parse_boot_img_v0(&img).unwrap();
        assert_eq!(parsed.kernel, kernel);
        assert_eq!(parsed.ramdisk, ramdisk);
        assert_eq!(parsed.page_size, 4096);
        assert_eq!(parsed.name, "omaboot");
        assert_eq!(parsed.cmdline, "rdinit=/init console=0");
    }

    #[test]
    fn rejects_bad_magic() {
        let bad = vec![0u8; 4096];
        assert!(parse_boot_img_v0(&bad).is_err());
    }
}
