use crate::config::ShellConfig;
use crate::http;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Deserialize)]
pub struct LivePageMeta {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub revision: String,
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
pub struct BuilderPageSummary {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub bytes: usize,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BuilderPagesResp {
    #[serde(default, rename = "activeId")]
    pub active_id: Option<String>,
    #[serde(default)]
    pub pages: Vec<BuilderPageSummary>,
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

    #[allow(dead_code)]
    pub fn create_blank_paper(&mut self, cfg: &ShellConfig, base_rev: &str) -> Result<LivePageMeta, String> {
        let mut body = json!({ "confirm": "replace", "template": "blank" });
        if !base_rev.is_empty() {
            body["baseRevision"] = json!(base_rev);
        }
        let val = self.call_json(cfg, "POST", "/api/live-page/template", Some(&body), 15)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Reset failed").to_string());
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

    pub fn send_note(
        &mut self,
        cfg: &ShellConfig,
        session_id: &str,
        text: Option<&str>,
        png_bytes: Option<&[u8]>,
        intent: Option<&str>,
        live_rev: &str,
    ) -> Result<SendReply, String> {
        let mut body = json!({ "source": if intent == Some("redline") { "live-page" } else { "paper" } });
        if !session_id.is_empty() {
            body["sessionId"] = json!(session_id);
        }
        if !live_rev.is_empty() {
            body["livePageRevision"] = json!(live_rev);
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
}
