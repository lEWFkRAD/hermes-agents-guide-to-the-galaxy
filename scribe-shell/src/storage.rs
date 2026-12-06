use crate::app::Stroke;
use crate::bridge::ArtworkMeta;
use crate::fb::Canvas;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedLiveMeta {
    pub title: String,
    pub revision: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperReply {
    pub text: String,
    pub start_y: i32,
    #[serde(default)]
    pub host: String,
}

fn default_page_one() -> usize {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperAttachment {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub format: String,
    #[serde(default = "default_page_one")]
    pub page: usize,
    #[serde(default = "default_page_one")]
    pub page_count: usize,
    pub start_y: i32,
    pub world_h: i32,
    #[serde(default)]
    pub cache_file: String,
    #[serde(default)]
    pub host: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperPage {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub strokes: Vec<Stroke>,
    #[serde(default)]
    pub replies: Vec<PaperReply>,
    #[serde(default)]
    pub attachments: Vec<PaperAttachment>,
    #[serde(default)]
    pub sent_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum OutboxKind {
    Paper {
        text: Option<String>,
        intent: Option<String>,
        live_rev: String,
        png_file: Option<String>,
    },
    Art {
        mode: String,
        prompt: String,
        composite_file: Option<String>,
        strokes_file: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboxItem {
    pub id: String,
    pub created_ts: u64,
    pub label: String,
    pub payload: OutboxKind,
}

pub struct LocalStore {
    root: PathBuf,
}

impl LocalStore {
    pub fn new(root: PathBuf) -> Self {
        let _ = fs::create_dir_all(root.join("drafts"));
        let _ = fs::create_dir_all(root.join("outbox"));
        Self { root }
    }

    fn drafts_dir(&self) -> PathBuf {
        self.root.join("drafts")
    }

    fn outbox_dir(&self) -> PathBuf {
        self.root.join("outbox")
    }

    // ---- Stroke drafts (survive reboot / air-gap) -------------------------

    pub fn save_strokes(&self, name: &str, strokes: &[Stroke]) {
        let path = self.drafts_dir().join(format!("{name}.json"));
        let tmp = self.drafts_dir().join(format!("{name}.json.tmp"));
        if let Ok(raw) = serde_json::to_string(strokes) {
            if fs::write(&tmp, raw).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }

    pub fn load_strokes(&self, name: &str) -> Vec<Stroke> {
        let path = self.drafts_dir().join(format!("{name}.json"));
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<Stroke>>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_paper_replies(&self, replies: &[PaperReply]) {
        let path = self.drafts_dir().join("paper_replies.json");
        let legacy = self.drafts_dir().join("paper_reply.json");
        let _ = fs::remove_file(legacy);
        if replies.is_empty() {
            let _ = fs::remove_file(path);
        } else if let Ok(raw) = serde_json::to_string(replies) {
            let _ = fs::write(path, raw);
        }
    }

    pub fn load_paper_replies(&self) -> Vec<PaperReply> {
        let path = self.drafts_dir().join("paper_replies.json");
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(list) = serde_json::from_str::<Vec<PaperReply>>(&raw) {
                return list;
            }
        }
        // Gracefully migrate legacy single paper_reply.json if present
        let legacy = self.drafts_dir().join("paper_reply.json");
        if let Ok(raw) = fs::read_to_string(&legacy) {
            if let Ok(one) = serde_json::from_str::<PaperReply>(&raw) {
                return vec![one];
            }
        }
        Vec::new()
    }

    pub fn save_paper_pages(&self, pages: &[PaperPage]) {
        let path = self.drafts_dir().join("paper_pages.json");
        let tmp = self.drafts_dir().join("paper_pages.json.tmp");
        if let Ok(raw) = serde_json::to_string(pages) {
            if fs::write(&tmp, raw).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }

    pub fn load_paper_pages(&self) -> Vec<PaperPage> {
        let path = self.drafts_dir().join("paper_pages.json");
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(list) = serde_json::from_str::<Vec<PaperPage>>(&raw) {
                if !list.is_empty() {
                    return list;
                }
            }
        }
        // Migrate legacy single paper strokes + replies into Page 1
        let strokes = self.load_strokes("paper");
        let replies = self.load_paper_replies();
        let sent_count = if replies.is_empty() { 0 } else { strokes.len() };
        vec![PaperPage {
            id: "page-1".to_string(),
            title: "Page 1".to_string(),
            session_id: String::new(),
            strokes,
            replies,
            attachments: Vec::new(),
            sent_count,
        }]
    }

    fn paper_media_dir(&self) -> PathBuf {
        self.drafts_dir().join("paper-media")
    }

    pub fn save_paper_media_png(&self, key: &str, png_bytes: &[u8]) -> Option<String> {
        let dir = self.paper_media_dir();
        let _ = fs::create_dir_all(&dir);
        let safe: String = key
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let name = format!("{safe}.png");
        let dest = dir.join(&name);
        if fs::write(&dest, png_bytes).is_ok() {
            Some(name)
        } else {
            None
        }
    }

    pub fn load_paper_media_canvas(&self, filename: &str) -> Option<Canvas> {
        if filename.is_empty() || filename.contains('/') || filename.contains('\\') || filename.contains("..") {
            return None;
        }
        let bytes = fs::read(self.paper_media_dir().join(filename)).ok()?;
        Canvas::decode_image(&bytes).ok()
    }

    pub fn save_cached_newspaper(&self, title: &str, png_bytes: Option<&[u8]>) {
        let _ = fs::write(self.drafts_dir().join("cached_news_title.txt"), title);
        let img_path = self.drafts_dir().join("cached_news.png");
        if let Some(bytes) = png_bytes {
            let _ = fs::write(&img_path, bytes);
        }
    }

    pub fn load_cached_newspaper(&self) -> (String, Option<Canvas>) {
        let title = fs::read_to_string(self.drafts_dir().join("cached_news_title.txt"))
            .unwrap_or_else(|_| "The Morning Hermes".to_string());
        let img = fs::read(self.drafts_dir().join("cached_news.png"))
            .ok()
            .and_then(|b| Canvas::decode_image(&b).ok());
        (title, img)
    }

    // ---- Cached Live HTML Page & Art Studio image -------------------------

    pub fn save_cached_live(&self, title: &str, revision: &str, png_bytes: Option<&[u8]>) {
        let meta_path = self.drafts_dir().join("cached_live.json");
        let img_path = self.drafts_dir().join("cached_live.png");
        let meta = CachedLiveMeta {
            title: title.to_string(),
            revision: revision.to_string(),
        };
        if let Ok(raw) = serde_json::to_string(&meta) {
            let _ = fs::write(meta_path, raw);
        }
        if let Some(bytes) = png_bytes {
            let _ = fs::write(img_path, bytes);
        } else {
            let _ = fs::remove_file(img_path);
        }
    }

    pub fn load_cached_live(&self) -> (String, String, Option<Canvas>) {
        let meta_path = self.drafts_dir().join("cached_live.json");
        let img_path = self.drafts_dir().join("cached_live.png");
        let meta = fs::read_to_string(meta_path)
            .ok()
            .and_then(|s| serde_json::from_str::<CachedLiveMeta>(&s).ok());
        let img = fs::read(img_path)
            .ok()
            .and_then(|b| Canvas::decode_image(&b).ok());
        match meta {
            Some(m) => (m.title, m.revision, img),
            None => (String::new(), String::new(), None),
        }
    }

    pub fn save_cached_html(&self, html: &str) {
        let html_path = self.drafts_dir().join("cached_live.html");
        if html.trim().is_empty() {
            let _ = fs::remove_file(html_path);
        } else {
            let _ = fs::write(html_path, html);
        }
    }

    pub fn load_cached_html(&self) -> String {
        fs::read_to_string(self.drafts_dir().join("cached_live.html")).unwrap_or_default()
    }

    pub fn save_cached_art(&self, meta: Option<&ArtworkMeta>, img_bytes: Option<&[u8]>) {
        let meta_path = self.drafts_dir().join("cached_art.json");
        let img_path = self.drafts_dir().join("cached_art.img");
        if let Some(m) = meta {
            if let Ok(raw) = serde_json::to_string(m) {
                let _ = fs::write(meta_path, raw);
            }
            if let Some(bytes) = img_bytes {
                let _ = fs::write(img_path, bytes);
            }
        } else {
            let _ = fs::remove_file(meta_path);
            let _ = fs::remove_file(img_path);
        }
    }

    pub fn load_cached_art(&self) -> (Option<ArtworkMeta>, Option<Canvas>) {
        let meta_path = self.drafts_dir().join("cached_art.json");
        let img_path = self.drafts_dir().join("cached_art.img");
        let meta = fs::read_to_string(meta_path)
            .ok()
            .and_then(|s| serde_json::from_str::<ArtworkMeta>(&s).ok());
        let img = fs::read(img_path)
            .ok()
            .and_then(|b| Canvas::decode_image(&b).ok());
        (meta, img)
    }

    // ---- Offline Outbox Queue ---------------------------------------------

    fn now_secs() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    pub fn enqueue_paper(
        &self,
        text: Option<&str>,
        png: Option<&[u8]>,
        intent: Option<&str>,
        live_rev: &str,
    ) -> Result<OutboxItem, String> {
        let ts = Self::now_secs();
        let id = format!("ob-{ts:012}-{}", self.outbox_count() + 1);
        let png_file = if let Some(bytes) = png {
            let name = format!("{id}.png");
            fs::write(self.outbox_dir().join(&name), bytes).map_err(|e| e.to_string())?;
            Some(name)
        } else {
            None
        };
        let label = match (text, intent) {
            (Some(t), _) if !t.trim().is_empty() => format!("Note: {}", t.trim().chars().take(42).collect::<String>()),
            (_, Some("journal")) => "Private Journal Entry".to_string(),
            (_, Some("build") | Some("redline")) => "HTML Builder Edit (ink)".to_string(),
            (_, Some("meeting-actions")) => "Meeting Actions (ink)".to_string(),
            _ => "Handwritten Paper Note".to_string(),
        };
        let item = OutboxItem {
            id: id.clone(),
            created_ts: ts,
            label,
            payload: OutboxKind::Paper {
                text: text.map(|s| s.to_string()),
                intent: intent.map(|s| s.to_string()),
                live_rev: live_rev.to_string(),
                png_file,
            },
        };
        let raw = serde_json::to_string_pretty(&item).map_err(|e| e.to_string())?;
        fs::write(self.outbox_dir().join(format!("{id}.json")), raw).map_err(|e| e.to_string())?;
        Ok(item)
    }

    pub fn enqueue_art(
        &self,
        mode: &str,
        prompt: &str,
        composite_png: Option<&[u8]>,
        strokes_png: Option<&[u8]>,
    ) -> Result<OutboxItem, String> {
        let ts = Self::now_secs();
        let id = format!("ob-{ts:012}-{}", self.outbox_count() + 1);
        let composite_file = if let Some(bytes) = composite_png {
            let name = format!("{id}_comp.png");
            fs::write(self.outbox_dir().join(&name), bytes).map_err(|e| e.to_string())?;
            Some(name)
        } else {
            None
        };
        let strokes_file = if let Some(bytes) = strokes_png {
            let name = format!("{id}_strokes.png");
            fs::write(self.outbox_dir().join(&name), bytes).map_err(|e| e.to_string())?;
            Some(name)
        } else {
            None
        };
        let label = if !prompt.trim().is_empty() {
            format!("Art ({mode}): {}", prompt.trim().chars().take(36).collect::<String>())
        } else {
            format!("Art Studio ({mode})")
        };
        let item = OutboxItem {
            id: id.clone(),
            created_ts: ts,
            label,
            payload: OutboxKind::Art {
                mode: mode.to_string(),
                prompt: prompt.to_string(),
                composite_file,
                strokes_file,
            },
        };
        let raw = serde_json::to_string_pretty(&item).map_err(|e| e.to_string())?;
        fs::write(self.outbox_dir().join(format!("{id}.json")), raw).map_err(|e| e.to_string())?;
        Ok(item)
    }

    pub fn list_outbox(&self) -> Vec<OutboxItem> {
        let Ok(rd) = fs::read_dir(self.outbox_dir()) else {
            return Vec::new();
        };
        let mut items = Vec::new();
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Ok(item) = serde_json::from_str::<OutboxItem>(&raw) {
                        items.push(item);
                    }
                }
            }
        }
        items.sort_by(|a, b| a.id.cmp(&b.id));
        items
    }

    pub fn outbox_count(&self) -> usize {
        self.list_outbox().len()
    }

    pub fn read_outbox_blob(&self, file_name: &str) -> Option<Vec<u8>> {
        let clean = Path::new(file_name).file_name()?;
        fs::read(self.outbox_dir().join(clean)).ok()
    }

    pub fn remove_outbox_item(&self, item: &OutboxItem) {
        let _ = fs::remove_file(self.outbox_dir().join(format!("{}.json", item.id)));
        match &item.payload {
            OutboxKind::Paper { png_file, .. } => {
                if let Some(f) = png_file {
                    let _ = fs::remove_file(self.outbox_dir().join(f));
                }
            }
            OutboxKind::Art { composite_file, strokes_file, .. } => {
                if let Some(f) = composite_file {
                    let _ = fs::remove_file(self.outbox_dir().join(f));
                }
                if let Some(f) = strokes_file {
                    let _ = fs::remove_file(self.outbox_dir().join(f));
                }
            }
        }
    }

    // ---- X.com Feed ----
    pub fn load_xfeed(&self) -> String {
        fs::read_to_string(self.drafts_dir().join("xfeed.txt")).unwrap_or_default()
    }

    pub fn save_xfeed(&self, text: &str) {
        let _ = fs::write(self.drafts_dir().join("xfeed.txt"), text);
    }

    pub fn xfeed_path(&self) -> PathBuf {
        self.drafts_dir().join("xfeed.txt")
    }

    // ---- Arcade / Games Stats ----
    pub fn load_game_stats(&self) -> crate::games::GameStats {
        let path = self.drafts_dir().join("game_stats.json");
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<crate::games::GameStats>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_game_stats(&self, stats: &crate::games::GameStats) {
        let path = self.drafts_dir().join("game_stats.json");
        let tmp = self.drafts_dir().join("game_stats.json.tmp");
        if let Ok(raw) = serde_json::to_string_pretty(stats) {
            if fs::write(&tmp, raw).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }

    // ---- Manga Cover Cache ----
    fn manga_covers_dir(&self) -> PathBuf {
        self.drafts_dir().join("manga-covers")
    }

    pub fn load_manga_cover(&self, series_id: &str) -> Option<Canvas> {
        let safe: String = series_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if safe.is_empty() {
            return None;
        }
        let bytes = fs::read(self.manga_covers_dir().join(format!("{safe}.png"))).ok()?;
        Canvas::decode_image(&bytes).ok()
    }

    pub fn save_manga_cover(&self, series_id: &str, png_bytes: &[u8]) {
        let safe: String = series_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if safe.is_empty() {
            return;
        }
        let dir = self.manga_covers_dir();
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join(format!("{safe}.png")), png_bytes);
    }
}
