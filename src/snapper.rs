//! Discovery and XML metadata parsing for Btrfs Snapper snapshots (`@/.snapshots/*/info.xml`).

use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotEntry {
    pub num: u64,
    pub snap_type: String,
    pub date: String,
    pub description: String,
    /// Relative Btrfs subvolume path suitable for `mount -o subvol=...` (e.g. `/@/.snapshots/4/snapshot`).
    pub subvol: String,
    /// Whether this snapshot is expected to be read-only (Snapper default).
    pub read_only: bool,
}

/// Parse a Snapper `info.xml` document into a `SnapshotEntry`.
pub fn parse_info_xml(xml: &str, subvol_prefix: &str) -> Option<SnapshotEntry> {
    let num: u64 = extract_tag(xml, "num")?.trim().parse().ok()?;
    if num == 0 {
        return None;
    }
    let snap_type = extract_tag(xml, "type")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "single".to_string());
    let date = extract_tag(xml, "date")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let description = extract_tag(xml, "description")
        .map(|s| unescape_xml(s.trim()))
        .unwrap_or_default();

    let clean_prefix = subvol_prefix.trim_end_matches('/');
    let subvol = format!("{clean_prefix}/{num}/snapshot");

    Some(SnapshotEntry {
        num,
        snap_type,
        date,
        description,
        subvol,
        read_only: true,
    })
}

/// Scan a mounted Btrfs snapshots directory (e.g. `<btrfs-top>/@/.snapshots`) for valid snapshots.
/// Returns snapshots sorted newest-first (highest snapshot number first).
pub fn discover_snapshots(snapshots_dir: &Path, subvol_prefix: &str) -> Vec<SnapshotEntry> {
    let Ok(read_dir) = fs::read_dir(snapshots_dir) else {
        return Vec::new();
    };

    let mut entries = Vec::new();
    for entry in read_dir.flatten() {
        let dir_path = entry.path();
        if !dir_path.is_dir() {
            continue;
        }
        let info_path = dir_path.join("info.xml");
        let snapshot_subvol_dir = dir_path.join("snapshot");
        if !info_path.is_file() || !snapshot_subvol_dir.is_dir() {
            continue;
        }
        if let Ok(xml) = fs::read_to_string(&info_path) {
            if let Some(parsed) = parse_info_xml(&xml, subvol_prefix) {
                entries.push(parsed);
            }
        }
    }

    entries.sort_by_key(|a| std::cmp::Reverse(a.num));
    entries
}

fn extract_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let rest = &xml[start..];
    let end = rest.find(&close)?;
    Some(&rest[..end])
}

fn unescape_xml(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_standard_snapper_info_xml() {
        let xml = r#"<?xml version="1.0"?>
<snapshot>
  <type>single</type>
  <num>12</num>
  <date>2026-12-11 04:30:00</date>
  <description>pre-update &amp; kernel check</description>
</snapshot>"#;

        let entry = parse_info_xml(xml, "/@/.snapshots").expect("should parse snapshot");
        assert_eq!(entry.num, 12);
        assert_eq!(entry.snap_type, "single");
        assert_eq!(entry.date, "2026-12-11 04:30:00");
        assert_eq!(entry.description, "pre-update & kernel check");
        assert_eq!(entry.subvol, "/@/.snapshots/12/snapshot");
        assert!(entry.read_only);
    }

    #[test]
    fn rejects_invalid_or_zero_snapshot() {
        assert!(parse_info_xml("<snapshot><num>0</num></snapshot>", "/@/.snapshots").is_none());
        assert!(parse_info_xml("<snapshot><num>abc</num></snapshot>", "/@/.snapshots").is_none());
        assert!(parse_info_xml("not xml", "/@/.snapshots").is_none());
    }

    #[test]
    fn discovers_and_sorts_newest_first() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("omaboot-snapper-test-{nonce}"));
        fs::create_dir_all(root.join("1/snapshot")).unwrap();
        fs::create_dir_all(root.join("5/snapshot")).unwrap();
        fs::create_dir_all(root.join("9")).unwrap(); // missing snapshot dir, must be skipped

        fs::write(
            root.join("1/info.xml"),
            "<snapshot><num>1</num><type>single</type><date>2026-12-11 01:00:00</date><description>baseline</description></snapshot>",
        )
        .unwrap();
        fs::write(
            root.join("5/info.xml"),
            "<snapshot><num>5</num><type>pre</type><date>2026-12-15 01:00:00</date><description>after upgrade</description></snapshot>",
        )
        .unwrap();
        fs::write(
            root.join("9/info.xml"),
            "<snapshot><num>9</num><type>single</type></snapshot>",
        )
        .unwrap();

        let found = discover_snapshots(&root, "/@/.snapshots");
        fs::remove_dir_all(&root).unwrap();

        assert_eq!(found.len(), 2);
        assert_eq!(found[0].num, 5);
        assert_eq!(found[1].num, 1);
    }
}
