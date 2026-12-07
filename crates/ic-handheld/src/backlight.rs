use std::fs;
use std::path::PathBuf;

pub struct Backlight {
    brightness_path: Option<PathBuf>,
    original_brightness: Option<String>,
    dimmed: bool,
}

impl Backlight {
    pub fn new() -> Self {
        let brightness_path = find_backlight_path();
        let original_brightness = brightness_path
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .map(|s| s.trim().to_string());

        if let Some(ref p) = brightness_path {
            println!(
                "[Backlight] Found {} (current={:?})",
                p.display(),
                original_brightness
            );
        }

        Self {
            brightness_path,
            original_brightness,
            dimmed: false,
        }
    }

    pub fn is_dimmed(&self) -> bool {
        self.dimmed
    }

    pub fn toggle(&mut self) {
        if self.dimmed {
            self.restore();
        } else {
            self.dim();
        }
    }

    pub fn dim(&mut self) {
        if let Some(ref p) = self.brightness_path {
            if fs::write(p, b"0").is_ok() {
                self.dimmed = true;
            }
        }
    }

    pub fn restore(&mut self) {
        if let (Some(ref p), Some(ref orig)) = (&self.brightness_path, &self.original_brightness) {
            let _ = fs::write(p, orig.as_bytes());
            self.dimmed = false;
        }
    }
}

impl Drop for Backlight {
    fn drop(&mut self) {
        self.restore();
    }
}

fn find_backlight_path() -> Option<PathBuf> {
    let entries = fs::read_dir("/sys/class/backlight").ok()?;
    for entry in entries.flatten() {
        let p = entry.path().join("brightness");
        if p.exists() {
            return Some(p);
        }
    }
    None
}

pub fn read_battery_pct() -> u8 {
    let paths = [
        "/sys/class/power_supply/axp2202-battery/capacity",
        "/sys/class/power_supply/battery/capacity",
    ];
    for path in paths {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(pct) = raw.trim().parse::<u8>() {
                return pct.min(100);
            }
        }
    }
    255
}
