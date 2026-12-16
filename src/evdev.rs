//! Non-blocking multiplexed `evdev` and optional serial/console input poller for early boot.

use crate::input::{map_event, MenuInput, RawInputEvent};
use crate::sys::{self, PollFd, POLLIN};
use std::fs;
use std::os::fd::RawFd;

pub struct EvdevDevice {
    pub fd: RawFd,
    pub path: String,
    pub name: String,
}

pub struct InputMux {
    evdev_devs: Vec<EvdevDevice>,
    console_fd: Option<RawFd>,
}

impl InputMux {
    /// Open all readable `/dev/input/event*` devices non-blocking and drain any buffered startup
    /// events so held boot keys do not immediately trigger selection.
    pub fn open(include_console: bool) -> Self {
        let mut evdev_devs = Vec::new();
        if let Ok(entries) = fs::read_dir("/dev/input") {
            let mut names: Vec<String> = entries
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().into_string().ok()?;
                    if name.starts_with("event") {
                        Some(name)
                    } else {
                        None
                    }
                })
                .collect();
            names.sort();
            for ev_name in names {
                let path = format!("/dev/input/{ev_name}");
                if let Ok(fd) = sys::open_nonblock_ro(&path) {
                    drain_fd(fd);
                    let dev_name =
                        fs::read_to_string(format!("/sys/class/input/{ev_name}/device/name"))
                            .map(|s| s.trim().to_string())
                            .unwrap_or_else(|_| "unknown".to_string());
                    evdev_devs.push(EvdevDevice {
                        fd,
                        path,
                        name: dev_name,
                    });
                }
            }
        }

        let console_fd = if include_console {
            sys::open_nonblock_ro("/dev/console")
                .ok()
                .inspect(|&fd| drain_fd(fd))
        } else {
            None
        };

        Self {
            evdev_devs,
            console_fd,
        }
    }

    pub fn device_count(&self) -> usize {
        self.evdev_devs.len()
    }

    pub fn device_summaries(&self) -> Vec<String> {
        self.evdev_devs
            .iter()
            .map(|d| format!("{} ({})", d.path, d.name))
            .collect()
    }

    /// Wait up to `timeout_ms` for any mapped `MenuInput` from `evdev` or optional serial console.
    /// Returns `(MenuInput, source_description)`.
    pub fn poll_input(&self, timeout_ms: i32) -> Option<(MenuInput, String)> {
        let mut pfds: Vec<PollFd> = self
            .evdev_devs
            .iter()
            .map(|d| PollFd {
                fd: d.fd,
                events: POLLIN,
                revents: 0,
            })
            .collect();

        if let Some(cfd) = self.console_fd {
            pfds.push(PollFd {
                fd: cfd,
                events: POLLIN,
                revents: 0,
            });
        }

        if pfds.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(timeout_ms.max(0) as u64));
            return None;
        }

        let ready = sys::poll_fds(&mut pfds, timeout_ms).ok()?;
        if ready == 0 {
            return None;
        }

        let evdev_count = self.evdev_devs.len();
        for (idx, pfd) in pfds.iter().enumerate() {
            if (pfd.revents & POLLIN) == 0 {
                continue;
            }
            if idx < evdev_count {
                let dev = &self.evdev_devs[idx];
                let mut buf = [0u8; 24 * 8];
                if let Ok(n) = sys::read_fd(pfd.fd, &mut buf) {
                    for chunk in buf[..n].as_chunks::<24>().0 {
                        if let Some(raw) = RawInputEvent::from_bytes_64(chunk) {
                            if let Some(mapped) = map_event(raw) {
                                let src = format!(
                                    "{} ({}) type={} code={} val={}",
                                    dev.path, dev.name, raw.ev_type, raw.code, raw.value
                                );
                                return Some((mapped, src));
                            }
                        }
                    }
                }
            } else {
                let mut buf = [0u8; 16];
                if let Ok(n) = sys::read_fd(pfd.fd, &mut buf) {
                    if let Some(mapped) = decode_console_bytes(&buf[..n]) {
                        return Some((mapped, format!("/dev/console bytes={:?}", &buf[..n])));
                    }
                }
            }
        }

        None
    }
}

impl Drop for InputMux {
    fn drop(&mut self) {
        for d in &self.evdev_devs {
            sys::close_fd(d.fd);
        }
        if let Some(cfd) = self.console_fd {
            sys::close_fd(cfd);
        }
    }
}

fn drain_fd(fd: RawFd) {
    let mut scratch = [0u8; 256];
    for _ in 0..16 {
        match sys::read_fd(fd, &mut scratch) {
            Ok(n) if n > 0 => continue,
            _ => break,
        }
    }
}

/// Decode serial/VT keystrokes (ANSI arrows, `j`/`k`, Enter, `r`, Space, Esc) into `MenuInput`.
pub fn decode_console_bytes(bytes: &[u8]) -> Option<MenuInput> {
    if bytes.starts_with(b"\x1b[A") {
        return Some(MenuInput::Up);
    }
    if bytes.starts_with(b"\x1b[B") {
        return Some(MenuInput::Down);
    }
    match bytes.first().copied()? {
        b'k' | b'K' | b'w' | b'W' => Some(MenuInput::Up),
        b'j' | b'J' | b's' | b'S' => Some(MenuInput::Down),
        b'\r' | b'\n' => Some(MenuInput::Select),
        b'r' | b'R' => Some(MenuInput::Recovery),
        b' ' => Some(MenuInput::CancelCountdown),
        0x1b => Some(MenuInput::Back),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_serial_console_arrows_and_keys() {
        assert_eq!(decode_console_bytes(b"\x1b[A"), Some(MenuInput::Up));
        assert_eq!(decode_console_bytes(b"\x1b[B"), Some(MenuInput::Down));
        assert_eq!(decode_console_bytes(b"j"), Some(MenuInput::Down));
        assert_eq!(decode_console_bytes(b"k"), Some(MenuInput::Up));
        assert_eq!(decode_console_bytes(b"\n"), Some(MenuInput::Select));
        assert_eq!(decode_console_bytes(b"r"), Some(MenuInput::Recovery));
        assert_eq!(decode_console_bytes(b" "), Some(MenuInput::CancelCountdown));
    }
}
