use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellConfig {
    #[serde(default)]
    pub bridge_url: String,
    #[serde(default)]
    pub lan_url: String,
    #[serde(default)]
    pub remote_key: String,
    #[serde(default)]
    pub notebook_session_id: String,
    #[serde(default)]
    pub builder_session_id: String,
    #[serde(default)]
    pub art_session_id: String,
    #[serde(default = "default_true")]
    pub ruled_paper: bool,
    #[serde(default = "default_brush")]
    pub art_brush: usize,
    #[serde(default = "default_remote_port")]
    pub remote_port: u16,
    #[serde(default)]
    pub air_gap: bool,
}

fn default_true() -> bool {
    true
}
fn default_brush() -> usize {
    1
}
fn default_remote_port() -> u16 {
    8799
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            bridge_url: String::new(),
            lan_url: String::new(),
            remote_key: String::new(),
            notebook_session_id: String::new(),
            builder_session_id: String::new(),
            art_session_id: String::new(),
            ruled_paper: true,
            art_brush: 1,
            remote_port: 8799,
            air_gap: false,
        }
    }
}

impl ShellConfig {
    pub fn load_or_import(path: &Path) -> Self {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(cfg) = serde_json::from_str::<ShellConfig>(&raw) {
                return cfg;
            }
        }
        let mut cfg = Self::default();
        let koreader_settings = PathBuf::from("/mnt/us/koreader/settings.reader.lua");
        if let Ok(lua) = fs::read_to_string(&koreader_settings) {
            if let Some(nb_block) = extract_lua_block(&lua, "[\"notebook\"]") {
                if let Some(v) = extract_lua_str(nb_block, "[\"base\"]") {
                    cfg.bridge_url = v;
                }
                if let Some(v) = extract_lua_str(nb_block, "[\"lan_base\"]") {
                    cfg.lan_url = v;
                }
                if let Some(v) = extract_lua_str(nb_block, "[\"key\"]") {
                    cfg.remote_key = v;
                }
            }
        }
        let _ = cfg.save(path);
        cfg
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let raw = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, raw).map_err(|e| e.to_string())
    }
}

fn extract_lua_block<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let idx = src.find(key)?;
    let rest = &src[idx..];
    let open = rest.find('{')?;
    let body = &rest[open..];
    let mut depth = 0i32;
    for (i, ch) in body.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&body[..=i]);
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_lua_str(block: &str, key: &str) -> Option<String> {
    let idx = block.find(key)?;
    let rest = &block[idx + key.len()..];
    let eq = rest.find('=')?;
    let after = rest[eq + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let inner = &after[1..];
    let end = inner.find('"')?;
    Some(inner[..end].to_string())
}

pub fn read_battery_percent() -> Option<u8> {
    for path in &[
        "/sys/class/power_supply/bd71827_bat/capacity",
        "/sys/class/power_supply/max77796-battery/capacity",
        "/sys/class/power_supply/battery/capacity",
        "/sys/class/power_supply/BAT0/capacity",
    ] {
        if let Ok(s) = fs::read_to_string(path) {
            if let Ok(v) = s.trim().parse::<u8>() {
                return Some(v.min(100));
            }
        }
    }
    None
}

pub fn read_clock_hhmm() -> String {
    #[allow(deprecated)]
    unsafe {
        let mut t: libc::time_t = 0;
        libc::time(&mut t);
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}

// ---- Kindle Scribe Frontlight (fp9966-bl0 cool + fp9966-bl1 warm, 0..2047) -

const BL_COOL: &str = "/sys/class/backlight/fp9966-bl0/brightness";
const BL_WARM: &str = "/sys/class/backlight/fp9966-bl1/brightness";
const BL_MAX: i32 = 2047;

pub fn read_frontlight() -> (i32, i32) {
    let c = fs::read_to_string(BL_COOL)
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .unwrap_or(0);
    let w = fs::read_to_string(BL_WARM)
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .unwrap_or(0);
    (c.clamp(0, BL_MAX), w.clamp(0, BL_MAX))
}

pub fn write_frontlight(cool: i32, warm: i32) {
    let _ = fs::write(BL_COOL, format!("{}\n", cool.clamp(0, BL_MAX)));
    let _ = fs::write(BL_WARM, format!("{}\n", warm.clamp(0, BL_MAX)));
}

pub fn frontlight_percent() -> u8 {
    let (c, w) = read_frontlight();
    (((c.max(w) as f32 / BL_MAX as f32) * 100.0).round() as u8).min(100)
}

pub fn adjust_frontlight(delta_pct: i32) {
    let (c, w) = read_frontlight();
    let step = (BL_MAX * delta_pct) / 100;
    let next_c = (c + step).clamp(0, BL_MAX);
    let next_w = (w + step).clamp(0, BL_MAX);
    write_frontlight(next_c, next_w);
}

pub fn read_wifi_radio() -> Option<bool> {
    let out = Command::new("lipc-get-prop")
        .args(["com.lab126.cmd", "wirelessEnable"])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    match s.as_str() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

pub fn set_wifi_radio(enabled: bool) {
    let val = if enabled { "1" } else { "0" };
    let _ = Command::new("lipc-set-prop")
        .args(["com.lab126.cmd", "wirelessEnable", val])
        .status();
}
