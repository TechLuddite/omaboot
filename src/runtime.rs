//! PID 1 / initramfs runtime: early mounts, block discovery, framebuffer UI loop, and handoff.

use crate::bls::{discover_bls_entries, discover_esp_kernel_images};
use crate::bootimg;
use crate::evdev::InputMux;
use crate::fbdev::{Framebuffer, Rotation};
use crate::menu::{BootMenu, BootTarget};
use crate::render::{render_menu, render_splash, Theme};
use crate::snapper::discover_snapshots;
use crate::sys::{
    self, LINUX_REBOOT_CMD_KEXEC, LINUX_REBOOT_CMD_POWER_OFF, LINUX_REBOOT_CMD_RESTART, MNT_DETACH,
    MS_MOVE, MS_NOATIME, MS_RDONLY,
};
use crate::theme::discover_theme;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::time::{Duration, Instant};

const PROBE_BTRFS_DIR: &str = "/run/omaboot/btrfs";
const PROBE_BOOT_DIR: &str = "/run/omaboot/boot";
const STAGE_KEXEC_DIR: &str = "/run/omaboot/stage";
const SNAP_LOWER_DIR: &str = "/run/omaboot/snap-lower";
const SNAP_RW_DIR: &str = "/run/omaboot/snap-rw";
const BOOT_LOG_PATH: &str = "/run/omaboot/boot.log";
const NEWROOT_DIR: &str = "/newroot";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeConfig {
    pub root_partname: String,
    pub boot_partname: String,
    pub default_subvol: String,
    pub timeout_secs: u32,
    pub default_select: usize,
    pub rotate: Option<Rotation>,
    pub force_recovery: bool,
    pub console_input: bool,
    pub quiet: bool,
    pub rootflags_override: Option<String>,
    pub init_binary: String,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            root_partname: "OMARCHY_ROOT".to_string(),
            boot_partname: "OMARCHY_BOOT".to_string(),
            default_subvol: "/@".to_string(),
            timeout_secs: 3,
            default_select: 0,
            rotate: None,
            force_recovery: false,
            console_input: false,
            quiet: false,
            rootflags_override: None,
            init_binary: "/sbin/init".to_string(),
        }
    }
}

/// Parse `omaboot.*` and `rootflags=` tokens from `/proc/cmdline`.
pub fn parse_cmdline(cmdline: &str) -> RuntimeConfig {
    let mut cfg = RuntimeConfig::default();
    for token in cmdline.split_whitespace() {
        if let Some(val) = token.strip_prefix("omaboot.root=") {
            if !val.is_empty() {
                cfg.root_partname = val.to_string();
            }
        } else if let Some(val) = token.strip_prefix("omaboot.boot=") {
            if !val.is_empty() {
                cfg.boot_partname = val.to_string();
            }
        } else if let Some(val) = token.strip_prefix("omaboot.subvol=") {
            if !val.is_empty() {
                cfg.default_subvol = val.to_string();
            }
        } else if let Some(val) = token.strip_prefix("omaboot.timeout=") {
            if let Ok(secs) = val.parse::<u32>() {
                cfg.timeout_secs = secs;
            }
        } else if let Some(val) = token.strip_prefix("omaboot.select=") {
            if let Ok(idx) = val.parse::<usize>() {
                cfg.default_select = idx;
            }
        } else if let Some(val) = token.strip_prefix("omaboot.rotate=") {
            if let Ok(deg) = val.parse::<u32>() {
                cfg.rotate = Rotation::from_degrees(deg);
            }
        } else if token == "omaboot.recovery=1" || token == "omaboot.recovery" {
            cfg.force_recovery = true;
        } else if token == "omaboot.console_input=1" || token == "omaboot.console_input" {
            cfg.console_input = true;
        } else if token == "quiet" {
            cfg.quiet = true;
        } else if let Some(val) = token.strip_prefix("omaboot.init=") {
            if !val.is_empty() {
                cfg.init_binary = val.to_string();
            }
        } else if let Some(val) = token.strip_prefix("rootflags=") {
            if !val.is_empty() {
                cfg.rootflags_override = Some(val.to_string());
            }
        }
    }
    cfg
}

static CONSOLE_QUIET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn log_console(msg: &str) {
    let uptime = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next().map(str::to_string))
        .unwrap_or_else(|| "0.00".to_string());
    let line = format!("[omaboot {uptime}s] {msg}\n");

    if !CONSOLE_QUIET.load(std::sync::atomic::Ordering::Relaxed) {
        if let Ok(mut f) = OpenOptions::new().write(true).open("/dev/console") {
            let _ = f.write_all(line.as_bytes());
        } else {
            eprint!("{line}");
        }
    }

    let _ = fs::create_dir_all("/run/omaboot");
    if let Ok(mut lf) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(BOOT_LOG_PATH)
    {
        let _ = lf.write_all(line.as_bytes());
    }
}

fn ensure_early_mounts() {
    for (src, tgt, fs_type) in [
        ("devtmpfs", "/dev", "devtmpfs"),
        ("proc", "/proc", "proc"),
        ("sysfs", "/sys", "sysfs"),
        ("tmpfs", "/run", "tmpfs"),
    ] {
        let _ = fs::create_dir_all(tgt);
        let _ = sys::linux_mount(src, tgt, Some(fs_type), 0, None);
    }
    let _ = fs::create_dir_all(NEWROOT_DIR);
}

/// Find a `/dev/<DEVNAME>` block device matching `PARTNAME=<target>` under `/sys/class/block`.
pub fn find_block_by_partname(sys_block_dir: &Path, partname: &str) -> Option<String> {
    if partname.starts_with("/dev/") && Path::new(partname).exists() {
        return Some(partname.to_string());
    }
    let entries = fs::read_dir(sys_block_dir).ok()?;
    for entry in entries.flatten() {
        let uevent_path = entry.path().join("uevent");
        let Ok(content) = fs::read_to_string(&uevent_path) else {
            continue;
        };
        let mut devname: Option<&str> = None;
        let mut found_part: Option<&str> = None;
        for line in content.lines() {
            if let Some(v) = line.strip_prefix("DEVNAME=") {
                devname = Some(v.trim());
            } else if let Some(v) = line.strip_prefix("PARTNAME=") {
                found_part = Some(v.trim());
            }
        }
        if found_part == Some(partname) {
            if let Some(dev) = devname {
                return Some(format!("/dev/{dev}"));
            }
        }
    }
    None
}

fn wait_for_path(path: &str, max_wait: Duration) -> bool {
    let start = Instant::now();
    while !Path::new(path).exists() {
        if start.elapsed() >= max_wait {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

fn wait_for_partname(partname: &str, max_wait: Duration) -> Option<String> {
    let start = Instant::now();
    loop {
        if let Some(dev) = find_block_by_partname(Path::new("/sys/class/block"), partname) {
            return Some(dev);
        }
        if start.elapsed() >= max_wait {
            return None;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn unmount_probes() {
    let _ = sys::linux_umount(PROBE_BTRFS_DIR, MNT_DETACH);
    let _ = sys::linux_umount(PROBE_BOOT_DIR, MNT_DETACH);
}

fn render_console_menu(menu: &BootMenu) {
    let mut lines = String::new();
    lines.push_str(&format!("\n=== {} ({}) ===\n", menu.title, menu.subtitle));
    match menu.countdown_secs {
        Some(s) => lines.push_str(&format!(
            "Auto-boot in {s}s (j/k or arrows, Enter to boot)\n"
        )),
        None => lines.push_str("Countdown paused (j/k or arrows, Enter to boot)\n"),
    }
    for (idx, entry) in menu.entries.iter().enumerate() {
        let mark = if idx == menu.selected { ">" } else { " " };
        lines.push_str(&format!(
            "{mark} [{idx}] [{}] {} ({})\n",
            entry.badge, entry.label, entry.detail
        ));
    }
    log_console(&lines);
}

/// Entrypoint for real PID 1 / initramfs execution (`omaboot --init` or invoked as `/init`).
pub fn run_initramfs() -> ! {
    ensure_early_mounts();

    let cmdline = fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let cfg = parse_cmdline(&cmdline);
    if cfg.quiet && !cfg.console_input {
        CONSOLE_QUIET.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    log_console(&format!("Omaboot {} starting", env!("CARGO_PKG_VERSION")));

    if cfg.force_recovery {
        log_console("omaboot.recovery requested on cmdline");
        exec_recovery_shell();
    }

    let root_dev = wait_for_partname(&cfg.root_partname, Duration::from_secs(15));
    let boot_dev = find_block_by_partname(Path::new("/sys/class/block"), &cfg.boot_partname);

    log_console(&format!(
        "discovered root={:?} boot={:?}",
        root_dev, boot_dev
    ));

    // Probe Btrfs top-level read-only for Snapper snapshots and active user theme.
    let mut snapshots = Vec::new();
    let mut btrfs_mounted = false;
    if let Some(ref dev) = root_dev {
        let _ = fs::create_dir_all(PROBE_BTRFS_DIR);
        if sys::linux_mount(
            dev,
            PROBE_BTRFS_DIR,
            Some("btrfs"),
            MS_RDONLY,
            Some("subvolid=5"),
        )
        .is_ok()
        {
            btrfs_mounted = true;
            let snaps_dir = Path::new(PROBE_BTRFS_DIR).join("@/.snapshots");
            snapshots = discover_snapshots(&snaps_dir, "/@/.snapshots");
            log_console(&format!("found {} Snapper snapshot(s)", snapshots.len()));
        }
    }

    // Probe ESP read-only for BLS entries and standalone KERNEL* images.
    let mut bls_entries = Vec::new();
    let mut esp_images = Vec::new();
    let mut boot_mounted = false;
    if let Some(ref dev) = boot_dev {
        let _ = fs::create_dir_all(PROBE_BOOT_DIR);
        if sys::linux_mount(dev, PROBE_BOOT_DIR, Some("vfat"), MS_RDONLY, None).is_ok() {
            boot_mounted = true;
            bls_entries = discover_bls_entries(Path::new(PROBE_BOOT_DIR));
            esp_images = discover_esp_kernel_images(Path::new(PROBE_BOOT_DIR));
            log_console(&format!(
                "found {} BLS entr(y/ies) and {} ESP image(s)",
                bls_entries.len(),
                esp_images.len()
            ));
        }
    }

    let theme = match discover_theme(
        btrfs_mounted.then_some(Path::new(PROBE_BTRFS_DIR)),
        boot_mounted.then_some(Path::new(PROBE_BOOT_DIR)),
    ) {
        Some((loaded, path)) => {
            log_console(&format!(
                "loaded theme {:?} (light={}) from {}",
                loaded.name,
                loaded.is_light,
                path.display()
            ));
            loaded
        }
        None => {
            log_console("no user theme found; using default palette");
            Theme::default()
        }
    };

    let root_spec = root_dev
        .clone()
        .unwrap_or_else(|| format!("PARTLABEL={}", cfg.root_partname));
    let countdown = if cfg.timeout_secs > 0 {
        Some(cfg.timeout_secs)
    } else {
        None
    };

    let mut menu = BootMenu::build(
        &root_spec,
        &cfg.default_subvol,
        &snapshots,
        &bls_entries,
        &esp_images,
        countdown,
    );
    if cfg.default_select < menu.entries.len() {
        menu.selected = cfg.default_select;
    }

    // Wait briefly for DRM fbdev (`msmdrmfb` on SM8550 probes ~400 ms after UFS `sda18`).
    let fb_appeared = wait_for_path("/dev/fb0", Duration::from_secs(3));
    log_console(&format!("/dev/fb0 exists={fb_appeared}"));
    let mut fb = match Framebuffer::open("/dev/fb0", cfg.rotate) {
        Ok(f) => {
            let (lw, lh) = f.logical_size();
            log_console(&format!(
                "fb0 ready: phys={}x{} stride={} bpp={} rgb=({}/{},{}/{},{}/{}) logical={}x{} rot={:?}",
                f.geom.phys_width,
                f.geom.phys_height,
                f.geom.stride_bytes,
                f.geom.bytes_per_pixel * 8,
                f.geom.red.offset,
                f.geom.red.length,
                f.geom.green.offset,
                f.geom.green.length,
                f.geom.blue.offset,
                f.geom.blue.length,
                lw,
                lh,
                f.rotation
            ));
            Some(f)
        }
        Err(err) => {
            log_console(&format!("fb0 open failed: {err}"));
            None
        }
    };

    let mux = InputMux::open(cfg.console_input);
    log_console(&format!(
        "input mux opened {} evdev device(s): {:?}",
        mux.device_count(),
        mux.device_summaries()
    ));

    let mut last_tick = Instant::now();
    let mut dirty = true;
    let mut first_frame_logged = false;

    let chosen = loop {
        if dirty {
            if let Some(ref mut f) = fb {
                let (lw, lh) = f.logical_size();
                let canvas = render_menu(&menu, lw, lh, &theme);
                let res = f.present(&canvas);
                if !first_frame_logged {
                    log_console(&format!("fb0 frame presented: {res:?}"));
                    first_frame_logged = true;
                }
            }
            render_console_menu(&menu);
            dirty = false;
        }

        if let Some((input, src)) = mux.poll_input(100) {
            log_console(&format!("input {:?} from {src}", input));
            dirty = true;
            if let Some(target) = menu.handle_input(input) {
                log_console(&format!("selected target: {target:?}"));
                break target;
            }
        }

        if menu.countdown_secs.is_some() && last_tick.elapsed() >= Duration::from_secs(1) {
            last_tick = Instant::now();
            dirty = true;
            if let Some(target) = menu.tick_second() {
                log_console(&format!("countdown expired -> {target:?}"));
                break target;
            }
        }
    };

    // Paint a clean centered themed splash right before handing off so the transition across
    // `switch_root` into Plymouth / Hyprland stays visually continuous.
    if let Some(ref mut f) = fb {
        let splash_msg = match &chosen {
            BootTarget::SwitchRootSubvol {
                subvol, read_only, ..
            } => {
                if *read_only {
                    format!("Starting snapshot {subvol}...")
                } else {
                    "Starting system...".to_string()
                }
            }
            BootTarget::KexecBls(bls) => format!("Loading {}...", bls.title),
            BootTarget::KexecBootImage { name, .. } => format!("Loading {name}..."),
            BootTarget::UsbRecovery { .. } => "Starting USB recovery...".to_string(),
            BootTarget::Reboot => "Restarting...".to_string(),
            BootTarget::Poweroff => "Shutting down...".to_string(),
        };
        let (lw, lh) = f.logical_size();
        let splash = render_splash(&splash_msg, lw, lh, &theme);
        let _ = f.present(&splash);
        if cfg.quiet && matches!(chosen, BootTarget::SwitchRootSubvol { .. }) {
            f.retain_splash_on_drop();
        }
    }

    drop(mux);
    drop(fb);

    execute_target(&chosen, &cfg, root_dev.as_deref());
    log_console("boot target failed; falling back to recovery");
    exec_recovery_shell();
}

fn execute_target(target: &BootTarget, cfg: &RuntimeConfig, root_dev: Option<&str>) {
    match target {
        BootTarget::SwitchRootSubvol {
            root_spec,
            subvol,
            read_only,
        } => {
            unmount_probes();
            let dev = root_dev.unwrap_or(root_spec.as_str());
            if let Err(err) = mount_and_switch_root(dev, subvol, *read_only, cfg) {
                log_console(&format!("switch_root failed: {err}"));
            }
        }
        BootTarget::KexecBls(bls) => {
            if let Err(err) = kexec_from_files(&bls.linux, bls.initrd.as_deref(), &bls.options) {
                log_console(&format!("kexec BLS failed: {err}"));
            }
        }
        BootTarget::KexecBootImage { name, path } => {
            log_console(&format!("staging ESP boot.img {name} for kexec"));
            match bootimg::extract_to_dir(path, Path::new(STAGE_KEXEC_DIR)) {
                Ok((kernel, initrd, cmdline)) => {
                    if let Err(err) = kexec_from_files(&kernel, initrd.as_deref(), &cmdline) {
                        log_console(&format!("kexec boot.img failed: {err}"));
                    }
                }
                Err(err) => log_console(&format!("failed to unpack {name}: {err}")),
            }
        }
        BootTarget::UsbRecovery { .. } => {
            unmount_probes();
            exec_recovery_shell();
        }
        BootTarget::Reboot => {
            unmount_probes();
            log_console("rebooting system");
            let _ = sys::linux_reboot(LINUX_REBOOT_CMD_RESTART);
        }
        BootTarget::Poweroff => {
            unmount_probes();
            log_console("powering off system");
            let _ = sys::linux_reboot(LINUX_REBOOT_CMD_POWER_OFF);
        }
    }
}

fn overlayfs_available() -> bool {
    fs::read_to_string("/proc/filesystems")
        .map(|s| s.lines().any(|l| l.trim().ends_with("overlay")))
        .unwrap_or(false)
}

fn ensure_overlayfs_loaded() -> bool {
    if overlayfs_available() {
        return true;
    }
    for candidate in ["/lib/modules/overlay.ko", "/usr/lib/modules/overlay.ko"] {
        if let Ok(f) = File::open(candidate) {
            match sys::linux_finit_module(f.as_raw_fd()) {
                Ok(()) => {
                    log_console(&format!("loaded overlay module from {candidate}"));
                    return overlayfs_available();
                }
                Err(err) => {
                    log_console(&format!("failed to load {candidate}: {err}"));
                }
            }
        }
    }
    false
}

/// Comment out the `/` root mount line in an `fstab` file so `systemd-remount-fs` does not fail
/// when `/` is mounted via `overlayfs` over a read-only Snapper snapshot.
pub fn strip_root_fstab_entry(fstab: &str) -> String {
    let mut out = String::with_capacity(fstab.len() + 64);
    for line in fstab.lines() {
        let trimmed = line.trim();
        let is_root_mount = !trimmed.is_empty()
            && !trimmed.starts_with('#')
            && trimmed.split_whitespace().nth(1) == Some("/");
        if is_root_mount {
            out.push_str("# [omaboot overlay snapshot] ");
            out.push_str(line);
            out.push('\n');
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn try_mount_snapshot_overlay(dev: &str, subvol: &str, cfg: &RuntimeConfig) -> io::Result<()> {
    if !ensure_overlayfs_loaded() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "overlayfs not available in kernel or initramfs",
        ));
    }
    fs::create_dir_all(SNAP_LOWER_DIR)?;
    fs::create_dir_all(SNAP_RW_DIR)?;

    let lower_opts = format!("subvol={subvol}");
    sys::linux_mount(
        dev,
        SNAP_LOWER_DIR,
        Some("btrfs"),
        MS_RDONLY | MS_NOATIME,
        Some(&lower_opts),
    )?;

    let init_check = Path::new(SNAP_LOWER_DIR).join(cfg.init_binary.trim_start_matches('/'));
    if !init_check.exists() {
        let _ = sys::linux_umount(SNAP_LOWER_DIR, MNT_DETACH);
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} missing inside snapshot {subvol}", cfg.init_binary),
        ));
    }

    sys::linux_mount("tmpfs", SNAP_RW_DIR, Some("tmpfs"), 0, Some("mode=0755"))?;
    let upper = format!("{SNAP_RW_DIR}/upper");
    let work = format!("{SNAP_RW_DIR}/work");
    fs::create_dir_all(&upper)?;
    fs::create_dir_all(&work)?;

    let ov_opts = format!("lowerdir={SNAP_LOWER_DIR},upperdir={upper},workdir={work}");
    if let Err(err) = sys::linux_mount("overlay", NEWROOT_DIR, Some("overlay"), 0, Some(&ov_opts)) {
        let _ = sys::linux_umount(SNAP_RW_DIR, MNT_DETACH);
        let _ = sys::linux_umount(SNAP_LOWER_DIR, MNT_DETACH);
        return Err(err);
    }

    // Rewrite only the RAM upper copy of /etc/fstab to skip remounting `/` over overlayfs.
    let fstab_path = Path::new(NEWROOT_DIR).join("etc/fstab");
    if let Ok(existing) = fs::read_to_string(&fstab_path) {
        let patched = strip_root_fstab_entry(&existing);
        let _ = fs::write(&fstab_path, patched);
    }

    log_console(&format!(
        "mounted overlayfs over read-only snapshot {dev} ({subvol}) at {NEWROOT_DIR}"
    ));
    Ok(())
}

fn mount_and_switch_root(
    dev: &str,
    subvol: &str,
    read_only: bool,
    cfg: &RuntimeConfig,
) -> io::Result<()> {
    let mut mounted = false;

    if read_only {
        match try_mount_snapshot_overlay(dev, subvol, cfg) {
            Ok(()) => mounted = true,
            Err(err) => {
                log_console(&format!(
                    "overlayfs snapshot mount failed ({err}); falling back to direct read-only mount"
                ));
            }
        }
    }

    if !mounted {
        let mut attempts: Vec<(&str, u64, String)> = Vec::new();
        if let Some(ref rf) = cfg.rootflags_override {
            attempts.push(("btrfs", 0, rf.clone()));
        }
        let flags = if read_only {
            MS_RDONLY | MS_NOATIME
        } else {
            MS_NOATIME
        };
        attempts.push(("btrfs", flags, format!("compress=zstd:1,subvol={subvol}")));
        attempts.push(("btrfs", flags, format!("subvol={subvol}")));
        if subvol == cfg.default_subvol {
            attempts.push(("btrfs", 0, String::new()));
            attempts.push(("ext4", 0, String::new()));
        }

        for (fstype, mflags, opts) in &attempts {
            let opt_ref = if opts.is_empty() {
                None
            } else {
                Some(opts.as_str())
            };
            if sys::linux_mount(dev, NEWROOT_DIR, Some(fstype), *mflags as _, opt_ref).is_ok() {
                let init_check =
                    Path::new(NEWROOT_DIR).join(cfg.init_binary.trim_start_matches('/'));
                if init_check.exists() {
                    mounted = true;
                    log_console(&format!(
                        "mounted {dev} ({fstype}, opts={opts}) at {NEWROOT_DIR}"
                    ));
                    break;
                }
                let _ = sys::linux_umount(NEWROOT_DIR, MNT_DETACH);
            }
        }
    }

    if !mounted {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("unable to mount {dev} with {}", cfg.init_binary),
        ));
    }

    for dir in ["dev", "proc", "sys", "run"] {
        let src = format!("/{dir}");
        let dst = format!("{NEWROOT_DIR}/{dir}");
        let _ = fs::create_dir_all(&dst);
        let _ = sys::linux_mount(&src, &dst, None, MS_MOVE, None);
    }

    // Prefer BusyBox switch_root when packaged in the initramfs, else use native Rust switch_root.
    for candidate in [
        "/sbin/switch_root",
        "/usr/bin/switch_root",
        "/bin/switch_root",
    ] {
        if Path::new(candidate).exists() {
            log_console(&format!(
                "exec {candidate} {NEWROOT_DIR} {}",
                cfg.init_binary
            ));
            let err = sys::exec_program(candidate, &[NEWROOT_DIR, &cfg.init_binary]);
            log_console(&format!("{candidate} exec failed: {err}"));
        }
    }

    log_console(&format!("native switch_root -> {}", cfg.init_binary));
    sys::native_switch_root(NEWROOT_DIR, &cfg.init_binary)
}

fn kexec_from_files(
    kernel_path: &Path,
    initrd_path: Option<&Path>,
    cmdline: &str,
) -> io::Result<()> {
    let kernel_file = File::open(kernel_path)?;
    let (initrd_file, flags) = match initrd_path {
        Some(p) => (Some(File::open(p)?), 0u64),
        None => (None, 2u64), // KEXEC_FILE_NO_INITRAMFS = 0x2
    };
    let initrd_fd = initrd_file.as_ref().map_or(-1, |f| f.as_raw_fd());

    log_console(&format!(
        "calling kexec_file_load kernel={} initrd={:?}",
        kernel_path.display(),
        initrd_path
    ));
    sys::linux_kexec_file_load(kernel_file.as_raw_fd(), initrd_fd, cmdline, flags as _)?;
    unmount_probes();
    sys::linux_reboot(LINUX_REBOOT_CMD_KEXEC)
}

fn exec_recovery_shell() -> ! {
    for candidate in ["/bootstrap-init", "/bin/sh", "/usr/bin/sh"] {
        if Path::new(candidate).exists() {
            log_console(&format!("exec recovery {candidate}"));
            let _ = sys::exec_program(candidate, &[]);
        }
    }
    log_console("no recovery shell available; halting");
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_kernel_cmdline_overrides() {
        let cfg = parse_cmdline(
            "rdinit=/init omaboot.root=CUSTOM_ROOT omaboot.boot=ESP omaboot.timeout=8 omaboot.rotate=270 omaboot.init=/bin/test-init rootflags=subvol=/@/.snapshots/2/snapshot",
        );
        assert_eq!(cfg.root_partname, "CUSTOM_ROOT");
        assert_eq!(cfg.boot_partname, "ESP");
        assert_eq!(cfg.timeout_secs, 8);
        assert_eq!(cfg.rotate, Some(Rotation::Deg270));
        assert_eq!(cfg.init_binary, "/bin/test-init");
        assert_eq!(
            cfg.rootflags_override.as_deref(),
            Some("subvol=/@/.snapshots/2/snapshot")
        );
    }

    #[test]
    fn strips_only_root_mount_from_overlay_fstab() {
        let fstab = "\
PARTLABEL=OMARCHY_ROOT / btrfs rw,subvol=/@ 0 0
PARTLABEL=OMARCHY_ROOT /home btrfs rw,subvol=/@home 0 0
PARTLABEL=OMARCHY_BOOT /boot vfat rw 0 2
";
        let out = strip_root_fstab_entry(fstab);
        assert!(out.contains("# [omaboot overlay snapshot] PARTLABEL=OMARCHY_ROOT / btrfs"));
        assert!(out.contains("\nPARTLABEL=OMARCHY_ROOT /home btrfs"));
        assert!(out.contains("\nPARTLABEL=OMARCHY_BOOT /boot vfat"));
    }

    #[test]
    fn discovers_block_device_from_sysfs_uevent() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("omaboot-sysblock-{nonce}"));
        fs::create_dir_all(dir.join("sda17")).unwrap();
        fs::create_dir_all(dir.join("sda18")).unwrap();
        fs::write(
            dir.join("sda17/uevent"),
            "MAJOR=8\nMINOR=17\nDEVNAME=sda17\nPARTNAME=OMARCHY_BOOT\n",
        )
        .unwrap();
        fs::write(
            dir.join("sda18/uevent"),
            "MAJOR=8\nMINOR=18\nDEVNAME=sda18\nPARTNAME=OMARCHY_ROOT\n",
        )
        .unwrap();

        assert_eq!(
            find_block_by_partname(&dir, "OMARCHY_ROOT").as_deref(),
            Some("/dev/sda18")
        );
        assert_eq!(
            find_block_by_partname(&dir, "OMARCHY_BOOT").as_deref(),
            Some("/dev/sda17")
        );
        assert_eq!(find_block_by_partname(&dir, "MISSING"), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}
