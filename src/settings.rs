//! Player settings and progress, stored as JSON in the user's config folder.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const RESOLUTIONS: [(&str, u32); 5] = [
    ("Native (window size)", 0),
    ("1280 × 720 (HD)", 720),
    ("1920 × 1080 (Full HD)", 1080),
    ("2560 × 1440 (QHD)", 1440),
    ("3840 × 2160 (4K UHD)", 2160),
];
pub const DISPLAY_MODES: [&str; 3] = ["Windowed", "Borderless fullscreen", "Exclusive fullscreen"];
pub const PROCESSORS: [&str; 4] = [
    "Automatic",
    "GPU: high performance",
    "GPU: power saving",
    "CPU (software rendering)",
];
pub const PRESETS: [&str; 5] = ["Low", "Medium", "High", "Ultra", "Custom"];
pub const SHADOWS: [&str; 4] = ["Off", "Low (1024)", "High (2048)", "Ultra (4096)"];
pub const MSAA: [&str; 3] = ["Off", "2× MSAA", "4× MSAA"];
pub const LEVELS4: [&str; 4] = ["Off", "Low", "Medium", "High"];

#[derive(Resource, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub display: usize,
    pub resolution: usize,
    pub processor: usize,
    pub preset: usize,
    pub shadows: usize,
    pub msaa: usize,
    pub bloom: bool,
    pub detail: usize,
    pub particles: usize,
    pub vsync: bool,
    pub show_fps: bool,
    pub volume: u32,
    pub unlock_all: bool,
    pub cpu_pending: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let mut s = Settings {
            display: 0,
            resolution: 0,
            processor: 0,
            preset: 2,
            shadows: 0,
            msaa: 0,
            bloom: false,
            detail: 0,
            particles: 0,
            vsync: true,
            show_fps: false,
            volume: 7,
            unlock_all: false,
            cpu_pending: false,
        };
        s.apply_preset(2);
        if cfg!(target_arch = "wasm32") {
            // Phones and browsers: lighter defaults.
            s.apply_preset(1);
            s.resolution = 1;
        }
        s
    }
}

impl Settings {
    pub fn apply_preset(&mut self, p: usize) {
        self.preset = p;
        let (sh, aa, bl, de, pa) = match p {
            0 => (0, 0, false, 0, 1),
            1 => (1, 1, false, 1, 2),
            2 => (2, 2, true, 2, 3),
            3 => (3, 2, true, 3, 3),
            _ => return,
        };
        self.shadows = sh;
        self.msaa = aa;
        self.bloom = bl;
        self.detail = de;
        self.particles = pa;
    }

    pub fn sanitize(&mut self) {
        self.display = self.display.min(DISPLAY_MODES.len() - 1);
        self.resolution = self.resolution.min(RESOLUTIONS.len() - 1);
        self.processor = self.processor.min(PROCESSORS.len() - 1);
        self.preset = self.preset.min(PRESETS.len() - 1);
        self.shadows = self.shadows.min(SHADOWS.len() - 1);
        self.msaa = self.msaa.min(MSAA.len() - 1);
        self.detail = self.detail.min(LEVELS4.len() - 1);
        self.particles = self.particles.min(LEVELS4.len() - 1);
        self.volume = self.volume.min(10);
    }

    pub fn load() -> Settings {
        let mut s: Settings = read_json(&path("settings.json")).unwrap_or_default();
        s.sanitize();
        s
    }

    pub fn save(&self) {
        write_json(&path("settings.json"), self);
    }
}

#[derive(Resource, Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Progress {
    /// Best number saved per level, as [world][level].
    pub best: Vec<Vec<Option<u32>>>,
    /// Whether each level was completed, as [world][level].
    pub done: Vec<Vec<bool>>,
}

impl Progress {
    pub fn load() -> Progress {
        let mut p: Progress = read_json(&path("progress.json")).unwrap_or_default();
        p.best.resize(3, vec![]);
        p.done.resize(3, vec![]);
        for w in 0..3 {
            p.best[w].resize(10, None);
            p.done[w].resize(10, false);
        }
        p
    }
    pub fn save(&self) {
        write_json(&path("progress.json"), self);
    }
    pub fn record(&mut self, w: usize, i: usize, saved: u32, success: bool) {
        let b = &mut self.best[w][i];
        *b = Some(b.unwrap_or(0).max(saved));
        if success {
            self.done[w][i] = true;
        }
        self.save();
    }
    pub fn unlocked(&self, s: &Settings, w: usize, i: usize) -> bool {
        if s.unlock_all {
            return true;
        }
        if i == 0 {
            return w == 0 || self.done[w - 1][9];
        }
        self.done[w][i - 1]
    }
    pub fn completed_in(&self, w: usize) -> usize {
        self.done[w].iter().filter(|d| **d).count()
    }
}

fn dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("zemmings")
}

fn path(name: &str) -> PathBuf {
    dir().join(name)
}

#[cfg(not(target_arch = "wasm32"))]
fn read_json<T: for<'a> Deserialize<'a>>(p: &PathBuf) -> Option<T> {
    let text = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(not(target_arch = "wasm32"))]
fn write_json<T: Serialize>(p: &PathBuf, v: &T) {
    let _ = std::fs::create_dir_all(dir());
    if let Ok(text) = serde_json::to_string_pretty(v) {
        let _ = std::fs::write(p, text);
    }
}

// In the browser, settings and progress live in localStorage.
#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

#[cfg(target_arch = "wasm32")]
fn key(p: &PathBuf) -> String {
    format!(
        "zemmings/{}",
        p.file_name().and_then(|f| f.to_str()).unwrap_or("data")
    )
}

#[cfg(target_arch = "wasm32")]
fn read_json<T: for<'a> Deserialize<'a>>(p: &PathBuf) -> Option<T> {
    let text = storage()?.get_item(&key(p)).ok()??;
    serde_json::from_str(&text).ok()
}

#[cfg(target_arch = "wasm32")]
fn write_json<T: Serialize>(p: &PathBuf, v: &T) {
    if let (Some(st), Ok(text)) = (storage(), serde_json::to_string(v)) {
        let _ = st.set_item(&key(p), &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_clamps_out_of_range_settings() {
        let raw = r#"{
            "display": 999,
            "resolution": 999,
            "processor": 999,
            "preset": 999,
            "shadows": 999,
            "msaa": 999,
            "detail": 999,
            "particles": 999,
            "volume": 999
        }"#;
        let mut s: Settings = serde_json::from_str(raw).expect("valid json");
        s.sanitize();
        assert_eq!(s.display, DISPLAY_MODES.len() - 1);
        assert_eq!(s.resolution, RESOLUTIONS.len() - 1);
        assert_eq!(s.processor, PROCESSORS.len() - 1);
        assert_eq!(s.preset, PRESETS.len() - 1);
        assert_eq!(s.shadows, SHADOWS.len() - 1);
        assert_eq!(s.msaa, MSAA.len() - 1);
        assert_eq!(s.detail, LEVELS4.len() - 1);
        assert_eq!(s.particles, LEVELS4.len() - 1);
        assert_eq!(s.volume, 10);
    }
}
