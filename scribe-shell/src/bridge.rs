use crate::config::ShellConfig;
use crate::http;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct MangaSeriesSummary {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, rename = "chapterCount")]
    pub chapter_count: usize,
    #[serde(default, rename = "readCount")]
    pub read_count: usize,
    #[serde(default, rename = "hasCover")]
    pub has_cover: bool,
    #[serde(default, rename = "lastChapterId")]
    pub last_chapter_id: String,
    #[serde(default, rename = "lastChapterLabel")]
    pub last_chapter_label: String,
    #[serde(default, rename = "lastPage")]
    pub last_page: usize,
    #[serde(default)]
    pub started: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct MangaChapterSummary {
    #[serde(default)]
    pub id: String,
    #[serde(default, rename = "seriesId")]
    pub series_id: String,
    #[serde(default)]
    pub num: f64,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default, rename = "pageCount")]
    pub page_count: usize,
    #[serde(default, rename = "lastPage")]
    pub last_page: usize,
    #[serde(default)]
    pub completed: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct MangaSeriesDetail {
    #[serde(default)]
    pub series: MangaSeriesSummary,
    #[serde(default)]
    pub page: usize,
    #[serde(default, rename = "totalPages")]
    pub total_pages: usize,
    #[serde(default)]
    pub chapters: Vec<MangaChapterSummary>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct MangaPageResponse {
    pub bytes: Vec<u8>,
    pub page: usize,
    pub page_count: usize,
    pub series_id: String,
    pub series_title: String,
    pub chapter_label: String,
    pub prev_chapter_id: String,
    pub next_chapter_id: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct ReaderFileEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub size: usize,
    #[serde(default, rename = "lastPage")]
    pub last_page: usize,
    #[serde(default, rename = "pageCount")]
    pub page_count: usize,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct ReaderDoc {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub format: String,
    #[serde(default, rename = "pageCount")]
    pub page_count: usize,
    #[serde(default, rename = "lastPage")]
    pub last_page: usize,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct FleetOpsGpu {
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "utilPct")]
    pub util_pct: u32,
    #[serde(default, rename = "memUsedMb")]
    pub mem_used_mb: u32,
    #[serde(default, rename = "memTotalMb")]
    pub mem_total_mb: u32,
    #[serde(default, rename = "tempC")]
    pub temp_c: u32,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct FleetOpsDisk {
    #[serde(default, rename = "totalGb")]
    pub total_gb: f32,
    #[serde(default, rename = "usedGb")]
    pub used_gb: f32,
    #[serde(default, rename = "availGb")]
    pub avail_gb: f32,
    #[serde(default, rename = "usedPct")]
    pub used_pct: u32,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct FleetOpsVitals {
    #[serde(default)]
    pub hostname: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default, rename = "cpuCount")]
    pub cpu_count: u32,
    #[serde(default)]
    pub load1: f32,
    #[serde(default)]
    pub load5: f32,
    #[serde(default, rename = "memUsedGb")]
    pub mem_used_gb: f32,
    #[serde(default, rename = "memTotalGb")]
    pub mem_total_gb: f32,
    #[serde(default, rename = "memPct")]
    pub mem_pct: u32,
    #[serde(default, rename = "uptimeSec")]
    pub uptime_sec: u64,
    #[serde(default)]
    pub disk: Option<FleetOpsDisk>,
    #[serde(default)]
    pub gpus: Vec<FleetOpsGpu>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct FleetOpsHost {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub machine: String,
    #[serde(default, rename = "isLocal")]
    pub is_local: bool,
    #[serde(default)]
    pub reachable: bool,
    #[serde(default)]
    pub status: String,
    #[serde(default, rename = "latencyMs")]
    pub latency_ms: u32,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct FleetOpsSession {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, rename = "messageCount")]
    pub message_count: usize,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct FleetOpsSnapshot {
    #[serde(default, rename = "localId")]
    pub local_id: String,
    #[serde(default, rename = "bridgeUptimeSec")]
    pub bridge_uptime_sec: u64,
    #[serde(default, rename = "sessionCount")]
    pub session_count: usize,
    #[serde(default, rename = "onlineCount")]
    pub online_count: usize,
    #[serde(default, rename = "totalCount")]
    pub total_count: usize,
    #[serde(default)]
    pub vitals: FleetOpsVitals,
    #[serde(default)]
    pub hosts: Vec<FleetOpsHost>,
    #[serde(default, rename = "recentSessions")]
    pub recent_sessions: Vec<FleetOpsSession>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct FleetDispatchResp {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub reply: String,
    #[serde(default, rename = "latencyMs")]
    pub latency_ms: u32,
    #[serde(default)]
    pub error: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LivePageOrigin {
    #[serde(default)]
    pub source: String,
    #[serde(default, rename = "sessionId")]
    pub session_id: String,
    #[serde(default, rename = "sessionTitle")]
    pub session_title: String,
}

impl LivePageOrigin {
    pub fn is_present(&self) -> bool {
        !self.source.trim().is_empty() || !self.session_id.trim().is_empty()
    }

    pub fn display_source(&self) -> String {
        let s = self.source.trim();
        if s.is_empty() {
            return "Chat".to_string();
        }
        match s.to_ascii_lowercase().as_str() {
            "modesty" => "Modesty".to_string(),
            "hermes" => "Hermes".to_string(),
            "onyx" => "Onyx".to_string(),
            "shatner" => "Shatner".to_string(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str()),
                    None => "Chat".to_string(),
                }
            }
        }
    }

    pub fn display_label(&self) -> String {
        let src = self.display_source();
        let title = self.session_title.trim();
        if !title.is_empty() {
            let clipped: String = title.chars().take(28).collect();
            if title.chars().count() > 28 {
                format!("{src} · {clipped}…")
            } else {
                format!("{src} · {clipped}")
            }
        } else if !self.session_id.trim().is_empty() {
            let short: String = self.session_id.trim().chars().take(8).collect();
            format!("{src} ({short})")
        } else {
            src
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct LivePageMeta {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub revision: String,
    #[serde(default)]
    pub origin: Option<LivePageOrigin>,
    #[allow(dead_code)]
    #[serde(default, rename = "sourceUrl")]
    pub source_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopHostMeta {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default, rename = "isLocal")]
    pub is_local: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LivePageSource {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub revision: String,
    #[serde(default)]
    pub html: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetHostMeta {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub machine: String,
    #[serde(default, rename = "isLocal")]
    pub is_local: bool,
    #[serde(default)]
    pub reachable: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuilderPageSummary {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default = "default_html_fmt")]
    pub format: String,
    #[serde(default = "default_one")]
    #[serde(rename = "pageCount")]
    pub page_count: usize,
    #[serde(default, rename = "sessionId")]
    pub session_id: String,
    #[serde(default, rename = "deploySlug")]
    pub deploy_slug: String,
    #[serde(default)]
    pub bytes: usize,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: String,
}

fn default_html_fmt() -> String {
    "html".to_string()
}
fn default_one() -> usize {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeployedArtifact {
    pub slug: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, rename = "sourceId")]
    pub source_id: String,
    #[serde(default, rename = "sessionId")]
    pub session_id: String,
    #[serde(default, rename = "deployPath")]
    pub deploy_path: String,
    #[serde(default, rename = "deployedAt")]
    pub deployed_at: String,
    #[serde(default)]
    pub bytes: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BuilderPagesResp {
    #[serde(default, rename = "activeId")]
    pub active_id: Option<String>,
    #[serde(default)]
    pub pages: Vec<BuilderPageSummary>,
    #[serde(default)]
    pub deployed: Vec<DeployedArtifact>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct BuilderDeployResp {
    #[serde(default)]
    pub ok: bool,
    #[serde(default, rename = "deployUrl")]
    pub deploy_url: String,
    #[serde(default, rename = "activeId")]
    pub active_id: Option<String>,
    #[serde(default)]
    pub pages: Vec<BuilderPageSummary>,
    #[serde(default)]
    pub deployed: Vec<DeployedArtifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NewspaperEdition {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub revision: String,
    #[serde(default, rename = "sessionId")]
    pub session_id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewspaperStateResp {
    #[serde(default)]
    pub topics: Vec<String>,
    pub edition: Option<NewspaperEdition>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct XFeedPost {
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub time: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct XFeedResp {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub posts: Vec<XFeedPost>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub auth: String,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct NewspaperEditResp {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub changed: bool,
    #[serde(default)]
    pub reply: String,
    pub edition: Option<NewspaperEdition>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CellCitation {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub note: String,
    #[serde(default, rename = "verifiedBy")]
    pub verified_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SheetCell {
    #[serde(default)]
    pub raw: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub citation: Option<CellCitation>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SheetTab {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_cols")]
    pub cols: usize,
    #[serde(default = "default_rows")]
    pub rows: usize,
    #[serde(default)]
    pub cells: std::collections::HashMap<String, SheetCell>,
}

fn default_cols() -> usize { 6 }
fn default_rows() -> usize { 16 }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Workbook {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, rename = "sessionId")]
    pub session_id: String,
    #[serde(default, rename = "activeSheet")]
    pub active_sheet: usize,
    #[serde(default)]
    pub sheets: Vec<SheetTab>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkbookSummary {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, rename = "citationCount")]
    pub citation_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct ExcelFileEntry {
    pub name: String,
    #[serde(default)]
    pub folder: String,
    pub path: String,
    #[serde(default)]
    pub size: usize,
    #[serde(default)]
    pub ext: String,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct SheetsResp {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub workbooks: Vec<WorkbookSummary>,
    pub workbook: Option<Workbook>,
    #[serde(default)]
    pub reply: String,
    #[serde(default)]
    pub applied: usize,
    #[serde(default)]
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperAttachmentMeta {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub format: String,
    #[serde(default = "default_one")]
    pub page: usize,
    #[serde(default = "default_one", rename = "pageCount")]
    pub page_count: usize,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperHostFile {
    pub name: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub ext: String,
    #[serde(default)]
    pub folder: String,
    pub path: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SendReply {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub error: String,
    #[serde(default, rename = "sessionId")]
    pub session_id: String,
    #[serde(default, rename = "pageChanged")]
    pub page_changed: bool,
    #[serde(default)]
    pub attachments: Vec<PaperAttachmentMeta>,
    #[serde(default, rename = "routedOrigin")]
    pub routed_origin: Option<LivePageOrigin>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SessionSummary {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub count: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SessionMessage {
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub transcription: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtworkMeta {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, rename = "hasImage")]
    pub has_image: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArtStateResp {
    pub artwork: Option<ArtworkMeta>,
    #[serde(default)]
    pub history: Vec<ArtworkMeta>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArtSendResp {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub error: String,
    #[serde(default, rename = "sessionId")]
    pub session_id: String,
    #[serde(default, rename = "imageChanged")]
    pub image_changed: bool,
    pub artwork: Option<ArtworkMeta>,
}

pub struct BridgeClient {
    active_base: Option<String>,
}

impl BridgeClient {
    pub fn new() -> Self {
        Self { active_base: None }
    }

    pub fn with_cached_base(base: Option<String>) -> Self {
        Self { active_base: base }
    }

    pub fn cached_base(&self) -> Option<String> {
        self.active_base.clone()
    }

    pub fn reset(&mut self) {
        self.active_base = None;
    }

    fn resolve_base(&mut self, cfg: &ShellConfig) -> Result<String, String> {
        if cfg.air_gap {
            return Err("Air-Gap mode is enabled".to_string());
        }
        let primary = cfg.effective_primary_url().trim().trim_end_matches('/').to_string();
        let lan = cfg.effective_lan_url().trim().trim_end_matches('/').to_string();
        if primary.is_empty() && lan.is_empty() {
            return Err(format!("{} Bridge URL not configured", cfg.active_host_label()));
        }
        if let Some(ref cached) = self.active_base {
            if cached == &primary || cached == &lan {
                return Ok(cached.clone());
            }
        }
        for candidate in [&primary, &lan] {
            if candidate.is_empty() {
                continue;
            }
            let url = format!("{candidate}/api/config");
            let hdrs = [("x-diary-remote-key", cfg.effective_remote_key())];
            if let Ok(resp) = http::request("GET", &url, &hdrs, None, 2) {
                if resp.status > 0 {
                    self.active_base = Some(candidate.clone());
                    return Ok(candidate.clone());
                }
            }
        }
        Ok(if !primary.is_empty() { primary } else { lan })
    }

    pub fn probe(&mut self, cfg: &ShellConfig) -> Result<String, String> {
        self.active_base = None;
        let base = self.resolve_base(cfg)?;
        let url = format!("{base}/api/config");
        let hdrs = [("x-diary-remote-key", cfg.effective_remote_key())];
        let resp = http::request("GET", &url, &hdrs, None, 3)?;
        if resp.status == 200 {
            Ok(base)
        } else {
            Err(format!("HTTP {}", resp.status))
        }
    }

    fn call_json(
        &mut self,
        cfg: &ShellConfig,
        method: &str,
        path: &str,
        payload: Option<&serde_json::Value>,
        timeout: u64,
    ) -> Result<serde_json::Value, String> {
        let base = self.resolve_base(cfg)?;
        let url = format!("{base}{path}");
        let body_bytes = payload.map(|v| v.to_string().into_bytes());
        let mut hdrs = vec![
            ("accept", "application/json"),
            ("x-diary-remote-key", cfg.effective_remote_key()),
        ];
        if let Some(agent) = cfg.active_agent_header() {
            hdrs.push(("x-hermes-agent", agent));
        }
        if body_bytes.is_some() {
            hdrs.push(("content-type", "application/json"));
        }
        let resp = http::request(method, &url, &hdrs, body_bytes.as_deref(), timeout).map_err(|e| {
            self.active_base = None;
            e
        })?;
        serde_json::from_slice::<serde_json::Value>(&resp.body)
            .map_err(|e| format!("Bad JSON (HTTP {}): {e}", resp.status))
    }

    pub fn fetch_live_page_meta(&mut self, cfg: &ShellConfig) -> Result<LivePageMeta, String> {
        let val = self.call_json(cfg, "GET", "/api/live-page", None, 8)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err("Live Page unavailable".to_string());
        }
        serde_json::from_value(val.get("page").cloned().unwrap_or_default()).map_err(|e| e.to_string())
    }

    pub fn fetch_live_page_png(&mut self, cfg: &ShellConfig, w: i32, h: i32) -> Result<Vec<u8>, String> {
        let base = self.resolve_base(cfg)?;
        let url = format!("{base}/api/live-page/render.png?w={w}&h={h}");
        let hdrs = [
            ("accept", "image/png"),
            ("x-diary-remote-key", cfg.effective_remote_key()),
        ];
        let resp = http::request("GET", &url, &hdrs, None, 30)?;
        if resp.status != 200 || resp.body.is_empty() {
            return Err(format!("HTML render HTTP {}", resp.status));
        }
        Ok(resp.body)
    }

    pub fn publish_live_page_url(
        &mut self,
        cfg: &ShellConfig,
        url: &str,
        mode: &str,
    ) -> Result<LivePageMeta, String> {
        let body = json!({
            "url": url,
            "mode": mode,
        });
        let val = self.call_json(cfg, "POST", "/api/live-page/url", Some(&body), 45)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("Web page capture failed")
                .to_string());
        }
        serde_json::from_value(val.get("page").cloned().unwrap_or_default()).map_err(|e| e.to_string())
    }

    pub fn desktop_hosts(&mut self, cfg: &ShellConfig) -> Result<Vec<DesktopHostMeta>, String> {
        let val = self.call_json(cfg, "GET", "/api/desktop/hosts", None, 8)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("Desktop hosts unavailable")
                .to_string());
        }
        serde_json::from_value(val.get("hosts").cloned().unwrap_or_else(|| json!([])))
            .map_err(|e| e.to_string())
    }

    pub fn desktop_frame(
        &mut self,
        cfg: &ShellConfig,
        host: &str,
        w: i32,
        h: i32,
    ) -> Result<Vec<u8>, String> {
        let base = self.resolve_base(cfg)?;
        let encoded_host = url_encode_simple(host);
        let url = format!("{base}/api/desktop/frame?host={encoded_host}&w={w}&h={h}");
        let hdrs = [
            ("accept", "image/png"),
            ("x-diary-remote-key", cfg.effective_remote_key()),
        ];
        let resp = http::request("GET", &url, &hdrs, None, 20)?;
        if resp.status != 200 || resp.body.is_empty() {
            let msg = String::from_utf8_lossy(&resp.body);
            return Err(format!("Desktop HTTP {}: {}", resp.status, msg.chars().take(120).collect::<String>()));
        }
        Ok(resp.body)
    }

    pub fn desktop_input(
        &mut self,
        cfg: &ShellConfig,
        host: &str,
        action: &str,
        x: Option<f32>,
        y: Option<f32>,
        text: Option<&str>,
        key: Option<&str>,
    ) -> Result<(), String> {
        let mut body = json!({
            "host": host,
            "action": action,
        });
        if let Some(nx) = x {
            body["x"] = json!(nx);
        }
        if let Some(ny) = y {
            body["y"] = json!(ny);
        }
        if let Some(t) = text {
            body["text"] = json!(t);
        }
        if let Some(k) = key {
            body["key"] = json!(k);
        }
        let val = self.call_json(cfg, "POST", "/api/desktop/input", Some(&body), 15)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("Desktop input failed")
                .to_string());
        }
        Ok(())
    }

    pub fn apply_live_page_template(
        &mut self,
        cfg: &ShellConfig,
        template: &str,
        base_rev: &str,
    ) -> Result<LivePageMeta, String> {
        let mut body = json!({ "confirm": "replace", "template": template });
        if !base_rev.is_empty() {
            body["baseRevision"] = json!(base_rev);
        }
        let val = self.call_json(cfg, "POST", "/api/live-page/template", Some(&body), 15)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Template reset failed").to_string());
        }
        serde_json::from_value(val.get("page").cloned().unwrap_or_default()).map_err(|e| e.to_string())
    }

    pub fn fetch_live_page_source(&mut self, cfg: &ShellConfig) -> Result<LivePageSource, String> {
        let val = self.call_json(cfg, "GET", "/api/live-page/source", None, 10)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err("HTML source unavailable".to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn builder_list_pages(&mut self, cfg: &ShellConfig) -> Result<BuilderPagesResp, String> {
        let val = self.call_json(cfg, "GET", "/api/builder/pages", None, 10)?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn builder_save_page(&mut self, cfg: &ShellConfig, title: Option<&str>) -> Result<BuilderPagesResp, String> {
        let mut body = json!({});
        if let Some(t) = title {
            if !t.trim().is_empty() {
                body["title"] = json!(t.trim());
            }
        }
        let val = self.call_json(cfg, "POST", "/api/builder/pages/save", Some(&body), 12)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Save failed").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn builder_new_page(&mut self, cfg: &ShellConfig) -> Result<(LivePageMeta, BuilderPagesResp), String> {
        let val = self.call_json(cfg, "POST", "/api/builder/pages/new", Some(&json!({})), 15)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("New page failed").to_string());
        }
        let meta: LivePageMeta = serde_json::from_value(val.get("livePage").cloned().unwrap_or_default())
            .map_err(|e| e.to_string())?;
        let pages: BuilderPagesResp = serde_json::from_value(val).map_err(|e| e.to_string())?;
        Ok((meta, pages))
    }

    pub fn builder_open_page(&mut self, cfg: &ShellConfig, id: &str) -> Result<(LivePageMeta, BuilderPagesResp), String> {
        let val = self.call_json(cfg, "POST", "/api/builder/pages/open", Some(&json!({ "id": id })), 15)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Open page failed").to_string());
        }
        let meta: LivePageMeta = serde_json::from_value(val.get("livePage").cloned().unwrap_or_default())
            .map_err(|e| e.to_string())?;
        let pages: BuilderPagesResp = serde_json::from_value(val).map_err(|e| e.to_string())?;
        Ok((meta, pages))
    }

    pub fn builder_delete_page(&mut self, cfg: &ShellConfig, id: &str) -> Result<BuilderPagesResp, String> {
        let val = self.call_json(cfg, "POST", "/api/builder/pages/delete", Some(&json!({ "id": id })), 10)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Delete failed").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn builder_deploy_page(&mut self, cfg: &ShellConfig, id: Option<&str>) -> Result<BuilderDeployResp, String> {
        let mut body = json!({});
        if let Some(pid) = id {
            if !pid.is_empty() {
                body["id"] = json!(pid);
            }
        }
        let val = self.call_json(cfg, "POST", "/api/builder/pages/deploy", Some(&body), 15)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Deploy failed").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn builder_unpublish_deployed(&mut self, cfg: &ShellConfig, slug: &str) -> Result<BuilderPagesResp, String> {
        let val = self.call_json(cfg, "POST", "/api/builder/deployed/unpublish", Some(&json!({ "slug": slug })), 10)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Unpublish failed").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn builder_fork_deployed(&mut self, cfg: &ShellConfig, slug: &str) -> Result<(LivePageMeta, BuilderPagesResp), String> {
        let val = self.call_json(cfg, "POST", "/api/builder/deployed/fork", Some(&json!({ "slug": slug })), 15)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Fork failed").to_string());
        }
        let meta: LivePageMeta = serde_json::from_value(val.get("livePage").cloned().unwrap_or_default())
            .map_err(|e| e.to_string())?;
        let pages: BuilderPagesResp = serde_json::from_value(val).map_err(|e| e.to_string())?;
        Ok((meta, pages))
    }

    pub fn fetch_builder_artifact_png(
        &mut self,
        cfg: &ShellConfig,
        id: &str,
        page: usize,
        w: i32,
        h: i32,
    ) -> Result<Vec<u8>, String> {
        let base = self.resolve_base(cfg)?;
        let url = format!("{base}/api/builder/artifact/render.png?id={id}&page={page}&w={w}&h={h}");
        let hdrs = [
            ("accept", "image/png"),
            ("x-diary-remote-key", cfg.effective_remote_key()),
        ];
        let resp = http::request("GET", &url, &hdrs, None, 35)?;
        if resp.status != 200 || resp.body.is_empty() {
            return Err(format!("Artifact render HTTP {}", resp.status));
        }
        Ok(resp.body)
    }

    // ---- Fleet Hosts (All Hermes agents across all machines) --------------

    pub fn fetch_fleet_hosts(&mut self, cfg: &ShellConfig) -> Result<Vec<FleetHostMeta>, String> {
        let val = self.call_json(cfg, "GET", "/api/fleet/hosts", None, 6)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err("Fleet host list unavailable".to_string());
        }
        serde_json::from_value(val.get("hosts").cloned().unwrap_or_else(|| json!([])))
            .map_err(|e| e.to_string())
    }

    // ---- Curated Newspaper API --------------------------------------------

    pub fn newspaper_state(&mut self, cfg: &ShellConfig) -> Result<NewspaperStateResp, String> {
        let val = self.call_json(cfg, "GET", "/api/newspaper", None, 10)?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn newspaper_render_png(&mut self, cfg: &ShellConfig, w: i32, h: i32) -> Result<Vec<u8>, String> {
        let base = self.resolve_base(cfg)?;
        let url = format!("{base}/api/newspaper/render.png?w={w}&h={h}");
        let hdrs = [
            ("accept", "image/png"),
            ("x-diary-remote-key", cfg.effective_remote_key()),
        ];
        let resp = http::request("GET", &url, &hdrs, None, 35)?;
        if resp.status != 200 || resp.body.is_empty() {
            return Err(format!("Newspaper render HTTP {}", resp.status));
        }
        Ok(resp.body)
    }

    pub fn newspaper_refresh(&mut self, cfg: &ShellConfig) -> Result<NewspaperStateResp, String> {
        let val = self.call_json(cfg, "POST", "/api/newspaper/refresh", Some(&json!({})), 75)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Refresh failed").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn newspaper_morning_brief(&mut self, cfg: &ShellConfig) -> Result<NewspaperStateResp, String> {
        let val = self.call_json(cfg, "POST", "/api/newspaper/morning-brief", Some(&json!({})), 150)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Morning Brief failed").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn newspaper_set_topics(&mut self, cfg: &ShellConfig, topics: &str) -> Result<NewspaperStateResp, String> {
        let val = self.call_json(cfg, "POST", "/api/newspaper/topics", Some(&json!({ "topics": topics })), 10)?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }
    pub fn xfeed_state(&mut self, cfg: &ShellConfig) -> Result<XFeedResp, String> {
        let val = self.call_json(cfg, "GET", "/api/xfeed", None, 10)?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn xfeed_refresh(&mut self, cfg: &ShellConfig) -> Result<XFeedResp, String> {
        let val = self.call_json(cfg, "POST", "/api/xfeed/refresh", Some(&json!({})), 15)?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn newspaper_edit(
        &mut self,
        cfg: &ShellConfig,
        prompt: &str,
        png_bytes: Option<&[u8]>,
    ) -> Result<NewspaperEditResp, String> {
        let mut body = json!({ "prompt": prompt });
        if let Some(bytes) = png_bytes {
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            body["imageDataUrl"] = json!(format!("data:image/png;base64,{b64}"));
        }
        let val = self.call_json(cfg, "POST", "/api/newspaper/edit", Some(&body), 180)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Edit failed").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    // ---- Hermes Paper Inline Attachments (Images / PDFs / DOCX / XLSX) ----

    pub fn paper_list_files(&mut self, cfg: &ShellConfig, query: &str) -> Result<Vec<PaperHostFile>, String> {
        let path = if query.trim().is_empty() {
            "/api/paper/files".to_string()
        } else {
            format!("/api/paper/files?q={}", url_encode_simple(query.trim()))
        };
        let val = self.call_json(cfg, "GET", &path, None, 15)?;
        let list = val.get("files").cloned().unwrap_or_else(|| json!([]));
        serde_json::from_value(list).map_err(|e| e.to_string())
    }

    pub fn paper_attach_file(&mut self, cfg: &ShellConfig, file_path: &str) -> Result<PaperAttachmentMeta, String> {
        let val = self.call_json(cfg, "POST", "/api/paper/attach", Some(&json!({ "path": file_path })), 45)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Failed to attach file").to_string());
        }
        serde_json::from_value(val.get("attachment").cloned().unwrap_or_else(|| json!({})))
            .map_err(|e| e.to_string())
    }

    pub fn paper_attachment_render_png(
        &mut self,
        cfg: &ShellConfig,
        id: &str,
        page: usize,
        width: i32,
    ) -> Result<Vec<u8>, String> {
        let base = self.resolve_base(cfg)?;
        let p = page.max(1);
        let w = width.clamp(480, 1860);
        let url = format!("{base}/api/paper/attachment/{}/render?page={p}&w={w}", url_encode_simple(id));
        let hdrs = [
            ("accept", "image/png"),
            ("x-diary-remote-key", cfg.effective_remote_key()),
        ];
        let resp = http::request("GET", &url, &hdrs, None, 40)?;
        if resp.status != 200 || resp.body.is_empty() {
            return Err(format!("Attachment render HTTP {}", resp.status));
        }
        Ok(resp.body)
    }

    // ---- Dedicated Excel / Sheets API (Formulas + Citations + AI) ---------

    pub fn sheets_get(&mut self, cfg: &ShellConfig, id: Option<&str>) -> Result<SheetsResp, String> {
        let path = match id {
            Some(i) if !i.is_empty() => format!("/api/sheets?id={i}"),
            _ => "/api/sheets".to_string(),
        };
        let val = self.call_json(cfg, "GET", &path, None, 10)?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn sheets_new(&mut self, cfg: &ShellConfig, title: &str) -> Result<SheetsResp, String> {
        let val = self.call_json(cfg, "POST", "/api/sheets/new", Some(&json!({ "title": title })), 10)?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn sheets_list_files(&mut self, cfg: &ShellConfig, query: &str) -> Result<Vec<ExcelFileEntry>, String> {
        let path = if query.trim().is_empty() {
            "/api/sheets/files".to_string()
        } else {
            format!("/api/sheets/files?q={}", url_encode_simple(query.trim()))
        };
        let val = self.call_json(cfg, "GET", &path, None, 15)?;
        let list = val.get("files").cloned().unwrap_or_else(|| json!([]));
        serde_json::from_value(list).map_err(|e| e.to_string())
    }

    pub fn sheets_open_file(&mut self, cfg: &ShellConfig, file_path: &str) -> Result<SheetsResp, String> {
        let val = self.call_json(cfg, "POST", "/api/sheets/open-file", Some(&json!({ "path": file_path })), 30)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Failed to open Excel file").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn sheets_select_sheet(&mut self, cfg: &ShellConfig, id: &str, sheet_index: usize) -> Result<SheetsResp, String> {
        let val = self.call_json(
            cfg,
            "POST",
            "/api/sheets/select-sheet",
            Some(&json!({ "id": id, "sheetIndex": sheet_index })),
            12,
        )?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn sheets_update_cell(
        &mut self,
        cfg: &ShellConfig,
        id: &str,
        sheet_index: usize,
        cell_ref: &str,
        raw: Option<&str>,
        citation: Option<(&str, &str)>,
    ) -> Result<SheetsResp, String> {
        let mut body = json!({ "id": id, "sheetIndex": sheet_index, "cellRef": cell_ref });
        if let Some(r) = raw {
            body["raw"] = json!(r);
        }
        if let Some((src, note)) = citation {
            body["citation"] = json!({ "source": src, "note": note, "verifiedBy": "User" });
        }
        let val = self.call_json(cfg, "POST", "/api/sheets/cell", Some(&body), 12)?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn sheets_export_xlsx(&mut self, cfg: &ShellConfig, id: &str) -> Result<String, String> {
        let val = self.call_json(cfg, "POST", "/api/sheets/export", Some(&json!({ "id": id })), 25)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Export failed").to_string());
        }
        Ok(val.get("path").and_then(|p| p.as_str()).unwrap_or("exported.xlsx").to_string())
    }

    pub fn sheets_ai(
        &mut self,
        cfg: &ShellConfig,
        id: &str,
        selected_cell: &str,
        prompt: &str,
        png_bytes: Option<&[u8]>,
    ) -> Result<SheetsResp, String> {
        let mut body = json!({
            "id": id,
            "selectedCell": selected_cell,
            "prompt": prompt
        });
        if let Some(bytes) = png_bytes {
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            body["imageDataUrl"] = json!(format!("data:image/png;base64,{b64}"));
        }
        let val = self.call_json(cfg, "POST", "/api/sheets/ai", Some(&body), 180)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Sheets AI failed").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn send_note(
        &mut self,
        cfg: &ShellConfig,
        session_id: &str,
        text: Option<&str>,
        png_bytes: Option<&[u8]>,
        intent: Option<&str>,
        live_rev: &str,
    ) -> Result<SendReply, String> {
        self.send_note_with_origin(cfg, session_id, text, png_bytes, intent, live_rev, None)
    }

    pub fn send_note_with_origin(
        &mut self,
        cfg: &ShellConfig,
        session_id: &str,
        text: Option<&str>,
        png_bytes: Option<&[u8]>,
        intent: Option<&str>,
        live_rev: &str,
        origin: Option<&LivePageOrigin>,
    ) -> Result<SendReply, String> {
        let is_live = matches!(intent, Some("build") | Some("redline") | Some("page-reply"))
            || origin.is_some_and(LivePageOrigin::is_present);
        let mut body = json!({
            "source": if is_live { "live-page" } else { "paper" }
        });
        if !session_id.is_empty() {
            body["sessionId"] = json!(session_id);
        }
        if !live_rev.is_empty() {
            body["livePageRevision"] = json!(live_rev);
        }
        if let Some(orig) = origin.filter(|o| o.is_present()) {
            body["usePageOrigin"] = json!(true);
            body["origin"] = json!(orig);
        }
        if let Some(t) = text {
            if !t.trim().is_empty() {
                body["text"] = json!(t);
            }
        }
        if let Some(bytes) = png_bytes {
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            body["imageDataUrl"] = json!(format!("data:image/png;base64,{b64}"));
        }
        if let Some(i) = intent {
            if !i.is_empty() {
                body["intent"] = json!(i);
            }
        }
        let val = self.call_json(cfg, "POST", "/api/send", Some(&body), 180)?;
        let reply: SendReply = serde_json::from_value(val).map_err(|e| e.to_string())?;
        if !reply.ok {
            return Err(if reply.error.is_empty() { "Send failed".to_string() } else { reply.error });
        }
        Ok(reply)
    }

    pub fn list_sessions(&mut self, cfg: &ShellConfig) -> Result<Vec<SessionSummary>, String> {
        let val = self.call_json(cfg, "GET", "/api/sessions", None, 10)?;
        let list = val.get("sessions").cloned().unwrap_or_else(|| json!([]));
        serde_json::from_value(list).map_err(|e| e.to_string())
    }

    pub fn get_session_messages(&mut self, cfg: &ShellConfig, id: &str) -> Result<(String, Vec<SessionMessage>), String> {
        let val = self.call_json(cfg, "GET", &format!("/api/sessions/{id}"), None, 10)?;
        let sess = val.get("session").ok_or_else(|| "Session not found".to_string())?;
        let title = sess.get("title").and_then(|v| v.as_str()).unwrap_or("Hermes Chat").to_string();
        let msgs: Vec<SessionMessage> = serde_json::from_value(
            sess.get("messages").cloned().unwrap_or_else(|| json!([])),
        )
        .map_err(|e| e.to_string())?;
        Ok((title, msgs))
    }

    pub fn art_state(&mut self, cfg: &ShellConfig) -> Result<ArtStateResp, String> {
        let val = self.call_json(cfg, "GET", "/api/art/state", None, 10)?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn art_download(&mut self, cfg: &ShellConfig, art_id: Option<&str>) -> Result<Vec<u8>, String> {
        let base = self.resolve_base(cfg)?;
        let path = match art_id {
            Some(id) if !id.is_empty() => format!("/api/art/image?id={id}"),
            _ => "/api/art/image".to_string(),
        };
        let url = format!("{base}{path}");
        let hdrs = [
            ("accept", "image/*"),
            ("x-diary-remote-key", cfg.effective_remote_key()),
        ];
        let resp = http::request("GET", &url, &hdrs, None, 30)?;
        if resp.status != 200 || resp.body.is_empty() {
            return Err(format!("Art download HTTP {}", resp.status));
        }
        Ok(resp.body)
    }

    pub fn art_new(&mut self, cfg: &ShellConfig) -> Result<(), String> {
        let _ = self.call_json(cfg, "POST", "/api/art/new", Some(&json!({})), 10)?;
        Ok(())
    }

    pub fn art_select(&mut self, cfg: &ShellConfig, id: &str) -> Result<ArtworkMeta, String> {
        let val = self.call_json(cfg, "POST", "/api/art/select", Some(&json!({ "id": id })), 10)?;
        serde_json::from_value(val.get("artwork").cloned().unwrap_or_default()).map_err(|e| e.to_string())
    }

    pub fn art_send(
        &mut self,
        cfg: &ShellConfig,
        mode: &str,
        prompt: &str,
        composite_png: Option<&[u8]>,
        strokes_png: Option<&[u8]>,
    ) -> Result<ArtSendResp, String> {
        let mut body = json!({ "mode": mode });
        let art_sid = cfg.active_art_session();
        if !art_sid.is_empty() {
            body["sessionId"] = json!(art_sid);
        }
        if !prompt.trim().is_empty() {
            body["prompt"] = json!(prompt.trim());
        }
        if let Some(bytes) = composite_png {
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            body["sketchDataUrl"] = json!(format!("data:image/png;base64,{b64}"));
        }
        if let Some(bytes) = strokes_png {
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            body["strokesDataUrl"] = json!(format!("data:image/png;base64,{b64}"));
        }
        let val = self.call_json(cfg, "POST", "/api/art/send", Some(&body), 300)?;
        let resp: ArtSendResp = serde_json::from_value(val).map_err(|e| e.to_string())?;
        if !resp.ok {
            return Err(if resp.error.is_empty() { "Art send failed".to_string() } else { resp.error });
        }
        Ok(resp)
    }

    // ---- Reader (PDF / EPUB / MD / arXiv + Margin AI) ---------------------

    pub fn reader_list_files(&mut self, cfg: &ShellConfig, query: &str) -> Result<Vec<ReaderFileEntry>, String> {
        let path = if query.trim().is_empty() {
            "/api/reader/files".to_string()
        } else {
            format!("/api/reader/files?q={}", url_encode_simple(query.trim()))
        };
        let val = self.call_json(cfg, "GET", &path, None, 15)?;
        let list = val.get("files").cloned().unwrap_or_else(|| json!([]));
        serde_json::from_value(list).map_err(|e| e.to_string())
    }

    pub fn reader_open(&mut self, cfg: &ShellConfig, file_path: &str) -> Result<ReaderDoc, String> {
        let val = self.call_json(cfg, "POST", "/api/reader/open", Some(&json!({ "path": file_path })), 30)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Open failed").to_string());
        }
        serde_json::from_value(val.get("doc").cloned().unwrap_or_default()).map_err(|e| e.to_string())
    }

    pub fn reader_arxiv(&mut self, cfg: &ShellConfig, id_or_url: &str) -> Result<ReaderDoc, String> {
        let val = self.call_json(cfg, "POST", "/api/reader/arxiv", Some(&json!({ "id": id_or_url })), 45)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("arXiv fetch failed").to_string());
        }
        serde_json::from_value(val.get("doc").cloned().unwrap_or_default()).map_err(|e| e.to_string())
    }

    pub fn reader_render_page(&mut self, cfg: &ShellConfig, doc_id: &str, page: usize, width: i32) -> Result<Vec<u8>, String> {
        let base = self.resolve_base(cfg)?;
        let url = format!(
            "{base}/api/reader/doc/{}/render?page={}&w={}",
            url_encode_simple(doc_id),
            page.max(1),
            width.clamp(600, 1860)
        );
        let hdrs = [
            ("accept", "image/png"),
            ("x-diary-remote-key", cfg.effective_remote_key()),
        ];
        let resp = http::request("GET", &url, &hdrs, None, 40)?;
        if resp.status != 200 || resp.body.is_empty() {
            return Err(format!("Reader page render HTTP {}", resp.status));
        }
        Ok(resp.body)
    }

    pub fn reader_ask(
        &mut self,
        cfg: &ShellConfig,
        doc_id: &str,
        title: &str,
        page: usize,
        prompt: &str,
        png_bytes: Option<&[u8]>,
    ) -> Result<String, String> {
        let mut body = json!({
            "docId": doc_id,
            "title": title,
            "page": page,
            "prompt": prompt
        });
        if let Some(bytes) = png_bytes {
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            body["imageDataUrl"] = json!(format!("data:image/png;base64,{b64}"));
        }
        let val = self.call_json(cfg, "POST", "/api/reader/ask", Some(&body), 180)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Margin AI failed").to_string());
        }
        Ok(val.get("reply").and_then(|v| v.as_str()).unwrap_or("").to_string())
    }

    // ---- Fleet Ops Mission Control ----------------------------------------

    pub fn fleet_ops_snapshot(&mut self, cfg: &ShellConfig) -> Result<FleetOpsSnapshot, String> {
        let val = self.call_json(cfg, "GET", "/api/fleet/ops", None, 15)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Fleet Ops failed").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn fleet_ops_dispatch(
        &mut self,
        cfg: &ShellConfig,
        target_host: &str,
        prompt: &str,
    ) -> Result<FleetDispatchResp, String> {
        let body = json!({
            "agentHost": target_host,
            "prompt": prompt
        });
        let val = self.call_json(cfg, "POST", "/api/fleet/ops/dispatch", Some(&body), 180)?;
        let resp: FleetDispatchResp = serde_json::from_value(val).map_err(|e| e.to_string())?;
        if !resp.ok {
            return Err(if resp.error.is_empty() { "Dispatch failed".to_string() } else { resp.error });
        }
        Ok(resp)
    }

    // ---- Games AI Generator (Connections & Mini Crossword) ----------------

    pub fn games_generate_connections(
        &mut self,
        cfg: &ShellConfig,
        theme: &str,
    ) -> Result<crate::games::ConnectionsPuzzle, String> {
        let val = self.call_json(
            cfg,
            "POST",
            "/api/games/generate",
            Some(&json!({ "kind": "connections", "theme": theme })),
            120,
        )?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Generate failed").to_string());
        }
        serde_json::from_value(val.get("puzzle").cloned().unwrap_or_default()).map_err(|e| e.to_string())
    }

    pub fn games_generate_crossword(
        &mut self,
        cfg: &ShellConfig,
        theme: &str,
    ) -> Result<crate::games::CrosswordPuzzle, String> {
        let val = self.call_json(
            cfg,
            "POST",
            "/api/games/generate",
            Some(&json!({ "kind": "crossword", "theme": theme })),
            120,
        )?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Generate failed").to_string());
        }
        serde_json::from_value(val.get("puzzle").cloned().unwrap_or_default()).map_err(|e| e.to_string())
    }

    // ---- Manga Reader (Series-Sorted Library, Covers & Full-Bleed Pages) --

    pub fn manga_list_series(
        &mut self,
        cfg: &ShellConfig,
        query: &str,
        sort: &str,
    ) -> Result<Vec<MangaSeriesSummary>, String> {
        let mut path = format!("/api/manga/series?sort={}", url_encode_simple(sort));
        if !query.trim().is_empty() {
            path.push_str(&format!("&q={}", url_encode_simple(query.trim())));
        }
        let val = self.call_json(cfg, "GET", &path, None, 20)?;
        let list = val.get("series").cloned().unwrap_or_else(|| json!([]));
        serde_json::from_value(list).map_err(|e| e.to_string())
    }

    pub fn manga_series_detail(
        &mut self,
        cfg: &ShellConfig,
        series_id: &str,
        page: usize,
        limit: usize,
    ) -> Result<MangaSeriesDetail, String> {
        let path = format!(
            "/api/manga/series/{}/chapters?page={}&limit={}",
            url_encode_simple(series_id),
            page.max(1),
            limit.clamp(6, 60)
        );
        let val = self.call_json(cfg, "GET", &path, None, 20)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Series load failed").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn manga_jump_chapter(
        &mut self,
        cfg: &ShellConfig,
        series_id: &str,
        ch_query: &str,
    ) -> Result<MangaChapterSummary, String> {
        let path = format!(
            "/api/manga/series/{}/jump?ch={}",
            url_encode_simple(series_id),
            url_encode_simple(ch_query.trim())
        );
        let val = self.call_json(cfg, "GET", &path, None, 15)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Jump failed").to_string());
        }
        serde_json::from_value(val.get("chapter").cloned().unwrap_or_default()).map_err(|e| e.to_string())
    }

    pub fn manga_fetch_cover(&mut self, cfg: &ShellConfig, series_id: &str, width: i32) -> Result<Vec<u8>, String> {
        let base = self.resolve_base(cfg)?;
        let url = format!(
            "{base}/api/manga/series/{}/cover?w={}",
            url_encode_simple(series_id),
            width.clamp(180, 600)
        );
        let hdrs = [
            ("accept", "image/png"),
            ("x-diary-remote-key", cfg.effective_remote_key()),
        ];
        let resp = http::request("GET", &url, &hdrs, None, 25)?;
        if resp.status != 200 || resp.body.is_empty() {
            return Err(format!("Cover HTTP {}", resp.status));
        }
        Ok(resp.body)
    }

    pub fn manga_fetch_page(
        &mut self,
        cfg: &ShellConfig,
        chapter_id: &str,
        page: usize,
        w: i32,
        h: i32,
    ) -> Result<MangaPageResponse, String> {
        let base = self.resolve_base(cfg)?;
        let url = format!(
            "{base}/api/manga/chapter/{}/page/{}?w={}&h={}",
            url_encode_simple(chapter_id),
            page.max(1),
            w.clamp(600, 1860),
            h.clamp(800, 2480)
        );
        let hdrs = [
            ("accept", "image/png"),
            ("x-diary-remote-key", cfg.effective_remote_key()),
        ];
        let resp = http::request("GET", &url, &hdrs, None, 35)?;
        if resp.status != 200 || resp.body.is_empty() {
            return Err(format!("Manga page HTTP {}", resp.status));
        }
        let get_h = |k: &str| resp.headers.get(k).cloned().unwrap_or_default();
        Ok(MangaPageResponse {
            bytes: resp.body,
            page: get_h("x-manga-page").parse::<usize>().unwrap_or(page.max(1)),
            page_count: get_h("x-manga-page-count").parse::<usize>().unwrap_or(1),
            series_id: get_h("x-manga-series-id"),
            series_title: url_decode_simple(&get_h("x-manga-series-title")),
            chapter_label: url_decode_simple(&get_h("x-manga-chapter-label")),
            prev_chapter_id: get_h("x-manga-prev-chapter"),
            next_chapter_id: get_h("x-manga-next-chapter"),
        })
    }
}

fn url_decode_simple(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn url_encode_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
