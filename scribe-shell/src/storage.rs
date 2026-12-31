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

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PaperReply {
    pub text: String,
    pub start_y: i32,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub elapsed_ms: u32,
    /// The note in the outbox whose answer comes here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub waiting: String,
}

fn default_page_one() -> usize {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// When something last changed on the page, in ms since 1970. 0 on pages from before this was kept.
    #[serde(default)]
    pub changed_ms: u64,
    /// Changed since it was last written to the disk.
    #[serde(skip)]
    pub unsaved: bool,
}

impl PaperPage {
    pub fn blank(number: usize) -> Self {
        Self {
            id: format!("page-{number}"),
            title: format!("Page {number}"),
            session_id: String::new(),
            strokes: Vec::new(),
            replies: Vec::new(),
            attachments: Vec::new(),
            sent_count: 0,
            changed_ms: 0,
            unsaved: false,
        }
    }

    pub fn is_blank(&self) -> bool {
        self.strokes.is_empty() && self.attachments.is_empty() && self.replies.iter().all(|r| r.text.trim().is_empty())
    }

    /// Notes a change, so the next save writes this page.
    pub fn touch(&mut self) {
        self.changed_ms = now_ms();
        self.unsaved = true;
    }

    /// When the page was last written on, as well as it can be told. Older pages only know when
    /// their conversation began, which its name starts with.
    pub fn when_ms(&self) -> u64 {
        if self.changed_ms > 0 {
            return self.changed_ms;
        }
        let stamp = self.session_id.split('-').next().unwrap_or("");
        u64::from_str_radix(stamp, 36).ok().filter(|ms| (1_600_000_000_000..4_000_000_000_000).contains(ms)).unwrap_or(0)
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Writes a file so that a power cut leaves the old one or the new one, never half of it.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("json.tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&tmp, path)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum OutboxKind {
    Paper {
        text: Option<String>,
        intent: Option<String>,
        live_rev: String,
        png_file: Option<String>,
        /// Who the note is for, the page it is on, and the name it is sent under.
        #[serde(default)]
        host: String,
        #[serde(default)]
        page_id: String,
        #[serde(default)]
        send_id: String,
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

/// A note on its way into the outbox.
#[derive(Default)]
pub struct NoteToKeep<'a> {
    pub text: Option<&'a str>,
    pub png: Option<&'a [u8]>,
    pub intent: Option<&'a str>,
    pub live_rev: &'a str,
    pub host: &'a str,
    pub page_id: &'a str,
    pub send_id: &'a str,
}

#[derive(Clone)]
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

    fn paper_pages_dir(&self) -> PathBuf {
        self.drafts_dir().join("paper-pages")
    }

    fn safe_page_filename(id: &str) -> String {
        let safe: String = id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let stem = if safe.is_empty() { "page" } else { &safe };
        format!("{stem}.json")
    }

    fn write_paper_page_file(&self, page: &PaperPage) -> bool {
        let dir = self.paper_pages_dir();
        let _ = fs::create_dir_all(&dir);
        serde_json::to_vec(page).is_ok_and(|raw| write_whole(&dir.join(Self::safe_page_filename(&page.id)), &raw).is_ok())
    }

    fn write_paper_pages_index(&self, pages: &[PaperPage]) {
        let path = self.paper_pages_dir().join("index.json");
        let ids: Vec<&str> = pages.iter().map(|p| p.id.as_str()).collect();
        let Ok(raw) = serde_json::to_vec(&ids) else { return };
        if fs::read(&path).ok().as_deref() != Some(&raw[..]) {
            let _ = write_whole(&path, &raw);
        }
    }

    /// Writes the pages that changed since the last time, each to a file of its own.
    /// A page that could not be written stays marked, so the next save tries again.
    pub fn save_paper_pages(&self, pages: &mut [PaperPage]) {
        let dir = self.paper_pages_dir();
        let _ = fs::create_dir_all(&dir);
        for page in pages.iter_mut() {
            if page.unsaved || !dir.join(Self::safe_page_filename(&page.id)).exists() {
                page.unsaved = !self.write_paper_page_file(page);
            }
        }
        self.write_paper_pages_index(pages);
    }

    /// The number for a new page: above every page there is, also above files that could not be read,
    /// so a new page never takes the place of an old one.
    pub fn next_paper_page_number(&self, pages: &[PaperPage]) -> usize {
        let number = |name: &str| name.strip_prefix("page-").and_then(|n| n.parse::<usize>().ok());
        let on_disk = fs::read_dir(self.paper_pages_dir()).into_iter().flatten().flatten().filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            number(name.split('.').next().unwrap_or(""))
        });
        pages.iter().filter_map(|p| number(&p.id)).chain(on_disk).max().unwrap_or(0).max(pages.len()) + 1
    }

    pub fn load_paper_pages(&self) -> Vec<PaperPage> {
        let dir = self.paper_pages_dir();
        let idx_path = dir.join("index.json");
        if let Ok(raw_idx) = fs::read_to_string(&idx_path) {
            if let Ok(ids) = serde_json::from_str::<Vec<String>>(&raw_idx) {
                let mut loaded = Vec::with_capacity(ids.len());
                for id in ids {
                    let p = dir.join(Self::safe_page_filename(&id));
                    if let Ok(raw_pg) = fs::read_to_string(&p) {
                        if let Ok(pg) = serde_json::from_str::<PaperPage>(&raw_pg) {
                            loaded.push(pg);
                        }
                    }
                }
                if !loaded.is_empty() {
                    return loaded;
                }
            }
        }

        // One-time seamless migration from legacy monolithic paper_pages.json -> per-page files
        // (keeps legacy paper_pages.json intact on disk as an automatic backup).
        let legacy_path = self.drafts_dir().join("paper_pages.json");
        if let Ok(raw) = fs::read_to_string(&legacy_path) {
            if let Ok(list) = serde_json::from_str::<Vec<PaperPage>>(&raw) {
                if !list.is_empty() {
                    for pg in &list {
                        self.write_paper_page_file(pg);
                    }
                    self.write_paper_pages_index(&list);
                    return list;
                }
            }
        }
        // Migrate legacy single paper strokes + replies into Page 1
        let strokes = self.load_strokes("paper");
        let replies = self.load_paper_replies();
        let sent_count = if replies.is_empty() { 0 } else { strokes.len() };
        vec![PaperPage { strokes, replies, sent_count, ..PaperPage::blank(1) }]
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
        now_ms() / 1000
    }

    pub fn enqueue_paper(&self, note: NoteToKeep) -> Result<OutboxItem, String> {
        let NoteToKeep { text, png, intent, live_rev, host, page_id, send_id } = note;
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
                host: host.to_string(),
                page_id: page_id.to_string(),
                send_id: if send_id.is_empty() { format!("{id}-{}", now_ms()) } else { send_id.to_string() },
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

    // ---- Small named text files (Today cache, wallpaper position) ----
    pub fn load_text(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.drafts_dir().join(name)).ok()
    }

    pub fn load_blob(&self, name: &str) -> Option<Vec<u8>> {
        fs::read(self.drafts_dir().join(name)).ok().filter(|b| !b.is_empty())
    }

    /// Keeps a small file under the drafts. Nothing in it means it can go.
    pub fn save_blob(&self, name: &str, bytes: &[u8]) {
        let dir = self.drafts_dir();
        if bytes.is_empty() {
            let _ = fs::remove_file(dir.join(name));
            return;
        }
        let tmp = dir.join(format!("{name}.tmp"));
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(&tmp, dir.join(name));
        }
    }

    pub fn save_text(&self, name: &str, text: &str) {
        let dir = self.drafts_dir();
        let _ = fs::create_dir_all(&dir);
        let tmp = dir.join(format!("{name}.tmp"));
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, dir.join(name));
        }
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
