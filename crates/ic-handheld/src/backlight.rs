use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const MUOS_BRIGHT_SCRIPT: &str = "/opt/muos/script/device/bright.sh";

enum BacklightBackend {
    Sysfs {
        path: PathBuf,
        original: String,
    },
    MuosScript,
    None,
}

pub struct Backlight {
    backend: BacklightBackend,
    dimmed: bool,
}

impl Backlight {
    pub fn new() -> Self {
        let backend = if let Some(path) = find_backlight_path() {
            let original = fs::read_to_string(&path)
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "128".to_string());
            println!("[Backlight] Using sysfs {} (current={})", path.display(), original);
            BacklightBackend::Sysfs { path, original }
        } else if Path::new(MUOS_BRIGHT_SCRIPT).exists() {
            println!("[Backlight] Using muOS script: {MUOS_BRIGHT_SCRIPT}");
            BacklightBackend::MuosScript
        } else {
            println!("[Backlight] No backlight control found; running in no-op mode.");
            BacklightBackend::None
        };

        Self {
            backend,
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
        match &self.backend {
            BacklightBackend::Sysfs { path, .. } => {
                if fs::write(path, b"0").is_ok() {
                    self.dimmed = true;
                }
            }
            BacklightBackend::MuosScript => {
                if Command::new(MUOS_BRIGHT_SCRIPT).arg("0").status().is_ok() {
                    self.dimmed = true;
                }
            }
            BacklightBackend::None => {}
        }
    }

    pub fn restore(&mut self) {
        match &self.backend {
            BacklightBackend::Sysfs { path, original } => {
                let _ = fs::write(path, original.as_bytes());
                self.dimmed = false;
            }
            BacklightBackend::MuosScript => {
                let _ = Command::new(MUOS_BRIGHT_SCRIPT).arg("R").status();
                self.dimmed = false;
            }
            BacklightBackend::None => {}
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
