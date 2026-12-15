//! Minimal static PID 1 target init used by `scripts/test-qemu.py` to prove real `switch_root`.

use omaboot::sys::{self, LINUX_REBOOT_CMD_POWER_OFF};
use std::fs::{self, OpenOptions};
use std::io::Write;

fn main() {
    let marker = fs::read_to_string("/etc/omaboot-test-marker")
        .unwrap_or_else(|_| "unknown".to_string());
    let line = format!("OMABOOT_QEMU_SWITCH_ROOT_OK marker={}\n", marker.trim());

    if let Ok(mut console) = OpenOptions::new().write(true).open("/dev/console") {
        let _ = console.write_all(line.as_bytes());
        let _ = console.flush();
    } else {
        print!("{line}");
    }

    let _ = sys::linux_reboot(LINUX_REBOOT_CMD_POWER_OFF);
}
