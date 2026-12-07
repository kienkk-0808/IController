use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::io::AsRawFd;

use crate::input::FaceLayout;

const FB_WIDTH: usize = 640;
const FB_HEIGHT: usize = 480;

// Colors in BGRA (B, G, R, A) for 32bpp fb0 (rgba 8/16,8/8,8/0,8/24)
const COL_BG: u32 = 0xFF11_151C;
const COL_CARD: u32 = 0xFF1B_222E;
const COL_BORDER: u32 = 0xFF2E_3A4E;
const COL_HEADER: u32 = 0xFF1E_293B;
const COL_ACCENT: u32 = 0xFF38_BDF8;
const COL_GREEN: u32 = 0xFF22_C55E;
const COL_YELLOW: u32 = 0xFFFA_CC15;
const COL_TEXT: u32 = 0xFFF1_F5F9;
const COL_MUTED: u32 = 0xFF94_A3B8;

#[derive(Clone, PartialEq, Eq)]
pub enum ConnectionUiState {
    Searching,
    Connecting {
        host_name: String,
        host_ip: String,
    },
    Connected {
        host_name: String,
        host_ip: String,
        player_num: Option<u8>,
    },
}

#[derive(Clone, PartialEq, Eq)]
pub struct UiSnapshot {
    pub state: ConnectionUiState,
    pub local_ip: String,
    pub battery_pct: u8,
    pub layout: FaceLayout,
    pub rumble_pct: u8,
    pub screen_on: bool,
    pub auto_dim_secs_left: Option<u64>,
}

pub struct FramebufferUi {
    #[cfg(target_os = "linux")]
    fb: Option<File>,
    #[cfg(target_os = "linux")]
    yres_virtual: usize,
    #[cfg(target_os = "linux")]
    stride_px: usize,
    buf: Vec<u32>,
    last_snapshot: Option<UiSnapshot>,
}

impl FramebufferUi {
    pub fn new() -> Self {
        #[cfg(target_os = "linux")]
        let (fb, yres_virtual, stride_px) = open_fb();

        Self {
            #[cfg(target_os = "linux")]
            fb,
            #[cfg(target_os = "linux")]
            yres_virtual,
            #[cfg(target_os = "linux")]
            stride_px,
            buf: vec![COL_BG; FB_WIDTH * FB_HEIGHT],
            last_snapshot: None,
        }
    }

    pub fn render_if_changed(&mut self, snap: &UiSnapshot) {
        if self.last_snapshot.as_ref() == Some(snap) {
            return;
        }
        self.last_snapshot = Some(snap.clone());
        self.draw(snap);
        self.flush();
    }

    fn draw(&mut self, snap: &UiSnapshot) {
        self.fill_rect(0, 0, FB_WIDTH, FB_HEIGHT, COL_BG);

        // Header bar
        self.fill_rect(0, 0, FB_WIDTH, 52, COL_HEADER);
        self.fill_rect(0, 52, FB_WIDTH, 2, COL_ACCENT);
        self.draw_text(16, 18, "IController", 2, COL_ACCENT);
        let ip_str = format!("IP: {}", snap.local_ip);
        self.draw_text_12(208, 21, &ip_str, COL_TEXT);

        let bat_str = if snap.battery_pct <= 100 {
            format!("BAT {}%", snap.battery_pct)
        } else {
            "BAT --%".to_string()
        };
        let bat_col = if snap.battery_pct <= 20 {
            COL_YELLOW
        } else {
            COL_GREEN
        };
        self.draw_text_12(FB_WIDTH - 20 - bat_str.len() * 12, 21, &bat_str, bat_col);

        // Status Card
        self.draw_card(24, 72, FB_WIDTH - 48, 146);
        match &snap.state {
            ConnectionUiState::Searching => {
                self.fill_rect(42, 95, 12, 12, COL_YELLOW);
                self.draw_text(64, 93, "SEARCHING FOR PC...", 2, COL_YELLOW);
                self.draw_text_12(
                    42,
                    136,
                    "Open ic-pc.exe on Windows (same LAN)",
                    COL_TEXT,
                );
                self.draw_text_12(42, 166, "UDP Discovery Port: 45890", COL_MUTED);
            }
            ConnectionUiState::Connecting { host_name, host_ip } => {
                self.fill_rect(42, 95, 12, 12, COL_ACCENT);
                self.draw_text(64, 93, "CONNECTING...", 2, COL_ACCENT);
                self.draw_text_12(42, 136, &format!("Host: {host_name}"), COL_TEXT);
                self.draw_text_12(42, 166, &format!("IP:   {host_ip}"), COL_MUTED);
            }
            ConnectionUiState::Connected {
                host_name,
                host_ip,
                player_num,
            } => {
                self.fill_rect(42, 95, 12, 12, COL_GREEN);
                self.draw_text(64, 93, "CONNECTED", 2, COL_GREEN);
                let player_str = match player_num {
                    Some(p) => format!("Player {p}"),
                    None => "Waiting...".to_string(),
                };
                self.draw_text(
                    FB_WIDTH - 42 - player_str.len() * 16,
                    93,
                    &player_str,
                    2,
                    COL_ACCENT,
                );
                self.draw_text_12(42, 136, &format!("PC: {host_name}"), COL_TEXT);
                self.draw_text_12(42, 166, &format!("IP: {host_ip}:45891"), COL_MUTED);
            }
        }

        // Settings Card
        self.draw_card(24, 234, FB_WIDTH - 48, 86);
        let layout_str = match snap.layout {
            FaceLayout::Xbox => "Layout: Xbox (A/B)",
            FaceLayout::Nintendo => "Layout: Nintendo",
        };
        self.draw_text_12(42, 252, layout_str, COL_TEXT);

        let rumble_str = format!("Rumble: {}%", snap.rumble_pct);
        self.draw_text_12(380, 252, &rumble_str, COL_TEXT);

        let screen_str = if !snap.screen_on {
            "Screen: OFF (Menu+Select to wake)".to_string()
        } else if let Some(secs) = snap.auto_dim_secs_left {
            format!("Screen: ON (auto-dim in {secs}s)")
        } else {
            "Screen: ON".to_string()
        };
        self.draw_text_12(42, 284, &screen_str, COL_MUTED);

        // Hotkeys Card
        self.draw_card(24, 336, FB_WIDTH - 48, 122);
        self.draw_text_12(42, 352, "HOTKEYS", COL_ACCENT);
        self.draw_text_12(42, 378, "Hold Menu+Start (1.5s) : Exit", COL_TEXT);
        self.draw_text_12(42, 404, "Menu+Select : Screen | Menu+Y : Layout", COL_MUTED);
        self.draw_text_12(42, 430, "Menu+L1 / R1 : Rumble - / +", COL_MUTED);
    }

    fn draw_card(&mut self, x: usize, y: usize, w: usize, h: usize) {
        self.fill_rect(x, y, w, h, COL_BORDER);
        if w > 4 && h > 4 {
            self.fill_rect(x + 2, y + 2, w - 4, h - 4, COL_CARD);
        }
    }

    fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        let x_end = (x + w).min(FB_WIDTH);
        let y_end = (y + h).min(FB_HEIGHT);
        for py in y..y_end {
            let row = py * FB_WIDTH;
            for px in x..x_end {
                self.buf[row + px] = color;
            }
        }
    }

    fn draw_text_12(&mut self, x: usize, y: usize, text: &str, color: u32) {
        let mut cx = x;
        for ch in text.chars() {
            if cx + 12 > FB_WIDTH {
                break;
            }
            let glyph = glyph_8x8(ch);
            for (row_idx, &bits) in glyph.iter().enumerate() {
                let y0 = y + (row_idx * 12) / 8;
                let y1 = y + ((row_idx + 1) * 12) / 8;
                for col_idx in 0..8 {
                    if (bits >> (7 - col_idx)) & 1 != 0 {
                        let x0 = cx + (col_idx * 12) / 8;
                        let x1 = cx + ((col_idx + 1) * 12) / 8;
                        self.fill_rect(x0, y0, (x1 - x0).max(1), (y1 - y0).max(1), color);
                    }
                }
            }
            cx += 12;
        }
    }

    fn draw_text(&mut self, x: usize, y: usize, text: &str, scale: usize, color: u32) {
        let mut cx = x;
        for ch in text.chars() {
            if cx + 8 * scale > FB_WIDTH {
                break;
            }
            let glyph = glyph_8x8(ch);
            for (row_idx, &bits) in glyph.iter().enumerate() {
                for col_idx in 0..8 {
                    if (bits >> (7 - col_idx)) & 1 != 0 {
                        self.fill_rect(
                            cx + col_idx * scale,
                            y + row_idx * scale,
                            scale,
                            scale,
                            color,
                        );
                    }
                }
            }
            cx += 8 * scale;
        }
    }

    fn flush(&mut self) {
        #[cfg(target_os = "linux")]
        if let Some(ref mut file) = self.fb {
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    self.buf.as_ptr() as *const u8,
                    self.buf.len() * std::mem::size_of::<u32>(),
                )
            };
            // Write to primary page (y=0) and second page (y=480) if double-buffered,
            // so the UI is visible regardless of which page muxfrontend left active.
            let pages = if self.yres_virtual >= FB_HEIGHT * 2 {
                2
            } else {
                1
            };
            for page in 0..pages {
                let offset = (page * FB_HEIGHT * self.stride_px * 4) as u64;
                if file.seek(SeekFrom::Start(offset)).is_ok() {
                    let _ = file.write_all(bytes);
                }
            }
            let _ = file.flush();
        }
    }
}

#[cfg(target_os = "linux")]
fn open_fb() -> (Option<File>, usize, usize) {
    let Ok(file) = OpenOptions::new().read(true).write(true).open("/dev/fb0") else {
        return (None, FB_HEIGHT, FB_WIDTH);
    };
    let mut vinfo = [0u32; 40];
    let rc = unsafe { libc_ioctl(file.as_raw_fd(), 0x4600, vinfo.as_mut_ptr()) };
    let yres_virtual = if rc == 0 && vinfo[3] as usize >= FB_HEIGHT {
        vinfo[3] as usize
    } else {
        FB_HEIGHT
    };
    let stride_px = if rc == 0 && vinfo[2] as usize >= FB_WIDTH {
        vinfo[2] as usize
    } else {
        FB_WIDTH
    };
    (Some(file), yres_virtual, stride_px)
}

#[cfg(target_os = "linux")]
extern "C" {
    #[link_name = "ioctl"]
    fn libc_ioctl(fd: i32, request: u64, arg: *mut u32) -> i32;
}

/// Compact 8x8 bitmap font (MSB = leftmost pixel) for ASCII 0x20..=0x7E.
fn glyph_8x8(ch: char) -> [u8; 8] {
    match ch {
        ' ' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        '!' => [0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x18, 0x00],
        '%' => [0x62, 0x64, 0x08, 0x10, 0x26, 0x46, 0x00, 0x00],
        '(' => [0x0C, 0x18, 0x30, 0x30, 0x30, 0x18, 0x0C, 0x00],
        ')' => [0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x18, 0x30, 0x00],
        '+' => [0x00, 0x18, 0x18, 0x7E, 0x18, 0x18, 0x00, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00],
        '/' => [0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x00, 0x00],
        ':' => [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00],
        '|' => [0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x00],
        '0' => [0x3C, 0x66, 0x6E, 0x76, 0x66, 0x66, 0x3C, 0x00],
        '1' => [0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x7E, 0x00],
        '2' => [0x3C, 0x66, 0x06, 0x1C, 0x30, 0x60, 0x7E, 0x00],
        '3' => [0x3C, 0x66, 0x06, 0x1C, 0x06, 0x66, 0x3C, 0x00],
        '4' => [0x0C, 0x1C, 0x3C, 0x6C, 0x7E, 0x0C, 0x0C, 0x00],
        '5' => [0x7E, 0x60, 0x7C, 0x06, 0x06, 0x66, 0x3C, 0x00],
        '6' => [0x1C, 0x30, 0x60, 0x7C, 0x66, 0x66, 0x3C, 0x00],
        '7' => [0x7E, 0x66, 0x0C, 0x18, 0x18, 0x18, 0x18, 0x00],
        '8' => [0x3C, 0x66, 0x66, 0x3C, 0x66, 0x66, 0x3C, 0x00],
        '9' => [0x3C, 0x66, 0x66, 0x3E, 0x06, 0x0C, 0x38, 0x00],
        'A' => [0x18, 0x3C, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x00],
        'B' => [0x7C, 0x66, 0x66, 0x7C, 0x66, 0x66, 0x7C, 0x00],
        'C' => [0x3C, 0x66, 0x60, 0x60, 0x60, 0x66, 0x3C, 0x00],
        'D' => [0x78, 0x6C, 0x66, 0x66, 0x66, 0x6C, 0x78, 0x00],
        'E' => [0x7E, 0x60, 0x60, 0x78, 0x60, 0x60, 0x7E, 0x00],
        'F' => [0x7E, 0x60, 0x60, 0x78, 0x60, 0x60, 0x60, 0x00],
        'G' => [0x3C, 0x66, 0x60, 0x6E, 0x66, 0x66, 0x3E, 0x00],
        'H' => [0x66, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x66, 0x00],
        'I' => [0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00],
        'J' => [0x1E, 0x0C, 0x0C, 0x0C, 0x6C, 0x6C, 0x38, 0x00],
        'K' => [0x66, 0x6C, 0x78, 0x70, 0x78, 0x6C, 0x66, 0x00],
        'L' => [0x60, 0x60, 0x60, 0x60, 0x60, 0x60, 0x7E, 0x00],
        'M' => [0x63, 0x77, 0x7F, 0x6B, 0x63, 0x63, 0x63, 0x00],
        'N' => [0x66, 0x76, 0x7E, 0x7E, 0x6E, 0x66, 0x66, 0x00],
        'O' => [0x3C, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00],
        'P' => [0x7C, 0x66, 0x66, 0x7C, 0x60, 0x60, 0x60, 0x00],
        'Q' => [0x3C, 0x66, 0x66, 0x66, 0x6A, 0x6C, 0x36, 0x00],
        'R' => [0x7C, 0x66, 0x66, 0x7C, 0x6C, 0x66, 0x66, 0x00],
        'S' => [0x3C, 0x66, 0x60, 0x3C, 0x06, 0x66, 0x3C, 0x00],
        'T' => [0x7E, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        'U' => [0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00],
        'V' => [0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x18, 0x00],
        'W' => [0x63, 0x63, 0x63, 0x6B, 0x7F, 0x77, 0x63, 0x00],
        'X' => [0x66, 0x66, 0x3C, 0x18, 0x3C, 0x66, 0x66, 0x00],
        'Y' => [0x66, 0x66, 0x66, 0x3C, 0x18, 0x18, 0x18, 0x00],
        'Z' => [0x7E, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x7E, 0x00],
        'a' => [0x00, 0x00, 0x3C, 0x06, 0x3E, 0x66, 0x3E, 0x00],
        'b' => [0x60, 0x60, 0x7C, 0x66, 0x66, 0x66, 0x7C, 0x00],
        'c' => [0x00, 0x00, 0x3C, 0x66, 0x60, 0x66, 0x3C, 0x00],
        'd' => [0x06, 0x06, 0x3E, 0x66, 0x66, 0x66, 0x3E, 0x00],
        'e' => [0x00, 0x00, 0x3C, 0x66, 0x7E, 0x60, 0x3C, 0x00],
        'f' => [0x1C, 0x30, 0x78, 0x30, 0x30, 0x30, 0x30, 0x00],
        'g' => [0x00, 0x00, 0x3E, 0x66, 0x66, 0x3E, 0x06, 0x3C],
        'h' => [0x60, 0x60, 0x7C, 0x66, 0x66, 0x66, 0x66, 0x00],
        'i' => [0x18, 0x00, 0x38, 0x18, 0x18, 0x18, 0x3C, 0x00],
        'j' => [0x0C, 0x00, 0x1C, 0x0C, 0x0C, 0x6C, 0x38, 0x00],
        'k' => [0x60, 0x60, 0x66, 0x6C, 0x78, 0x6C, 0x66, 0x00],
        'l' => [0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00],
        'm' => [0x00, 0x00, 0x76, 0x7F, 0x6B, 0x63, 0x63, 0x00],
        'n' => [0x00, 0x00, 0x7C, 0x66, 0x66, 0x66, 0x66, 0x00],
        'o' => [0x00, 0x00, 0x3C, 0x66, 0x66, 0x66, 0x3C, 0x00],
        'p' => [0x00, 0x00, 0x7C, 0x66, 0x66, 0x7C, 0x60, 0x60],
        'q' => [0x00, 0x00, 0x3E, 0x66, 0x66, 0x3E, 0x06, 0x06],
        'r' => [0x00, 0x00, 0x6C, 0x76, 0x60, 0x60, 0x60, 0x00],
        's' => [0x00, 0x00, 0x3E, 0x60, 0x3C, 0x06, 0x7C, 0x00],
        't' => [0x30, 0x30, 0x7C, 0x30, 0x30, 0x34, 0x18, 0x00],
        'u' => [0x00, 0x00, 0x66, 0x66, 0x66, 0x66, 0x3E, 0x00],
        'v' => [0x00, 0x00, 0x66, 0x66, 0x66, 0x3C, 0x18, 0x00],
        'w' => [0x00, 0x00, 0x63, 0x63, 0x6B, 0x7F, 0x36, 0x00],
        'x' => [0x00, 0x00, 0x66, 0x3C, 0x18, 0x3C, 0x66, 0x00],
        'y' => [0x00, 0x00, 0x66, 0x66, 0x66, 0x3E, 0x06, 0x3C],
        'z' => [0x00, 0x00, 0x7E, 0x0C, 0x18, 0x30, 0x7E, 0x00],
        _ => [0x00, 0x3C, 0x42, 0x5A, 0x5A, 0x42, 0x3C, 0x00],
    }
}
