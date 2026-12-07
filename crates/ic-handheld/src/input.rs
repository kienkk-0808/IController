use std::time::Instant;

use ic_protocol::{buttons, InputState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceLayout {
    Xbox,
    Nintendo,
}

impl FaceLayout {
    pub fn toggle(self) -> Self {
        match self {
            Self::Xbox => Self::Nintendo,
            Self::Nintendo => Self::Xbox,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum HotkeyAction {
    Exit,
    ToggleBacklight,
    ToggleLayout,
    RumbleUp,
    RumbleDown,
}

#[derive(Debug, Default)]
pub struct RawGamepad {
    pub dpad_up: bool,
    pub dpad_down: bool,
    pub dpad_left: bool,
    pub dpad_right: bool,
    pub south: bool, // Physical B on RG35XX H
    pub east: bool,  // Physical A on RG35XX H
    pub west: bool,  // Physical Y on RG35XX H
    pub north: bool, // Physical X on RG35XX H
    pub l1: bool,
    pub r1: bool,
    pub l2: bool,
    pub r2: bool,
    pub l3: bool,
    pub r3: bool,
    pub select: bool,
    pub start: bool,
    pub menu: bool,
    pub lx: i32,
    pub ly: i32,
    pub rx: i32,
    pub ry: i32,
    pub lx_min: i32,
    pub lx_max: i32,
    pub ly_min: i32,
    pub ly_max: i32,
    pub rx_min: i32,
    pub rx_max: i32,
    pub ry_min: i32,
    pub ry_max: i32,
}

impl RawGamepad {
    pub fn to_input_state(&self, client_id: u32, layout: FaceLayout, deadzone: f32) -> InputState {
        let mut mask = 0u16;
        if self.dpad_up {
            mask |= buttons::DPAD_UP;
        }
        if self.dpad_down {
            mask |= buttons::DPAD_DOWN;
        }
        if self.dpad_left {
            mask |= buttons::DPAD_LEFT;
        }
        if self.dpad_right {
            mask |= buttons::DPAD_RIGHT;
        }
        if self.start {
            mask |= buttons::START;
        }
        if self.select {
            mask |= buttons::BACK;
        }
        if self.l3 {
            mask |= buttons::LEFT_THUMB;
        }
        if self.r3 {
            mask |= buttons::RIGHT_THUMB;
        }
        if self.l1 {
            mask |= buttons::LEFT_SHOULDER;
        }
        if self.r1 {
            mask |= buttons::RIGHT_SHOULDER;
        }

        match layout {
            FaceLayout::Xbox => {
                if self.south {
                    mask |= buttons::A;
                }
                if self.east {
                    mask |= buttons::B;
                }
                if self.west {
                    mask |= buttons::X;
                }
                if self.north {
                    mask |= buttons::Y;
                }
            }
            FaceLayout::Nintendo => {
                if self.east {
                    mask |= buttons::A;
                }
                if self.south {
                    mask |= buttons::B;
                }
                if self.north {
                    mask |= buttons::X;
                }
                if self.west {
                    mask |= buttons::Y;
                }
            }
        }

        let (left_x, left_y) = normalize_stick(
            self.lx,
            self.ly,
            self.lx_min,
            self.lx_max,
            self.ly_min,
            self.ly_max,
            deadzone,
        );
        let (right_x, right_y) = normalize_stick(
            self.rx,
            self.ry,
            self.rx_min,
            self.rx_max,
            self.ry_min,
            self.ry_max,
            deadzone,
        );

        InputState {
            client_id,
            buttons: mask,
            left_trigger: if self.l2 { 255 } else { 0 },
            right_trigger: if self.r2 { 255 } else { 0 },
            left_x,
            left_y,
            right_x,
            right_y,
        }
    }
}

fn normalize_axis(val: i32, min: i32, max: i32) -> f32 {
    if max <= min {
        return 0.0;
    }
    let mid = (min as f32 + max as f32) * 0.5;
    let half = (max as f32 - min as f32) * 0.5;
    ((val as f32 - mid) / half).clamp(-1.0, 1.0)
}

fn normalize_stick(
    x: i32,
    y: i32,
    x_min: i32,
    x_max: i32,
    y_min: i32,
    y_max: i32,
    deadzone: f32,
) -> (i16, i16) {
    let nx = normalize_axis(x, x_min, x_max);
    // Linux evdev Y is positive-down; XInput Y is positive-up.
    let ny = -normalize_axis(y, y_min, y_max);
    let mag = (nx * nx + ny * ny).sqrt();
    if mag < deadzone {
        return (0, 0);
    }
    let scale = ((mag - deadzone) / (1.0 - deadzone)).min(1.0) / mag;
    let sx = (nx * scale * 32767.0).clamp(-32768.0, 32767.0) as i16;
    let sy = (ny * scale * 32767.0).clamp(-32768.0, 32767.0) as i16;
    (sx, sy)
}

pub struct HotkeyDetector {
    menu_start_since: Option<Instant>,
    prev_select: bool,
    prev_west: bool,
    prev_l1: bool,
    prev_r1: bool,
}

impl Default for HotkeyDetector {
    fn default() -> Self {
        Self {
            menu_start_since: None,
            prev_select: false,
            prev_west: false,
            prev_l1: false,
            prev_r1: false,
        }
    }
}

impl HotkeyDetector {
    pub fn update(&mut self, raw: &RawGamepad) -> Option<HotkeyAction> {
        let mut action = None;

        if raw.menu && raw.start {
            let since = self.menu_start_since.get_or_insert_with(Instant::now);
            if since.elapsed().as_millis() >= 1500 {
                action = Some(HotkeyAction::Exit);
            }
        } else {
            self.menu_start_since = None;
        }

        if raw.menu {
            if raw.select && !self.prev_select {
                action = Some(HotkeyAction::ToggleBacklight);
            } else if raw.west && !self.prev_west {
                action = Some(HotkeyAction::ToggleLayout);
            } else if raw.r1 && !self.prev_r1 {
                action = Some(HotkeyAction::RumbleUp);
            } else if raw.l1 && !self.prev_l1 {
                action = Some(HotkeyAction::RumbleDown);
            }
        }

        self.prev_select = raw.select;
        self.prev_west = raw.west;
        self.prev_l1 = raw.l1;
        self.prev_r1 = raw.r1;
        action
    }
}

#[cfg(target_os = "linux")]
pub mod platform {
    use super::RawGamepad;
    use evdev::{AbsoluteAxisType, Device, InputEventKind, Key};
    use std::os::unix::io::AsRawFd;

    pub struct EvdevReader {
        device: Device,
        is_muos_keys: bool,
    }

    impl EvdevReader {
        pub fn open_auto() -> Result<Self, String> {
            for (_path, dev) in evdev::enumerate() {
                let has_keys = dev.supported_keys().map_or(false, |k| {
                    k.contains(Key::BTN_SOUTH) || k.contains(Key::BTN_EAST)
                });
                let (has_abs_xy, has_muos_axes, has_hat) =
                    dev.supported_absolute_axes().map_or((false, false, false), |a| {
                        (
                            a.contains(AbsoluteAxisType::ABS_X)
                                && a.contains(AbsoluteAxisType::ABS_Y),
                            a.contains(AbsoluteAxisType::ABS_Y)
                                && a.contains(AbsoluteAxisType::ABS_Z),
                            a.contains(AbsoluteAxisType::ABS_HAT0X)
                                && a.contains(AbsoluteAxisType::ABS_HAT0Y),
                        )
                    });
                if has_keys && (has_abs_xy || has_muos_axes || has_hat) {
                    let is_muos_keys =
                        dev.name() == Some("muOS-Keys") || (!has_abs_xy && has_muos_axes);
                    println!(
                        "[Input] Opened gamepad: {} (muos_keys={})",
                        dev.name().unwrap_or("unknown"),
                        is_muos_keys
                    );
                    set_nonblocking(&dev);
                    return Ok(Self {
                        device: dev,
                        is_muos_keys,
                    });
                }
            }
            Err("No suitable evdev gamepad found".to_string())
        }

        pub fn init_ranges(&self, raw: &mut RawGamepad) {
            if let Ok(abs_state) = self.device.get_abs_state() {
                let (lx_axis, ly_axis, rx_axis, ry_axis) = if self.is_muos_keys {
                    (
                        AbsoluteAxisType::ABS_Y,
                        AbsoluteAxisType::ABS_Z,
                        AbsoluteAxisType::ABS_RY,
                        AbsoluteAxisType::ABS_RZ,
                    )
                } else {
                    (
                        AbsoluteAxisType::ABS_X,
                        AbsoluteAxisType::ABS_Y,
                        AbsoluteAxisType::ABS_RX,
                        AbsoluteAxisType::ABS_RY,
                    )
                };
                if let Some(info) = abs_state.get(lx_axis.0 as usize) {
                    raw.lx_min = info.minimum;
                    raw.lx_max = info.maximum;
                }
                if let Some(info) = abs_state.get(ly_axis.0 as usize) {
                    raw.ly_min = info.minimum;
                    raw.ly_max = info.maximum;
                }
                if let Some(info) = abs_state.get(rx_axis.0 as usize) {
                    raw.rx_min = info.minimum;
                    raw.rx_max = info.maximum;
                }
                if let Some(info) = abs_state.get(ry_axis.0 as usize) {
                    raw.ry_min = info.minimum;
                    raw.ry_max = info.maximum;
                }
            }
        }

        pub fn poll(&mut self, raw: &mut RawGamepad) -> bool {
            let mut changed = false;
            match self.device.fetch_events() {
                Ok(events) => {
                    for ev in events {
                        changed = true;
                        match ev.kind() {
                            InputEventKind::Key(key) => {
                                let pressed = ev.value() != 0;
                                if self.is_muos_keys {
                                    match key {
                                        Key::BTN_SOUTH => raw.south = pressed,
                                        Key::BTN_EAST => raw.east = pressed,
                                        Key::BTN_C => raw.north = pressed,
                                        Key::BTN_NORTH => raw.west = pressed,
                                        Key::BTN_WEST => raw.l1 = pressed,
                                        Key::BTN_Z => raw.r1 = pressed,
                                        Key::BTN_TL => raw.select = pressed,
                                        Key::BTN_TR => raw.start = pressed,
                                        Key::BTN_TL2 | Key::KEY_GOTO => raw.menu = pressed,
                                        Key::BTN_TR2 => raw.l3 = pressed,
                                        Key::BTN_SELECT => raw.l2 = pressed,
                                        Key::BTN_START => raw.r2 = pressed,
                                        Key::BTN_MODE => raw.r3 = pressed,
                                        _ => {}
                                    }
                                } else {
                                    match key {
                                        Key::BTN_DPAD_UP => raw.dpad_up = pressed,
                                        Key::BTN_DPAD_DOWN => raw.dpad_down = pressed,
                                        Key::BTN_DPAD_LEFT => raw.dpad_left = pressed,
                                        Key::BTN_DPAD_RIGHT => raw.dpad_right = pressed,
                                        Key::BTN_SOUTH => raw.south = pressed,
                                        Key::BTN_EAST => raw.east = pressed,
                                        Key::BTN_WEST => raw.west = pressed,
                                        Key::BTN_NORTH => raw.north = pressed,
                                        Key::BTN_TL => raw.l1 = pressed,
                                        Key::BTN_TR => raw.r1 = pressed,
                                        Key::BTN_TL2 => raw.l2 = pressed,
                                        Key::BTN_TR2 => raw.r2 = pressed,
                                        Key::BTN_THUMBL => raw.l3 = pressed,
                                        Key::BTN_THUMBR => raw.r3 = pressed,
                                        Key::BTN_SELECT => raw.select = pressed,
                                        Key::BTN_START => raw.start = pressed,
                                        Key::BTN_MODE => raw.menu = pressed,
                                        _ => {}
                                    }
                                }
                            }
                            InputEventKind::AbsAxis(axis) => {
                                if self.is_muos_keys {
                                    match axis {
                                        AbsoluteAxisType::ABS_Y => raw.lx = ev.value(),
                                        AbsoluteAxisType::ABS_Z => raw.ly = ev.value(),
                                        AbsoluteAxisType::ABS_RY => raw.rx = ev.value(),
                                        AbsoluteAxisType::ABS_RZ => raw.ry = ev.value(),
                                        AbsoluteAxisType::ABS_HAT0X => {
                                            raw.dpad_left = ev.value() < 0;
                                            raw.dpad_right = ev.value() > 0;
                                        }
                                        AbsoluteAxisType::ABS_HAT0Y => {
                                            raw.dpad_up = ev.value() < 0;
                                            raw.dpad_down = ev.value() > 0;
                                        }
                                        _ => {}
                                    }
                                } else {
                                    match axis {
                                        AbsoluteAxisType::ABS_X => raw.lx = ev.value(),
                                        AbsoluteAxisType::ABS_Y => raw.ly = ev.value(),
                                        AbsoluteAxisType::ABS_RX | AbsoluteAxisType::ABS_Z => {
                                            raw.rx = ev.value()
                                        }
                                        AbsoluteAxisType::ABS_RY | AbsoluteAxisType::ABS_RZ => {
                                            raw.ry = ev.value()
                                        }
                                        AbsoluteAxisType::ABS_HAT0X => {
                                            raw.dpad_left = ev.value() < 0;
                                            raw.dpad_right = ev.value() > 0;
                                        }
                                        AbsoluteAxisType::ABS_HAT0Y => {
                                            raw.dpad_up = ev.value() < 0;
                                            raw.dpad_down = ev.value() > 0;
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => eprintln!("evdev read error: {e}"),
            }
            changed
        }
    }

    fn set_nonblocking(dev: &Device) {
        let fd = dev.as_raw_fd();
        unsafe {
            let flags = libc_fcntl(fd, 3, 0); // F_GETFL = 3
            if flags >= 0 {
                libc_fcntl(fd, 4, flags | 0o4000); // F_SETFL = 4, O_NONBLOCK = 04000
            }
        }
    }

    extern "C" {
        #[link_name = "fcntl"]
        fn libc_fcntl(fd: i32, cmd: i32, arg: i32) -> i32;
    }
}

#[cfg(not(target_os = "linux"))]
pub mod platform {
    use super::RawGamepad;

    pub struct EvdevReader;

    impl EvdevReader {
        pub fn open_auto() -> Result<Self, String> {
            Err("evdev is only supported on Linux (RG35XX H)".to_string())
        }

        pub fn init_ranges(&self, _raw: &mut RawGamepad) {}

        pub fn poll(&mut self, _raw: &mut RawGamepad) -> bool {
            false
        }
    }
}
