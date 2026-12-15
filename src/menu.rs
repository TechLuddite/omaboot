//! Boot menu state machine combining Btrfs root/snapshots, BLS/ESP kernels, and recovery tools.

use crate::bls::{BlsEntry, BootImageEntry};
use crate::input::MenuInput;
use crate::snapper::SnapshotEntry;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootTarget {
    /// Fast same-kernel `switch_root` into a Btrfs subvolume (default `/@` or a Snapper snapshot).
    SwitchRootSubvol {
        root_spec: String,
        subvol: String,
        read_only: bool,
    },
    /// Alternate kernel handoff via `kexec_file_load` using a BLS entry.
    KexecBls(BlsEntry),
    /// Alternate Android `boot.img` on the ESP (extracted and handed off via `kexec_file_load`).
    KexecBootImage { name: String, path: PathBuf },
    /// Built-in USB gadget SSH recovery shell (`192.168.77.2`).
    UsbRecovery { ip_cidr: String },
    /// Clean hardware reboot.
    Reboot,
    /// Clean hardware poweroff.
    Poweroff,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    pub badge: String,
    pub label: String,
    pub detail: String,
    pub target: BootTarget,
}

#[derive(Debug, Clone)]
pub struct BootMenu {
    pub title: String,
    pub subtitle: String,
    pub entries: Vec<MenuEntry>,
    pub selected: usize,
    pub countdown_secs: Option<u32>,
}

impl BootMenu {
    /// Build the boot menu from discovered Snapper snapshots, BLS entries, and ESP kernel images.
    pub fn build(
        root_spec: &str,
        default_subvol: &str,
        snapshots: &[SnapshotEntry],
        bls_entries: &[BlsEntry],
        esp_images: &[BootImageEntry],
        countdown_secs: Option<u32>,
    ) -> Self {
        let mut entries = Vec::new();

        entries.push(MenuEntry {
            badge: "ROOT".to_string(),
            label: format!("Boot system ({default_subvol})"),
            detail: format!("switch_root {root_spec} subvol={default_subvol}"),
            target: BootTarget::SwitchRootSubvol {
                root_spec: root_spec.to_string(),
                subvol: default_subvol.to_string(),
                read_only: false,
            },
        });

        for snap in snapshots {
            let desc = if snap.description.is_empty() {
                snap.snap_type.clone()
            } else {
                snap.description.clone()
            };
            let detail = if snap.date.is_empty() {
                format!("subvol={} [ro]", snap.subvol)
            } else {
                format!("{} | {} [ro]", snap.date, snap.subvol)
            };
            entries.push(MenuEntry {
                badge: format!("SNAP #{}", snap.num),
                label: format!("Snapshot #{}: {desc}", snap.num),
                detail,
                target: BootTarget::SwitchRootSubvol {
                    root_spec: root_spec.to_string(),
                    subvol: snap.subvol.clone(),
                    read_only: snap.read_only,
                },
            });
        }

        for bls in bls_entries {
            let ver = bls
                .version
                .as_deref()
                .map(|v| format!(" ({v})"))
                .unwrap_or_default();
            entries.push(MenuEntry {
                badge: "KEXEC".to_string(),
                label: format!("{}{ver}", bls.title),
                detail: format!("kexec {}", bls.linux.display()),
                target: BootTarget::KexecBls(bls.clone()),
            });
        }

        for img in esp_images {
            let mib = (img.size_bytes as f64) / (1024.0 * 1024.0);
            entries.push(MenuEntry {
                badge: "ESP".to_string(),
                label: format!("ESP image: {}", img.name),
                detail: format!("kexec {} ({mib:.1} MiB)", img.path.display()),
                target: BootTarget::KexecBootImage {
                    name: img.name.clone(),
                    path: img.path.clone(),
                },
            });
        }

        entries.push(MenuEntry {
            badge: "USB".to_string(),
            label: "USB RAM Recovery Shell".to_string(),
            detail: "Start USB gadget SSH on 192.168.77.2".to_string(),
            target: BootTarget::UsbRecovery {
                ip_cidr: "192.168.77.2/30".to_string(),
            },
        });

        entries.push(MenuEntry {
            badge: "PWR".to_string(),
            label: "Reboot".to_string(),
            detail: "Restart device".to_string(),
            target: BootTarget::Reboot,
        });

        entries.push(MenuEntry {
            badge: "PWR".to_string(),
            label: "Power off".to_string(),
            detail: "Shut down device".to_string(),
            target: BootTarget::Poweroff,
        });

        Self {
            title: "OMABOOT".to_string(),
            subtitle: "Linux DRM/KMS + kexec Boot Manager".to_string(),
            entries,
            selected: 0,
            countdown_secs,
        }
    }

    /// Handle one user input event. Returns the chosen `BootTarget` when an entry is activated.
    pub fn handle_input(&mut self, input: MenuInput) -> Option<BootTarget> {
        self.countdown_secs = None;
        match input {
            MenuInput::Up => {
                if !self.entries.is_empty() {
                    self.selected = if self.selected == 0 {
                        self.entries.len() - 1
                    } else {
                        self.selected - 1
                    };
                }
                None
            }
            MenuInput::Down => {
                if !self.entries.is_empty() {
                    self.selected = (self.selected + 1) % self.entries.len();
                }
                None
            }
            MenuInput::Select => self.entries.get(self.selected).map(|e| e.target.clone()),
            MenuInput::Recovery => self
                .entries
                .iter()
                .find(|e| matches!(e.target, BootTarget::UsbRecovery { .. }))
                .map(|e| e.target.clone()),
            MenuInput::Back | MenuInput::CancelCountdown => None,
        }
    }

    /// Advance the auto-boot countdown by 1 second. Returns the selected target when it hits 0.
    pub fn tick_second(&mut self) -> Option<BootTarget> {
        let secs = self.countdown_secs?;
        if secs <= 1 {
            self.countdown_secs = Some(0);
            self.entries.get(self.selected).map(|e| e.target.clone())
        } else {
            self.countdown_secs = Some(secs - 1);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_menu() -> BootMenu {
        let snaps = vec![SnapshotEntry {
            num: 2,
            snap_type: "single".to_string(),
            date: "2026-12-15 00:00:00".to_string(),
            description: "pre-update".to_string(),
            subvol: "/@/.snapshots/2/snapshot".to_string(),
            read_only: true,
        }];
        BootMenu::build("PARTLABEL=OMARCHY_ROOT", "/@", &snaps, &[], &[], Some(5))
    }

    #[test]
    fn navigation_wraps_and_cancels_countdown() {
        let mut menu = sample_menu();
        assert_eq!(menu.selected, 0);
        assert_eq!(menu.countdown_secs, Some(5));

        assert_eq!(menu.handle_input(MenuInput::Up), None);
        assert_eq!(menu.countdown_secs, None);
        assert_eq!(menu.selected, menu.entries.len() - 1);

        assert_eq!(menu.handle_input(MenuInput::Down), None);
        assert_eq!(menu.selected, 0);
    }

    #[test]
    fn countdown_boots_default_entry() {
        let mut menu = sample_menu();
        menu.countdown_secs = Some(2);
        assert_eq!(menu.tick_second(), None);
        assert_eq!(menu.countdown_secs, Some(1));
        let chosen = menu.tick_second().expect("should trigger auto-boot");
        assert!(matches!(
            chosen,
            BootTarget::SwitchRootSubvol { ref subvol, .. } if subvol == "/@"
        ));
    }

    #[test]
    fn recovery_hotkey_selects_usb_recovery() {
        let mut menu = sample_menu();
        let chosen = menu.handle_input(MenuInput::Recovery).unwrap();
        assert!(matches!(chosen, BootTarget::UsbRecovery { .. }));
    }
}
