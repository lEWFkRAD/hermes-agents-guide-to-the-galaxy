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
    #[serde(default = "default_host")]
    pub active_host: String,
    #[serde(default)]
    pub onyx_bridge_url: String,
    #[serde(default)]
    pub onyx_remote_key: String,
    #[serde(default)]
    pub notebook_session_id: String,
    #[serde(default)]
    pub builder_session_id: String,
    #[serde(default)]
    pub art_session_id: String,
    #[serde(default)]
    pub onyx_notebook_session_id: String,
    #[serde(default)]
    pub onyx_builder_session_id: String,
    #[serde(default)]
    pub onyx_art_session_id: String,
    #[serde(default)]
    pub modesty_notebook_session_id: String,
    #[serde(default)]
    pub modesty_builder_session_id: String,
    #[serde(default)]
    pub modesty_art_session_id: String,
    #[serde(default = "default_true")]
    pub ruled_paper: bool,
    #[serde(default = "default_brush")]
    pub art_brush: usize,
    #[serde(default = "default_remote_port")]
    pub remote_port: u16,
    #[serde(default)]
    pub air_gap: bool,
    #[serde(default)]
    pub pin_code: String,
    #[serde(default)]
    pub active_host_label: String,
}

fn default_host() -> String {
    "shatner".to_string()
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
            active_host: default_host(),
            onyx_bridge_url: String::new(),
            onyx_remote_key: String::new(),
            notebook_session_id: String::new(),
            builder_session_id: String::new(),
            art_session_id: String::new(),
            onyx_notebook_session_id: String::new(),
            onyx_builder_session_id: String::new(),
            onyx_art_session_id: String::new(),
            modesty_notebook_session_id: String::new(),
            modesty_builder_session_id: String::new(),
            modesty_art_session_id: String::new(),
            ruled_paper: true,
            art_brush: 1,
            remote_port: 8799,
            air_gap: false,
            pin_code: String::new(),
            active_host_label: String::new(),
        }
    }
}

impl ShellConfig {
    pub fn is_onyx(&self) -> bool {
        self.active_host.eq_ignore_ascii_case("onyx")
    }

    pub fn is_modesty(&self) -> bool {
        self.active_host.eq_ignore_ascii_case("modesty")
    }

    pub fn uses_onyx_bridge(&self) -> bool {
        self.is_onyx() || self.is_modesty()
    }

    pub fn active_host_label(&self) -> String {
        if !self.active_host_label.trim().is_empty() {
            return self.active_host_label.trim().to_string();
        }
        match self.active_host.to_ascii_lowercase().as_str() {
            "shatner" | "" => "Shatner".to_string(),
            "onyx" => "Onyx Linux".to_string(),
            "modesty" => "Modesty".to_string(),
            "onyx-coding" => "Onyx Coding".to_string(),
            "jude" => "Jude".to_string(),
            "mini" | "mac-mini" => "Mac Mini".to_string(),
            "jeff" | "jeffb" => "Jeff Desktop".to_string(),
            "omarchy" => "Omarchy".to_string(),
            "charles" | "leonard" => "Charles / Leonard".to_string(),
            "chris" => "Chris PC".to_string(),
            "susan" => "Susan Work".to_string(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str()),
                    None => "Shatner".to_string(),
                }
            }
        }
    }

    pub fn active_agent_header(&self) -> Option<&str> {
        let h = self.active_host.trim();
        if h.is_empty() || h.eq_ignore_ascii_case("shatner") {
            return None;
        }
        if h.eq_ignore_ascii_case("onyx") && !self.onyx_bridge_url.trim().is_empty() {
            return None;
        }
        Some(h)
    }

    pub fn effective_primary_url(&self) -> &str {
        if self.uses_onyx_bridge() && !self.onyx_bridge_url.trim().is_empty() {
            &self.onyx_bridge_url
        } else if !self.bridge_url.trim().is_empty() {
            &self.bridge_url
        } else {
            &self.onyx_bridge_url
        }
    }

    pub fn effective_lan_url(&self) -> &str {
        if self.uses_onyx_bridge() {
            ""
        } else {
            &self.lan_url
        }
    }

    pub fn effective_remote_key(&self) -> &str {
        if self.uses_onyx_bridge() && !self.onyx_remote_key.trim().is_empty() {
            &self.onyx_remote_key
        } else {
            &self.remote_key
        }
    }

    pub fn active_notebook_session(&self) -> &str {
        if self.is_modesty() {
            &self.modesty_notebook_session_id
        } else if self.is_onyx() {
            &self.onyx_notebook_session_id
        } else {
            &self.notebook_session_id
        }
    }

    pub fn set_active_notebook_session(&mut self, id: String) {
        if self.is_modesty() {
            self.modesty_notebook_session_id = id;
        } else if self.is_onyx() {
            self.onyx_notebook_session_id = id;
        } else {
            self.notebook_session_id = id;
        }
    }

    pub fn active_builder_session(&self) -> &str {
        if self.is_modesty() {
            &self.modesty_builder_session_id
        } else if self.is_onyx() {
            &self.onyx_builder_session_id
        } else {
            &self.builder_session_id
        }
    }

    pub fn set_active_builder_session(&mut self, id: String) {
        if self.is_modesty() {
            self.modesty_builder_session_id = id;
        } else if self.is_onyx() {
            self.onyx_builder_session_id = id;
        } else {
            self.builder_session_id = id;
        }
    }

    pub fn active_art_session(&self) -> &str {
        if self.is_modesty() {
            &self.modesty_art_session_id
        } else if self.is_onyx() {
            &self.onyx_art_session_id
        } else {
            &self.art_session_id
        }
    }

    pub fn set_active_art_session(&mut self, id: String) {
        if self.is_modesty() {
            self.modesty_art_session_id = id;
        } else if self.is_onyx() {
            self.onyx_art_session_id = id;
        } else {
            self.art_session_id = id;
        }
    }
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
