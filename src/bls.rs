//! Boot Loader Specification (`/boot/loader/entries/*.conf`) and Portal `/boot/KERNEL*` discovery.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlsEntry {
    pub id: String,
    pub title: String,
    pub version: Option<String>,
    pub linux: PathBuf,
    pub initrd: Option<PathBuf>,
    pub devicetree: Option<PathBuf>,
    pub options: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootImageEntry {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

/// Parse one Boot Loader Specification `.conf` file.
pub fn parse_bls_entry(id: &str, content: &str, boot_root: &Path) -> Option<BlsEntry> {
    let mut title: Option<String> = None;
    let mut version: Option<String> = None;
    let mut linux: Option<PathBuf> = None;
    let mut initrd: Option<PathBuf> = None;
    let mut devicetree: Option<PathBuf> = None;
    let mut options: Vec<String> = Vec::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let key = parts.next()?.trim();
        let val = parts.next().unwrap_or("").trim();
        if val.is_empty() {
            continue;
        }
        match key {
            "title" => title = Some(val.to_string()),
            "version" => version = Some(val.to_string()),
            "linux" => linux = Some(resolve_boot_path(boot_root, val)),
            "initrd" => initrd = Some(resolve_boot_path(boot_root, val)),
            "devicetree" => devicetree = Some(resolve_boot_path(boot_root, val)),
            "options" => options.push(val.to_string()),
            _ => {}
        }
    }

    let linux_path = linux?;
    Some(BlsEntry {
        id: id.to_string(),
        title: title.unwrap_or_else(|| id.to_string()),
        version,
        linux: linux_path,
        initrd,
        devicetree,
        options: options.join(" "),
    })
}

/// Discover BLS entries under `<boot_root>/loader/entries/*.conf`.
pub fn discover_bls_entries(boot_root: &Path) -> Vec<BlsEntry> {
    let entries_dir = boot_root.join("loader/entries");
    let Ok(read_dir) = fs::read_dir(&entries_dir) else {
        return Vec::new();
    };

    let mut parsed = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("conf") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Ok(content) = fs::read_to_string(&path) {
            if let Some(bls) = parse_bls_entry(stem, &content, boot_root) {
                parsed.push(bls);
            }
        }
    }

    parsed.sort_by(|a, b| a.id.cmp(&b.id));
    parsed
}

/// Discover standalone Android `boot.img` kernels on the Portal ESP (e.g. `KERNEL`, `KERNEL.bak`, `KERNEL.v3`).
pub fn discover_esp_kernel_images(boot_root: &Path) -> Vec<BootImageEntry> {
    let Ok(read_dir) = fs::read_dir(boot_root) else {
        return Vec::new();
    };

    let mut found = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name == "KERNEL" || name.starts_with("KERNEL.") {
            let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if size_bytes > 0 {
                found.push(BootImageEntry {
                    name: name.to_string(),
                    path,
                    size_bytes,
                });
            }
        }
    }

    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn resolve_boot_path(boot_root: &Path, raw: &str) -> PathBuf {
    boot_root.join(raw.trim_start_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_bls_entry_with_multiple_options() {
        let raw = r#"
# Mainline Portal kernel
title   Linux 7.4-rc4 Portal Mainline
version 7.4.0-rc4-npu-ll
linux   /Image-7.4-rc4
initrd  /initramfs-7.4-rc4.img
devicetree /dtbs/qcs8550-ayntec-odin2portal.dtb
options root=PARTLABEL=OMARCHY_ROOT rw
options rootflags=subvol=/@,compress=zstd:1
"#;
        let entry = parse_bls_entry("01-mainline", raw, Path::new("/boot")).unwrap();
        assert_eq!(entry.title, "Linux 7.4-rc4 Portal Mainline");
        assert_eq!(entry.version.as_deref(), Some("7.4.0-rc4-npu-ll"));
        assert_eq!(entry.linux, PathBuf::from("/boot/Image-7.4-rc4"));
        assert_eq!(
            entry.initrd,
            Some(PathBuf::from("/boot/initramfs-7.4-rc4.img"))
        );
        assert_eq!(
            entry.devicetree,
            Some(PathBuf::from("/boot/dtbs/qcs8550-ayntec-odin2portal.dtb"))
        );
        assert_eq!(
            entry.options,
            "root=PARTLABEL=OMARCHY_ROOT rw rootflags=subvol=/@,compress=zstd:1"
        );
    }

    #[test]
    fn discovers_bls_and_esp_kernel_images() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let boot_root = std::env::temp_dir().join(format!("omaboot-bls-test-{nonce}"));
        fs::create_dir_all(boot_root.join("loader/entries")).unwrap();
        fs::write(
            boot_root.join("loader/entries/10-mainline.conf"),
            "title Mainline\nlinux /vmlinuz\noptions rw\n",
        )
        .unwrap();
        fs::write(boot_root.join("KERNEL"), b"ANDROID!fake").unwrap();
        fs::write(boot_root.join("KERNEL.bak"), b"ANDROID!backup").unwrap();
        fs::write(boot_root.join("README.txt"), b"ignore").unwrap();

        let bls = discover_bls_entries(&boot_root);
        let imgs = discover_esp_kernel_images(&boot_root);
        fs::remove_dir_all(&boot_root).unwrap();

        assert_eq!(bls.len(), 1);
        assert_eq!(bls[0].id, "10-mainline");
        assert_eq!(imgs.len(), 2);
        assert_eq!(imgs[0].name, "KERNEL");
        assert_eq!(imgs[1].name, "KERNEL.bak");
    }
}
