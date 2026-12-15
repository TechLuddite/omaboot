//! Boot target execution planning for `switch_root`, `kexec_file_load`, and USB RAM recovery.

use crate::menu::BootTarget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionPlan {
    pub action: String,
    pub steps: Vec<String>,
}

/// Architecture-specific Linux syscall number for `kexec_file_load`.
pub const fn kexec_file_load_syscall_nr() -> Option<i64> {
    #[cfg(target_arch = "aarch64")]
    {
        Some(294)
    }
    #[cfg(target_arch = "x86_64")]
    {
        Some(320)
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        None
    }
}

/// Produce a deterministic, auditable boot execution plan for a selected `BootTarget`.
pub fn build_plan(target: &BootTarget) -> ExecutionPlan {
    match target {
        BootTarget::SwitchRootSubvol {
            root_spec,
            subvol,
            read_only,
        } => {
            let mode = if *read_only { "ro" } else { "rw" };
            let mount_opts = format!("{mode},noatime,compress=zstd:1,subvol={subvol}");
            ExecutionPlan {
                action: "switch_root".to_string(),
                steps: vec![
                    format!("mount -t btrfs -o {mount_opts} {root_spec} /newroot"),
                    "mount --move /dev /newroot/dev".to_string(),
                    "mount --move /proc /newroot/proc".to_string(),
                    "mount --move /sys /newroot/sys".to_string(),
                    "exec switch_root /newroot /sbin/init".to_string(),
                ],
            }
        }
        BootTarget::KexecBls(bls) => {
            let mut steps = vec![format!("open kernel {}", bls.linux.display())];
            if let Some(initrd) = &bls.initrd {
                steps.push(format!("open initrd {}", initrd.display()));
            }
            if let Some(dtb) = &bls.devicetree {
                steps.push(format!("stage devicetree {}", dtb.display()));
            }
            steps.push(format!(
                "kexec_file_load(nr={:?}) cmdline=\"{}\"",
                kexec_file_load_syscall_nr(),
                bls.options
            ));
            steps.push("reboot(LINUX_REBOOT_CMD_KEXEC)".to_string());
            ExecutionPlan {
                action: "kexec_bls".to_string(),
                steps,
            }
        }
        BootTarget::KexecBootImage { name, path } => ExecutionPlan {
            action: "kexec_bootimg".to_string(),
            steps: vec![
                format!("parse Android boot.img v0 {} ({})", name, path.display()),
                "extract kernel, ramdisk, and cmdline into /run/omaboot/stage".to_string(),
                format!("kexec_file_load(nr={:?})", kexec_file_load_syscall_nr()),
                "reboot(LINUX_REBOOT_CMD_KEXEC)".to_string(),
            ],
        },
        BootTarget::UsbRecovery { ip_cidr } => ExecutionPlan {
            action: "usb_recovery".to_string(),
            steps: vec![
                "configure configfs USB ECM/NCM ethernet gadget".to_string(),
                format!("ip addr add {ip_cidr} dev usb0 && ip link set usb0 up"),
                "exec /sbin/omaboot-recovery-sshd".to_string(),
            ],
        },
        BootTarget::Reboot => ExecutionPlan {
            action: "reboot".to_string(),
            steps: vec!["sync()".to_string(), "reboot(LINUX_REBOOT_CMD_RESTART)".to_string()],
        },
        BootTarget::Poweroff => ExecutionPlan {
            action: "poweroff".to_string(),
            steps: vec!["sync()".to_string(), "reboot(LINUX_REBOOT_CMD_POWER_OFF)".to_string()],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bls::BlsEntry;
    use std::path::PathBuf;

    #[test]
    fn switch_root_snapshot_mounts_read_only() {
        let plan = build_plan(&BootTarget::SwitchRootSubvol {
            root_spec: "PARTLABEL=OMARCHY_ROOT".to_string(),
            subvol: "/@/.snapshots/3/snapshot".to_string(),
            read_only: true,
        });
        assert_eq!(plan.action, "switch_root");
        assert!(plan.steps[0].contains("ro,noatime,compress=zstd:1,subvol=/@/.snapshots/3/snapshot"));
    }

    #[test]
    fn kexec_bls_plan_includes_kernel_and_cmdline() {
        let plan = build_plan(&BootTarget::KexecBls(BlsEntry {
            id: "mainline".to_string(),
            title: "Mainline".to_string(),
            version: Some("7.4".to_string()),
            linux: PathBuf::from("/boot/Image"),
            initrd: Some(PathBuf::from("/boot/initrd.img")),
            devicetree: None,
            options: "root=PARTLABEL=OMARCHY_ROOT rw".to_string(),
        }));
        assert_eq!(plan.action, "kexec_bls");
        assert!(plan.steps.iter().any(|s| s.contains("/boot/Image")));
        assert!(plan.steps.iter().any(|s| s.contains("kexec_file_load")));
    }
}
