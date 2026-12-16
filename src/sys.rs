//! Minimal audited Linux FFI and syscall wrappers for PID 1 initramfs execution.
//! Zero external crate dependencies: links directly against the standard libc (musl/glibc).

use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CString};
use std::fs;
use std::io;
use std::os::fd::RawFd;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::ptr;

pub const MS_RDONLY: c_ulong = 1;
pub const MS_NOATIME: c_ulong = 1024;
pub const MS_MOVE: c_ulong = 8192;
pub const MNT_DETACH: c_int = 2;

pub const PROT_READ: c_int = 1;
pub const PROT_WRITE: c_int = 2;
pub const MAP_SHARED: c_int = 1;

pub const POLLIN: i16 = 0x0001;

pub const O_RDONLY: c_int = 0;
pub const O_NONBLOCK: c_int = 0o4000;

pub const FBIOGET_VSCREENINFO: c_ulong = 0x4600;
pub const FBIOGET_FSCREENINFO: c_ulong = 0x4602;
pub const FBIOBLANK: c_ulong = 0x4611;
pub const FB_BLANK_UNBLANK: c_int = 0;

pub const KDSETMODE: c_ulong = 0x4B3A;
pub const KD_TEXT: c_int = 0x00;
pub const KD_GRAPHICS: c_int = 0x01;

pub const LINUX_REBOOT_MAGIC1: c_int = 0xfee1_dead_u32 as c_int;
pub const LINUX_REBOOT_MAGIC2: c_int = 672_274_793;
pub const LINUX_REBOOT_CMD_RESTART: c_int = 0x0123_4567;
pub const LINUX_REBOOT_CMD_POWER_OFF: c_int = 0x4321_fedc;
pub const LINUX_REBOOT_CMD_KEXEC: c_int = 0x4558_4543;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct PollFd {
    pub fd: c_int,
    pub events: i16,
    pub revents: i16,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct FbBitfield {
    pub offset: u32,
    pub length: u32,
    pub msb_right: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct FbVarScreeninfo {
    pub xres: u32,
    pub yres: u32,
    pub xres_virtual: u32,
    pub yres_virtual: u32,
    pub xoffset: u32,
    pub yoffset: u32,
    pub bits_per_pixel: u32,
    pub grayscale: u32,
    pub red: FbBitfield,
    pub green: FbBitfield,
    pub blue: FbBitfield,
    pub transp: FbBitfield,
    pub nonstd: u32,
    pub activate: u32,
    pub height: u32,
    pub width: u32,
    pub accel_flags: u32,
    pub pixclock: u32,
    pub left_margin: u32,
    pub right_margin: u32,
    pub upper_margin: u32,
    pub lower_margin: u32,
    pub hsync_len: u32,
    pub vsync_len: u32,
    pub sync: u32,
    pub vmode: u32,
    pub rotate: u32,
    pub colorspace: u32,
    pub reserved: [u32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct FbFixScreeninfo {
    pub id: [u8; 16],
    pub smem_start: c_ulong,
    pub smem_len: u32,
    pub fb_type: u32,
    pub type_aux: u32,
    pub visual: u32,
    pub xpanstep: u16,
    pub ypanstep: u16,
    pub ywrapstep: u16,
    pub line_length: u32,
    pub mmio_start: c_ulong,
    pub mmio_len: u32,
    pub accel: u32,
    pub capabilities: u16,
    pub reserved: [u16; 2],
}

extern "C" {
    fn mount(
        source: *const c_char,
        target: *const c_char,
        filesystemtype: *const c_char,
        mountflags: c_ulong,
        data: *const c_void,
    ) -> c_int;
    fn umount2(target: *const c_char, flags: c_int) -> c_int;
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn mmap(
        addr: *mut c_void,
        length: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: isize,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, length: usize) -> c_int;
    fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
    fn open(path: *const c_char, oflag: c_int, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    fn sync();
    fn chroot(path: *const c_char) -> c_int;
    fn chdir(path: *const c_char) -> c_int;
    fn execv(path: *const c_char, argv: *const *const c_char) -> c_int;
    fn syscall(number: c_long, ...) -> c_long;
}

pub fn linux_mount(
    source: &str,
    target: &str,
    fstype: Option<&str>,
    flags: c_ulong,
    data: Option<&str>,
) -> io::Result<()> {
    let c_src = CString::new(source).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let c_tgt = CString::new(target).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let c_fs = match fstype {
        Some(s) => Some(CString::new(s).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?),
        None => None,
    };
    let c_data = match data {
        Some(s) => Some(CString::new(s).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?),
        None => None,
    };

    let rc = unsafe {
        mount(
            c_src.as_ptr(),
            c_tgt.as_ptr(),
            c_fs.as_ref().map_or(ptr::null(), |s| s.as_ptr()),
            flags,
            c_data.as_ref().map_or(ptr::null(), |s| s.as_ptr().cast()),
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn linux_umount(target: &str, flags: c_int) -> io::Result<()> {
    let c_tgt = CString::new(target).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let rc = unsafe { umount2(c_tgt.as_ptr(), flags) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn fb_get_var_info(fd: RawFd) -> io::Result<FbVarScreeninfo> {
    let mut info = FbVarScreeninfo::default();
    let rc = unsafe { ioctl(fd, FBIOGET_VSCREENINFO, &mut info as *mut FbVarScreeninfo) };
    if rc == 0 {
        Ok(info)
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn fb_get_fix_info(fd: RawFd) -> io::Result<FbFixScreeninfo> {
    let mut info = FbFixScreeninfo::default();
    let rc = unsafe { ioctl(fd, FBIOGET_FSCREENINFO, &mut info as *mut FbFixScreeninfo) };
    if rc == 0 {
        Ok(info)
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn fb_unblank(fd: RawFd) {
    unsafe {
        let _ = ioctl(fd, FBIOBLANK, FB_BLANK_UNBLANK);
    }
}

pub fn tty_set_graphics_mode(fd: RawFd, graphics: bool) {
    let mode = if graphics { KD_GRAPHICS } else { KD_TEXT };
    unsafe {
        let _ = ioctl(fd, KDSETMODE, mode);
    }
}

pub fn mmap_rw(fd: RawFd, len: usize) -> io::Result<*mut u8> {
    let ptr = unsafe {
        mmap(
            ptr::null_mut(),
            len,
            PROT_READ | PROT_WRITE,
            MAP_SHARED,
            fd,
            0,
        )
    };
    if ptr as isize == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(ptr.cast::<u8>())
    }
}

pub fn munmap_raw(ptr: *mut u8, len: usize) -> io::Result<()> {
    let rc = unsafe { munmap(ptr.cast::<c_void>(), len) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn open_nonblock_ro(path: &str) -> io::Result<RawFd> {
    let c_path = CString::new(path).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let fd = unsafe { open(c_path.as_ptr(), O_RDONLY | O_NONBLOCK) };
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(fd)
    }
}

pub fn close_fd(fd: RawFd) {
    unsafe {
        let _ = close(fd);
    }
}

pub fn read_fd(fd: RawFd, buf: &mut [u8]) -> io::Result<usize> {
    let n = unsafe { read(fd, buf.as_mut_ptr().cast::<c_void>(), buf.len()) };
    if n < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(n as usize)
    }
}

pub fn poll_fds(fds: &mut [PollFd], timeout_ms: i32) -> io::Result<usize> {
    let rc = unsafe { poll(fds.as_mut_ptr(), fds.len() as c_ulong, timeout_ms as c_int) };
    if rc < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(rc as usize)
    }
}

pub fn linux_sync() {
    unsafe {
        sync();
    }
}

pub fn linux_reboot(cmd: c_int) -> io::Result<()> {
    #[cfg(target_arch = "aarch64")]
    const SYS_REBOOT: c_long = 142;
    #[cfg(target_arch = "x86_64")]
    const SYS_REBOOT: c_long = 169;

    linux_sync();
    let rc = unsafe {
        syscall(
            SYS_REBOOT,
            LINUX_REBOOT_MAGIC1 as c_long,
            LINUX_REBOOT_MAGIC2 as c_long,
            cmd as c_long,
            0 as c_long,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn linux_kexec_file_load(
    kernel_fd: RawFd,
    initrd_fd: RawFd,
    cmdline: &str,
    flags: c_ulong,
) -> io::Result<()> {
    let Some(nr) = crate::boot::kexec_file_load_syscall_nr() else {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "kexec_file_load unsupported on this architecture",
        ));
    };
    let c_cmd = CString::new(cmdline).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let cmd_len = c_cmd.as_bytes_with_nul().len() as c_ulong;
    let rc = unsafe {
        syscall(
            nr as c_long,
            kernel_fd as c_long,
            initrd_fd as c_long,
            cmd_len as c_long,
            c_cmd.as_ptr() as c_long,
            flags as c_long,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Load an uncompressed Linux kernel module (`.ko`) from an open file descriptor via `finit_module`.
pub fn linux_finit_module(fd: RawFd) -> io::Result<()> {
    #[cfg(target_arch = "aarch64")]
    const SYS_FINIT_MODULE: c_long = 273;
    #[cfg(target_arch = "x86_64")]
    const SYS_FINIT_MODULE: c_long = 313;

    let empty = CString::new("").unwrap();
    let rc = unsafe {
        syscall(
            SYS_FINIT_MODULE,
            fd as c_long,
            empty.as_ptr() as c_long,
            0 as c_long,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(17) {
            // EEXIST: module is already loaded.
            Ok(())
        } else {
            Err(err)
        }
    }
}

pub fn exec_program(program: &str, args: &[&str]) -> io::Error {
    let Ok(c_prog) = CString::new(program) else {
        return io::Error::from(io::ErrorKind::InvalidInput);
    };
    let mut c_args: Vec<CString> = Vec::with_capacity(args.len() + 1);
    c_args.push(c_prog.clone());
    for arg in args {
        if let Ok(c) = CString::new(*arg) {
            c_args.push(c);
        }
    }
    let mut ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
    ptrs.push(ptr::null());
    unsafe {
        execv(c_prog.as_ptr(), ptrs.as_ptr());
    }
    io::Error::last_os_error()
}

/// Perform a native Linux initramfs `switch_root` into `newroot` and execute `init_path`.
///
/// Clears entries on the old rootfs device, moves `newroot` onto `/`, calls `chroot(".")`,
/// and `execv`s `init_path`. Only call this from PID 1 inside an initramfs!
pub fn native_switch_root(newroot: &str, init_path: &str) -> io::Result<()> {
    let root_dev = fs::metadata("/")?.dev();
    let newroot_path = Path::new(newroot);
    let newroot_dev = fs::metadata(newroot_path)?.dev();
    if root_dev == newroot_dev {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "newroot is on the same filesystem as /",
        ));
    }

    // Best-effort clear old initramfs files on root_dev to reclaim RAM.
    clear_same_dev(Path::new("/"), root_dev);

    let c_newroot =
        CString::new(newroot).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    if unsafe { chdir(c_newroot.as_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    linux_mount(".", "/", None, MS_MOVE, None)?;
    let c_dot = CString::new(".").unwrap();
    if unsafe { chroot(c_dot.as_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if unsafe { chdir(CString::new("/").unwrap().as_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }

    Err(exec_program(init_path, &[]))
}

fn clear_same_dev(dir: &Path, root_dev: u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.dev() != root_dev {
            continue;
        }
        if meta.is_dir() {
            clear_same_dev(&path, root_dev);
            let _ = fs::remove_dir(&path);
        } else {
            let _ = fs::remove_file(&path);
        }
    }
}

#[allow(dead_code)]
fn _assert_types(_: c_uint) {}
