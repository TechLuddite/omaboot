use omaboot::bls::{discover_bls_entries, discover_esp_kernel_images, BlsEntry};
use omaboot::boot::build_plan;
use omaboot::logo;
use omaboot::menu::BootMenu;
use omaboot::render::{render_menu, render_plymouth_dir, Theme};
use omaboot::runtime;
use omaboot::snapper::{discover_snapshots, SnapshotEntry};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

fn print_usage() {
    eprintln!(
        "omaboot {}: Linux DRM/KMS and kexec boot manager\n\
         \n\
         Usage:\n\
           omaboot --init\n\
           omaboot --preview <out.ppm> [--width W] [--height H] [--colors-toml FILE] [--scan-snapshots DIR] [--scan-boot DIR]\n\
           omaboot --render-plymouth-dir <dir> [--colors-toml FILE]\n\
           omaboot --emit-logo-svg <out.svg> [--scale N]\n\
           omaboot --dry-run [--scan-snapshots DIR] [--scan-boot DIR] [--select IDX]\n\
           omaboot --version\n",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    // When invoked as PID 1 (initramfs /init), launch the live boot manager directly.
    if process::id() == 1 {
        runtime::run_initramfs();
    }

    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print_usage();
        return;
    }

    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("omaboot {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    if args.iter().any(|a| a == "--init") {
        runtime::run_initramfs();
    }

    let mut preview_path: Option<PathBuf> = None;
    let mut plymouth_dir: Option<PathBuf> = None;
    let mut colors_toml: Option<PathBuf> = None;
    let mut emit_svg_path: Option<PathBuf> = None;
    let mut dry_run = false;
    let mut width: usize = 1920;
    let mut height: usize = 1080;
    let mut svg_scale: usize = 8;
    let mut snapshots_dir: Option<PathBuf> = None;
    let mut boot_dir: Option<PathBuf> = None;
    let mut select_idx: usize = 0;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--preview" => {
                i += 1;
                preview_path = args.get(i).map(PathBuf::from);
            }
            "--render-plymouth-dir" => {
                i += 1;
                plymouth_dir = args.get(i).map(PathBuf::from);
            }
            "--colors-toml" => {
                i += 1;
                colors_toml = args.get(i).map(PathBuf::from);
            }
            "--emit-logo-svg" => {
                i += 1;
                emit_svg_path = args.get(i).map(PathBuf::from);
            }
            "--dry-run" => {
                dry_run = true;
            }
            "--width" => {
                i += 1;
                width = args
                    .get(i)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(width);
            }
            "--height" => {
                i += 1;
                height = args
                    .get(i)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(height);
            }
            "--scale" => {
                i += 1;
                svg_scale = args
                    .get(i)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(svg_scale);
            }
            "--scan-snapshots" => {
                i += 1;
                snapshots_dir = args.get(i).map(PathBuf::from);
            }
            "--scan-boot" => {
                i += 1;
                boot_dir = args.get(i).map(PathBuf::from);
            }
            "--select" => {
                i += 1;
                select_idx = args
                    .get(i)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
            }
            other => {
                eprintln!("Unknown argument: {other}");
                print_usage();
                process::exit(2);
            }
        }
        i += 1;
    }

    if let Some(svg_out) = emit_svg_path {
        let svg = logo::render_svg(svg_scale.max(1));
        if let Err(err) = fs::write(&svg_out, svg) {
            eprintln!("Failed to write SVG {}: {err}", svg_out.display());
            process::exit(1);
        }
        println!("Wrote 8-bit smiley face monitor SVG to {}", svg_out.display());
        return;
    }

    let snapshots = match snapshots_dir.as_deref() {
        Some(dir) => discover_snapshots(dir, "/@/.snapshots"),
        None if preview_path.is_some() => vec![
            SnapshotEntry {
                num: 4,
                snap_type: "pre".to_string(),
                date: "2026-12-15 01:00:00".to_string(),
                description: "before kernel update".to_string(),
                subvol: "/@/.snapshots/4/snapshot".to_string(),
                read_only: true,
            },
            SnapshotEntry {
                num: 1,
                snap_type: "single".to_string(),
                date: "2026-12-11 04:00:00".to_string(),
                description: "btrfs baseline".to_string(),
                subvol: "/@/.snapshots/1/snapshot".to_string(),
                read_only: true,
            },
        ],
        None => discover_snapshots(Path::new("/mnt/btrfs/@/.snapshots"), "/@/.snapshots"),
    };

    let bls_entries = match boot_dir.as_deref() {
        Some(dir) => discover_bls_entries(dir),
        None if preview_path.is_some() => vec![BlsEntry {
            id: "01-mainline".to_string(),
            title: "Linux 7.4 Mainline".to_string(),
            version: Some("7.4.0-handheld".to_string()),
            linux: PathBuf::from("/boot/Image-7.4"),
            initrd: Some(PathBuf::from("/boot/initramfs-7.4.img")),
            devicetree: None,
            options: "root=PARTLABEL=LINUX_ROOT rw rootflags=subvol=/@".to_string(),
        }],
        None => Vec::new(),
    };
    let esp_images = boot_dir
        .as_deref()
        .map(discover_esp_kernel_images)
        .unwrap_or_default();

    let root_label = if preview_path.is_some() && snapshots_dir.is_none() {
        "PARTLABEL=LINUX_ROOT"
    } else {
        "PARTLABEL=OMARCHY_ROOT"
    };

    let mut menu = BootMenu::build(
        root_label,
        "/@",
        &snapshots,
        &bls_entries,
        &esp_images,
        Some(3),
    );
    if select_idx < menu.entries.len() {
        menu.selected = select_idx;
    }

    let theme = match colors_toml.as_deref() {
        Some(path) => match Theme::load_from_file(path) {
            Some(t) => t,
            None => {
                eprintln!(
                    "Warning: could not parse {}; falling back to default theme",
                    path.display()
                );
                Theme::default()
            }
        },
        None => Theme::default(),
    };

    if let Some(dir) = plymouth_dir {
        if let Err(err) = render_plymouth_dir(&dir, &theme) {
            eprintln!("Failed to render Plymouth assets to {}: {err}", dir.display());
            process::exit(1);
        }
        println!(
            "Rendered Plymouth assets for theme '{}' to {}",
            theme.name,
            dir.display()
        );
        return;
    }

    if let Some(out) = preview_path {
        let canvas = render_menu(&menu, width, height, &theme);
        if let Err(err) = canvas.write_ppm(&out) {
            eprintln!("Failed to write preview {}: {err}", out.display());
            process::exit(1);
        }
        println!(
            "Rendered {}x{} preview ({} entries) to {}",
            width,
            height,
            menu.entries.len(),
            out.display()
        );
        return;
    }

    if dry_run {
        println!("{}: {}", menu.title, menu.subtitle);
        for (idx, entry) in menu.entries.iter().enumerate() {
            let marker = if idx == menu.selected { ">" } else { " " };
            println!(
                "{marker} [{idx}] [{}] {} ({})",
                entry.badge, entry.label, entry.detail
            );
        }
        if let Some(chosen) = menu.entries.get(menu.selected) {
            let plan = build_plan(&chosen.target);
            println!("\nDry-run plan ({}):", plan.action);
            for step in plan.steps {
                println!("  - {step}");
            }
        }
        return;
    }

    print_usage();
}
