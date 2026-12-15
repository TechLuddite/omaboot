//! Non-blocking multiplexed `evdev` and serial/console input poller for early boot.

use crate::input::{map_event, MenuInput, RawInputEvent};
use crate::sys::{self, PollFd, POLLIN};
use std::fs;
use std::os::fd::RawFd;

pub struct InputMux {
    evdev_fds: Vec<RawFd>,
    console_fd: Option<RawFd>,
}

impl InputMux {
    /// Open all readable `/dev/input/event*` devices non-blocking, plus optional console fd (stdin).
    pub fn open(include_stdin: bool) -> Self {
        let mut evdev_fds = Vec::new();
        if let Ok(entries) = fs::read_dir("/dev/input") {
            let mut paths: Vec<String> = entries
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().into_string().ok()?;
                    if name.starts_with("event") {
                        Some(format!("/dev/input/{name}"))
                    } else {
                        None
                    }
                })
                .collect();
            paths.sort();
            for path in paths {
                if let Ok(fd) = sys::open_nonblock_ro(&path) {
                    evdev_fds.push(fd);
                }
            }
        }

        let console_fd = if include_stdin {
            sys::open_nonblock_ro("/dev/console").ok()
        } else {
            None
        };

        Self {
            evdev_fds,
            console_fd,
        }
    }

    pub fn device_count(&self) -> usize {
        self.evdev_fds.len()
    }

    /// Wait up to `timeout_ms` for any mapped `MenuInput` from `evdev` or serial console.
    pub fn poll_input(&self, timeout_ms: i32) -> Option<MenuInput> {
        let mut pfds: Vec<PollFd> = self
            .evdev_fds
            .iter()
            .map(|&fd| PollFd {
                fd,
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

        let evdev_count = self.evdev_fds.len();
        for (idx, pfd) in pfds.iter().enumerate() {
            if (pfd.revents & POLLIN) == 0 {
                continue;
            }
            if idx < evdev_count {
                let mut buf = [0u8; 24 * 8];
                if let Ok(n) = sys::read_fd(pfd.fd, &mut buf) {
                    for chunk in buf[..n].as_chunks::<24>().0 {
                        if let Some(raw) = RawInputEvent::from_bytes_64(chunk) {
                            if let Some(mapped) = map_event(raw) {
                                return Some(mapped);
                            }
                        }
                    }
                }
            } else {
                let mut buf = [0u8; 16];
                if let Ok(n) = sys::read_fd(pfd.fd, &mut buf) {
                    if let Some(mapped) = decode_console_bytes(&buf[..n]) {
                        return Some(mapped);
                    }
                }
            }
        }

        None
    }
}

impl Drop for InputMux {
    fn drop(&mut self) {
        for &fd in &self.evdev_fds {
            sys::close_fd(fd);
        }
        if let Some(cfd) = self.console_fd {
            sys::close_fd(cfd);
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
