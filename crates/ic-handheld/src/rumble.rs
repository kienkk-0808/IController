use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const DEFAULT_MOTO_PATH: &str = "/sys/class/power_supply/axp2202-battery/moto";
const PWM_PERIOD: Duration = Duration::from_millis(25); // 40 Hz Software PWM
const WATCHDOG_TIMEOUT: Duration = Duration::from_millis(500);
const DEADBAND: u8 = 15;

struct RumbleState {
    large: u8,
    small: u8,
    last_update: Instant,
}

pub struct RumbleEngine {
    running: Arc<AtomicBool>,
    strength_pct: Arc<AtomicU8>,
    state: Arc<Mutex<RumbleState>>,
    moto_path: Option<PathBuf>,
    handle: Option<JoinHandle<()>>,
}

impl RumbleEngine {
    pub fn new(custom_path: Option<&str>) -> Self {
        let moto_path = find_moto_path(custom_path);
        if let Some(ref p) = moto_path {
            println!("[Rumble] Using sysfs node: {}", p.display());
            let _ = write_moto(p, false);
        } else {
            println!("[Rumble] No motor sysfs node found; running in no-op mode.");
        }

        let running = Arc::new(AtomicBool::new(true));
        let strength_pct = Arc::new(AtomicU8::new(100));
        let state = Arc::new(Mutex::new(RumbleState {
            large: 0,
            small: 0,
            last_update: Instant::now(),
        }));

        let handle = if let Some(path) = moto_path.clone() {
            let r = Arc::clone(&running);
            let s = Arc::clone(&strength_pct);
            let st = Arc::clone(&state);
            Some(thread::spawn(move || pwm_loop(r, s, st, path)))
        } else {
            None
        };

        Self {
            running,
            strength_pct,
            state,
            moto_path,
            handle,
        }
    }

    pub fn set_rumble(&self, large: u8, small: u8) {
        if let Ok(mut st) = self.state.lock() {
            st.large = large;
            st.small = small;
            st.last_update = Instant::now();
        }
    }

    pub fn stop(&self) {
        self.set_rumble(0, 0);
        if let Some(ref p) = self.moto_path {
            let _ = write_moto(p, false);
        }
    }

    pub fn strength_pct(&self) -> u8 {
        self.strength_pct.load(Ordering::Relaxed)
    }

    pub fn adjust_strength(&self, delta: i8) -> u8 {
        let cur = self.strength_pct.load(Ordering::Relaxed) as i16;
        let next = (cur + delta as i16).clamp(0, 100) as u8;
        self.strength_pct.store(next, Ordering::Relaxed);
        if next > 0 {
            self.pulse(160, 80);
        } else {
            self.stop();
        }
        next
    }

    pub fn pulse(&self, intensity: u8, duration_ms: u64) {
        self.set_rumble(intensity, intensity);
        let state = Arc::clone(&self.state);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(duration_ms));
            if let Ok(mut st) = state.lock() {
                if st.last_update.elapsed() >= Duration::from_millis(duration_ms.saturating_sub(5)) {
                    st.large = 0;
                    st.small = 0;
                }
            }
        });
    }
}

impl Drop for RumbleEngine {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        if let Some(ref p) = self.moto_path {
            let _ = write_moto(p, false);
        }
    }
}

fn find_moto_path(custom: Option<&str>) -> Option<PathBuf> {
    if let Some(c) = custom {
        let p = PathBuf::from(c);
        if p.exists() {
            return Some(p);
        }
    }
    let default = PathBuf::from(DEFAULT_MOTO_PATH);
    if default.exists() {
        return Some(default);
    }
    None
}

fn write_moto(path: &Path, on: bool) -> std::io::Result<()> {
    fs::write(path, if on { b"1" } else { b"0" })
}

fn pwm_loop(
    running: Arc<AtomicBool>,
    strength_pct: Arc<AtomicU8>,
    state: Arc<Mutex<RumbleState>>,
    path: PathBuf,
) {
    let mut motor_on = false;

    while running.load(Ordering::Relaxed) {
        let (large, small, expired) = {
            let st = state.lock().unwrap();
            (st.large, st.small, st.last_update.elapsed() > WATCHDOG_TIMEOUT)
        };

        let effective = if expired || (large == 0 && small == 0) {
            0u8
        } else {
            let mixed = (large as f32 * 0.75 + small as f32 * 0.45).min(255.0);
            let scale = strength_pct.load(Ordering::Relaxed) as f32 / 100.0;
            (mixed * scale) as u8
        };

        if effective < DEADBAND {
            if motor_on {
                let _ = write_moto(&path, false);
                motor_on = false;
            }
            thread::sleep(PWM_PERIOD);
            continue;
        }

        if effective >= 240 {
            if !motor_on {
                let _ = write_moto(&path, true);
                motor_on = true;
            }
            thread::sleep(PWM_PERIOD);
            continue;
        }

        let on_time = PWM_PERIOD.mul_f32(effective as f32 / 255.0);
        let off_time = PWM_PERIOD.saturating_sub(on_time);

        if !motor_on {
            let _ = write_moto(&path, true);
            motor_on = true;
        }
        thread::sleep(on_time);

        if off_time >= Duration::from_millis(2) {
            let _ = write_moto(&path, false);
            motor_on = false;
            thread::sleep(off_time);
        }
    }

    let _ = write_moto(&path, false);
}
