//! Linux `evdev` event decoding for handheld gamepads, volume/power keys, keyboards, and touchscreens.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuInput {
    Up,
    Down,
    Select,
    Back,
    Recovery,
    CancelCountdown,
}

// Standard Linux input-event-codes.h constants.
pub const EV_KEY: u16 = 0x01;
pub const EV_ABS: u16 = 0x03;

pub const KEY_ESC: u16 = 1;
pub const KEY_ENTER: u16 = 28;
pub const KEY_SPACE: u16 = 57;
pub const KEY_UP: u16 = 103;
pub const KEY_DOWN: u16 = 108;
pub const KEY_VOLUMEDOWN: u16 = 114;
pub const KEY_VOLUMEUP: u16 = 115;
pub const KEY_POWER: u16 = 116;
pub const KEY_R: u16 = 19;

pub const BTN_SOUTH: u16 = 304; // A / Cross
pub const BTN_EAST: u16 = 305; // B / Circle
pub const BTN_START: u16 = 315;
pub const BTN_DPAD_UP: u16 = 544;
pub const BTN_DPAD_DOWN: u16 = 545;

pub const ABS_HAT0Y: u16 = 0x11;

/// Decoded Linux `struct input_event` (64-bit layout: 24 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawInputEvent {
    pub ev_type: u16,
    pub code: u16,
    pub value: i32,
}

impl RawInputEvent {
    /// Decode a 24-byte native-endian Linux `struct input_event` (64-bit `timeval`).
    pub fn from_bytes_64(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 24 {
            return None;
        }
        let ev_type = u16::from_ne_bytes([bytes[16], bytes[17]]);
        let code = u16::from_ne_bytes([bytes[18], bytes[19]]);
        let value = i32::from_ne_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        Some(Self {
            ev_type,
            code,
            value,
        })
    }
}

/// Map a raw `evdev` event into a `MenuInput`. Key releases (`value == 0`) are ignored.
pub fn map_event(event: RawInputEvent) -> Option<MenuInput> {
    match event.ev_type {
        EV_KEY if event.value == 1 || event.value == 2 => match event.code {
            KEY_UP | KEY_VOLUMEUP | BTN_DPAD_UP => Some(MenuInput::Up),
            KEY_DOWN | KEY_VOLUMEDOWN | BTN_DPAD_DOWN => Some(MenuInput::Down),
            KEY_ENTER | KEY_POWER | BTN_SOUTH | BTN_START => Some(MenuInput::Select),
            KEY_ESC | BTN_EAST => Some(MenuInput::Back),
            KEY_R => Some(MenuInput::Recovery),
            KEY_SPACE => Some(MenuInput::CancelCountdown),
            _ => None,
        },
        EV_ABS if event.code == ABS_HAT0Y => match event.value {
            -1 => Some(MenuInput::Up),
            1 => Some(MenuInput::Down),
            _ => None,
        },
        _ => None,
    }
}

/// Map a touchscreen tap `(y, row_top, row_height, row_count)` to a menu row index.
pub fn hit_test_row(
    y: usize,
    row_top: usize,
    row_height: usize,
    row_count: usize,
) -> Option<usize> {
    if row_height == 0 || y < row_top {
        return None;
    }
    let idx = (y - row_top) / row_height;
    if idx < row_count {
        Some(idx)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_gamepad_volume_and_keyboard_inputs() {
        assert_eq!(
            map_event(RawInputEvent {
                ev_type: EV_KEY,
                code: BTN_SOUTH,
                value: 1,
            }),
            Some(MenuInput::Select)
        );
        assert_eq!(
            map_event(RawInputEvent {
                ev_type: EV_KEY,
                code: KEY_VOLUMEUP,
                value: 1,
            }),
            Some(MenuInput::Up)
        );
        assert_eq!(
            map_event(RawInputEvent {
                ev_type: EV_ABS,
                code: ABS_HAT0Y,
                value: 1,
            }),
            Some(MenuInput::Down)
        );
        assert_eq!(
            map_event(RawInputEvent {
                ev_type: EV_KEY,
                code: BTN_SOUTH,
                value: 0, // release ignored
            }),
            None
        );
    }

    #[test]
    fn decodes_64bit_input_event_bytes() {
        let mut buf = [0u8; 24];
        buf[16..18].copy_from_slice(&EV_KEY.to_ne_bytes());
        buf[18..20].copy_from_slice(&KEY_ENTER.to_ne_bytes());
        buf[20..24].copy_from_slice(&1i32.to_ne_bytes());
        let ev = RawInputEvent::from_bytes_64(&buf).unwrap();
        assert_eq!(map_event(ev), Some(MenuInput::Select));
    }

    #[test]
    fn hit_tests_touch_rows() {
        assert_eq!(hit_test_row(100, 120, 40, 4), None);
        assert_eq!(hit_test_row(120, 120, 40, 4), Some(0));
        assert_eq!(hit_test_row(199, 120, 40, 4), Some(1));
        assert_eq!(hit_test_row(280, 120, 40, 4), None);
    }
}
