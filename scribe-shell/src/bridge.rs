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

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct TodayEvent {
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct TodayWeather {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub temp: String,
    #[serde(default)]
    pub short: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct TodayThread {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub messages: usize,
}

/// A page an agent built that waits on the review desk.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct TodayReview {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub version: u32,
}

impl TodayReview {
    pub fn is_new(&self) -> bool {
        self.state == "new"
    }

    /// "modesty" -> "Modesty"; an unnamed sender is "An agent".
    pub fn sender(&self) -> String {
        let mut chars = self.source.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => "An agent".to_string(),
        }
    }
}

/// One page on the Desk: `/api/review` on the bridge.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct DeskItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub source: String,
    #[serde(default, rename = "sessionTitle")]
    pub session_title: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub version: u32,
    #[serde(default, rename = "versionCount")]
    pub version_count: u32,
    #[serde(default)]
    pub verdict: String,
    #[serde(default)]
    pub time: String,
}

impl DeskItem {
    pub fn is_new(&self) -> bool {
        self.state == "new"
    }

    pub fn is_answered(&self) -> bool {
        self.state == "answered"
    }

    pub fn sender(&self) -> String {
        let mut chars = self.source.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => "An agent".to_string(),
        }
    }

    pub fn verdict_label(&self) -> &'static str {
        match self.verdict.as_str() {
            "approved" => "Approved",
            "changes" => "Changes asked",
            _ => "Replied",
        }
    }

    /// The oldest draft the bridge still keeps.
    pub fn oldest_kept(&self) -> u32 {
        (self.version + 1).saturating_sub(self.version_count.max(1)).max(1)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct DeskList {
    #[serde(default)]
    pub items: Vec<DeskItem>,
    #[serde(default, rename = "currentId")]
    pub current_id: String,
    #[serde(default)]
    pub unread: usize,
    #[serde(default)]
    pub open: usize,
}

impl DeskList {
    /// Stand-in desk for the simulator.
    pub fn sample() -> Self {
        let it = |id: &str, title: &str, source: &str, thread: &str, state: &str, version: u32, kept: u32, verdict: &str, time: &str| DeskItem {
            id: id.into(), title: title.into(), source: source.into(), session_title: thread.into(), state: state.into(),
            version, version_count: kept, verdict: verdict.into(), time: time.into(),
        };
        Self {
            items: vec![
                it("a", "Quarter-end forecast, second draft", "modesty", "Forecast for Dana", "new", 3, 3, "", "5:12 AM"),
                it("c", "Installer release notes", "modesty", "Public release prep", "new", 1, 1, "", "4:48 AM"),
                it("b", "Showcase page layout", "hermes", "Showcase step 6", "seen", 2, 2, "", "Yesterday"),
                it("d", "Poster: three color sheets", "modesty", "Poster art", "seen", 1, 1, "", "Yesterday"),
                it("e", "Desk concept for the Scribe", "modesty", "Archanum", "answered", 4, 4, "approved", "Dec 24"),
                it("f", "Engine speed chart", "hermes", "Benchmarks", "answered", 1, 1, "replied", "Dec 24"),
            ],
            current_id: "a".into(),
            unread: 2,
            open: 4,
        }
    }
}

/// What `/api/review/open` answers with.
pub struct DeskOpened {
    pub page: LivePageMeta,
    pub viewing: u32,
    pub list: DeskList,
}

/// What Home and the sleep cover show: `/api/today` on the bridge.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct TodaySnapshot {
    #[serde(default)]
    pub date: String,
    #[serde(default, rename = "dateLabel")]
    pub date_label: String,
    #[serde(default, rename = "tomorrowLabel")]
    pub tomorrow_label: String,
    #[serde(default)]
    pub stale: bool,
    #[serde(default)]
    pub refreshing: bool,
    #[serde(default, rename = "agentOk")]
    pub agent_ok: bool,
    #[serde(default)]
    pub weather: Vec<TodayWeather>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub events: Vec<TodayEvent>,
    #[serde(default)]
    pub priorities: Vec<String>,
    #[serde(default)]
    pub waiting: Vec<String>,
    #[serde(default)]
    pub tomorrow: Vec<TodayEvent>,
    #[serde(default)]
    pub overnight: Vec<TodayThread>,
    #[serde(default)]
    pub reviews: Vec<TodayReview>,
}

impl TodaySnapshot {
    /// Equal apart from the bridge's own progress flags.
    pub fn same_content(&self, other: &TodaySnapshot) -> bool {
        let mut a = self.clone();
        let mut b = other.clone();
        a.stale = false;
        a.refreshing = false;
        b.stale = false;
        b.refreshing = false;
        a == b
    }

    /// Made-up day for the simulator screenshots.
    pub fn sample() -> Self {
        let ev = |time: &str, title: &str| TodayEvent { time: time.into(), title: title.into() };
        let th = |title: &str, time: &str, messages: usize| TodayThread { title: title.into(), time: time.into(), messages };
        Self {
            date: String::new(),
            date_label: "Friday, December 25".into(),
            tomorrow_label: "Saturday, December 26".into(),
            agent_ok: true,
            weather: vec![TodayWeather { name: "Today".into(), temp: "54°F".into(), short: "Mostly sunny".into() }],
            summary: "A quiet holiday. Two reviews are waiting, and the quarter-end forecast is due Monday.".into(),
            events: vec![
                ev("9:30 AM", "Family breakfast"),
                ev("1:00 PM", "Call with Dana about the forecast"),
                ev("6:00 PM", "Dinner with the neighbors"),
            ],
            priorities: vec![
                "Read the draft forecast and mark it up".into(),
                "Reply to the auditors about the Q3 trial balance".into(),
                "Pick the outfit for the new character".into(),
            ],
            waiting: vec![
                "Approve the installer release".into(),
                "Decide the rule for site previews".into(),
            ],
            tomorrow: vec![ev("10:00 AM", "Review the week with Modesty"), ev("3:00 PM", "Dentist")],
            overnight: vec![
                th("Showcase step 6: first draft built", "5:12 AM", 14),
                th("Nightly benchmark sweep finished", "3:40 AM", 9),
                th("Morning edition printed", "5:30 AM", 3),
            ],
            reviews: vec![
                TodayReview { id: "a".into(), title: "Quarter-end forecast, second draft".into(), source: "modesty".into(), time: "5:12 AM".into(), state: "new".into(), version: 2 },
                TodayReview { id: "b".into(), title: "Showcase page layout".into(), source: "hermes".into(), time: "Yesterday".into(), state: "seen".into(), version: 1 },
            ],
            ..Self::default()
        }
    }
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
            "primary" => "Primary".to_string(),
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

/// A page of which the bridge keeps a copy, and what it read there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeptPage {
    pub id: String,
    #[serde(default)]
    pub rev: String,
    #[serde(default)]
    pub read: bool,
    #[serde(default)]
    pub text: Vec<KeptText>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeptText {
    pub y: i32,
    pub text: String,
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

#[derive(Debug, Clone, Default, Deserialize)]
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

/// One style of the proofs that are being made from a sketch.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ArtProof {
    pub style: String,
    #[serde(default)]
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ArtRound {
    pub round: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub proofs: Vec<ArtProof>,
}

/// What should happen to a picture: the cut-out around the spot, the spot in it, and the wish.
pub struct ArtChange<'a> {
    pub cut: &'a [u8],
    /// Nothing means the whole picture.
    pub mask: Option<&'a [u8]>,
    /// The cut-out with the circle on it.
    pub marked: Option<&'a [u8]>,
    pub want: &'a str,
    /// The owner drew into the picture.
    pub marks: bool,
    /// Where in the cut-out the spot is: "the middle", "the top left".
    pub place: &'a str,
    /// The title of the whole picture. It names what it shows and its style: "Cat at a window, ink".
    pub title: &'a str,
}

fn png_url(bytes: &[u8]) -> serde_json::Value {
    json!(png_text(bytes))
}

pub fn png_text(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

pub struct BridgeClient {
    active_base: Option<String>,
}

#[derive(Debug, Clone)]
pub enum PaperStreamEvent {
    Status(String),
    Ocr { text: String, mode: String },
    Delta(String),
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
        send_id: &str,
    ) -> Result<SendReply, String> {
        self.send_note_with_origin(cfg, session_id, text, png_bytes, intent, live_rev, None, send_id)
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
        send_id: &str,
    ) -> Result<SendReply, String> {
        let is_live = matches!(intent, Some("build") | Some("redline") | Some("page-reply"))
            || origin.is_some_and(LivePageOrigin::is_present);
        let mut body = json!({
            "source": if is_live { "live-page" } else { "paper" }
        });
        if !send_id.is_empty() {
            body["sendId"] = json!(send_id);
        }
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

    /// Streams a Paper note via NDJSON (`stream: "ndjson"`), invoking `on_event` for every live
    /// status transition and text delta while returning the final `SendReply` when complete.
    /// Gracefully falls back if an older bridge returns a single non-streaming JSON `SendReply`.
    pub fn send_note_stream<F>(
        &mut self,
        cfg: &ShellConfig,
        session_id: &str,
        text: Option<&str>,
        png_bytes: Option<&[u8]>,
        intent: Option<&str>,
        send_id: &str,
        cancel: &std::sync::atomic::AtomicBool,
        mut on_event: F,
    ) -> Result<SendReply, String>
    where
        F: FnMut(PaperStreamEvent),
    {
        let mut body = json!({
            "source": "paper",
            "stream": "ndjson",
            "sendId": send_id
        });
        if !session_id.is_empty() {
            body["sessionId"] = json!(session_id);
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

        let base = self.resolve_base(cfg)?;
        let url = format!("{base}/api/send");
        let body_bytes = body.to_string().into_bytes();
        let mut hdrs = vec![
            ("accept", "application/x-ndjson, application/json"),
            ("content-type", "application/json"),
            ("x-diary-remote-key", cfg.effective_remote_key()),
        ];
        if let Some(agent) = cfg.active_agent_header() {
            hdrs.push(("x-hermes-agent", agent));
        }

        let mut final_reply: Option<SendReply> = None;
        let mut stream_err: Option<String> = None;
        let mut streamed_text = String::new();
        let mut meta_session_id = session_id.to_string();

        let status = http::request_stream_lines(
            "POST",
            &url,
            &hdrs,
            Some(&body_bytes),
            240,
            cancel,
            |line| {
                let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
                    return;
                };
                if let Some(kind) = val.get("type").and_then(|v| v.as_str()) {
                    match kind {
                        "meta" => {
                            if let Some(sid) = val.get("sessionId").and_then(|v| v.as_str()) {
                                if !sid.is_empty() {
                                    meta_session_id = sid.to_string();
                                }
                            }
                        }
                        "status" => {
                            if let Some(msg) = val.get("text").and_then(|v| v.as_str()) {
                                if !msg.trim().is_empty() {
                                    on_event(PaperStreamEvent::Status(msg.trim().to_string()));
                                }
                            }
                        }
                        "ocr" => {
                            let txt = val
                                .get("text")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .trim()
                                .to_string();
                            let mode = val
                                .get("mode")
                                .and_then(|v| v.as_str())
                                .unwrap_or("text")
                                .to_string();
                            if !txt.is_empty() {
                                on_event(PaperStreamEvent::Ocr { text: txt, mode });
                            }
                        }
                        "delta" => {
                            if let Some(chunk) = val.get("text").and_then(|v| v.as_str()) {
                                if !chunk.is_empty() {
                                    streamed_text.push_str(chunk);
                                    on_event(PaperStreamEvent::Delta(chunk.to_string()));
                                }
                            }
                        }
                        "done" => {
                            if let Ok(reply) = serde_json::from_value::<SendReply>(val) {
                                final_reply = Some(reply);
                            }
                        }
                        "error" => {
                            let msg = val
                                .get("error")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Send failed")
                                .to_string();
                            stream_err = Some(msg);
                        }
                        _ => {}
                    }
                } else if let Ok(reply) = serde_json::from_value::<SendReply>(val) {
                    // Legacy non-streaming JSON SendReply fallback
                    final_reply = Some(reply);
                }
            },
        )
        .map_err(|e| {
            if e != "cancelled" {
                self.active_base = None;
            }
            e
        })?;

        if let Some(err) = stream_err {
            return Err(err);
        }
        if let Some(reply) = final_reply {
            if !reply.ok {
                return Err(if reply.error.is_empty() {
                    format!("Send failed (HTTP {status})")
                } else {
                    reply.error
                });
            }
            return Ok(reply);
        }
        if status >= 200 && status < 300 && !streamed_text.trim().is_empty() {
            return Ok(SendReply {
                ok: true,
                text: streamed_text,
                session_id: meta_session_id,
                ..Default::default()
            });
        }
        Err(format!("Empty stream response (HTTP {status})"))
    }

    /// Gives the bridge a copy of a page.
    pub fn put_paper_page(&mut self, cfg: &ShellConfig, rev: &str, page: &crate::storage::PaperPage) -> Result<(), String> {
        let val = self.call_json(cfg, "PUT", &format!("/api/paper/pages/{}", page.id), Some(&json!({ "rev": rev, "page": page })), 30)?;
        Self::said_ok(&val)
    }

    /// The pages the bridge has a copy of, with what is written on them.
    pub fn list_paper_pages(&mut self, cfg: &ShellConfig) -> Result<Vec<KeptPage>, String> {
        let mut val = self.call_json(cfg, "GET", "/api/paper/pages", None, 15)?;
        Self::said_ok(&val)?;
        serde_json::from_value(val["pages"].take()).map_err(|e| e.to_string())
    }

    fn said_ok(val: &serde_json::Value) -> Result<(), String> {
        if val["ok"] == true {
            return Ok(());
        }
        Err(val["error"].as_str().unwrap_or("The bridge does not know this request").to_string())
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
        self.download(cfg, &match art_id {
            Some(id) if !id.is_empty() => format!("/api/art/image?id={id}"),
            _ => "/api/art/image".to_string(),
        })
    }

    /// Fetches one picture.
    fn download(&mut self, cfg: &ShellConfig, path: &str) -> Result<Vec<u8>, String> {
        let base = self.resolve_base(cfg)?;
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

    /// A call to the Art screen's routes. An answer that says no becomes an error in words.
    fn art_call(&mut self, cfg: &ShellConfig, method: &str, path: &str, body: Option<serde_json::Value>, timeout: u64) -> Result<serde_json::Value, String> {
        let val = self.call_json(cfg, method, path, body.as_ref(), timeout)?;
        if val.get("ok").and_then(|v| v.as_bool()) == Some(true) {
            return Ok(val);
        }
        Err(val.get("error").and_then(|v| v.as_str()).filter(|v| !v.is_empty()).unwrap_or("The bridge did not understand this").to_string())
    }

    /// A call to the Story screen's routes.
    pub fn story_call(&mut self, cfg: &ShellConfig, method: &str, path: &str, body: Option<serde_json::Value>, timeout: u64) -> Result<serde_json::Value, String> {
        self.art_call(cfg, method, path, body, timeout)
    }

    pub fn story_picture(&mut self, cfg: &ShellConfig, path: &str) -> Result<Vec<u8>, String> {
        self.download(cfg, path)
    }

    pub fn art_proofs_start(&mut self, cfg: &ShellConfig, sketch: Option<&[u8]>, say: &str, first: &str) -> Result<ArtRound, String> {
        let mut body = json!({ "say": say, "first": first });
        if let Some(png) = sketch {
            body["sketchDataUrl"] = png_url(png);
        }
        let val = self.art_call(cfg, "POST", "/api/art/proofs", Some(body), 30)?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn art_proofs(&mut self, cfg: &ShellConfig, round: &str) -> Result<ArtRound, String> {
        let val = self.art_call(cfg, "GET", &format!("/api/art/proofs?round={round}"), None, 10)?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn art_proofs_stop(&mut self, cfg: &ShellConfig, round: &str) {
        let _ = self.art_call(cfg, "POST", "/api/art/proofs/stop", Some(json!({ "round": round })), 10);
    }

    pub fn art_proof(&mut self, cfg: &ShellConfig, round: &str, style: &str) -> Result<Vec<u8>, String> {
        self.download(cfg, &format!("/api/art/proof?round={round}&style={style}"))
    }

    /// Puts an opened proof into the gallery.
    pub fn art_keep(&mut self, cfg: &ShellConfig, round: &str, style: &str) -> Result<ArtworkMeta, String> {
        let val = self.art_call(cfg, "POST", "/api/art/keep", Some(json!({ "round": round, "style": style })), 30)?;
        serde_json::from_value(val.get("artwork").cloned().unwrap_or_default()).map_err(|e| e.to_string())
    }

    /// Reads handwriting from a picture of it.
    pub fn art_read(&mut self, cfg: &ShellConfig, note: &[u8]) -> Result<String, String> {
        let val = self.art_call(cfg, "POST", "/api/art/read", Some(json!({ "noteDataUrl": png_url(note) })), 60)?;
        Ok(val.get("text").and_then(|v| v.as_str()).unwrap_or("").trim().to_string())
    }

    /// Changes a cut-out of the picture. Returns the new cut-out.
    pub fn art_change(&mut self, cfg: &ShellConfig, change: &ArtChange) -> Result<Vec<u8>, String> {
        let mut body = json!({ "cutDataUrl": png_url(change.cut), "want": change.want, "marks": change.marks, "whole": change.mask.is_none(), "place": change.place, "title": change.title });
        if let Some(mask) = change.mask {
            body["maskDataUrl"] = png_url(mask);
        }
        if let Some(marked) = change.marked {
            body["markedDataUrl"] = png_url(marked);
        }
        let val = self.art_call(cfg, "POST", "/api/art/change", Some(body), 170)?;
        let url = val.get("cutDataUrl").and_then(|v| v.as_str()).unwrap_or("");
        let b64 = url.split_once("base64,").map(|(_, b)| b).unwrap_or("");
        base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())
    }

    /// Puts a finished page into the gallery.
    pub fn art_page(&mut self, cfg: &ShellConfig, page: &[u8], title: &str) -> Result<ArtworkMeta, String> {
        let body = json!({ "pageDataUrl": png_url(page), "title": title, "prompt": title });
        let val = self.art_call(cfg, "POST", "/api/art/page", Some(body), 60)?;
        serde_json::from_value(val.get("artwork").cloned().unwrap_or_default()).map_err(|e| e.to_string())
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

    /// Puts a desk page on the Live Page and marks it seen.
    pub fn review_open(&mut self, cfg: &ShellConfig, id: &str, version: Option<u32>) -> Result<DeskOpened, String> {
        let mut body = json!({ "id": id });
        if let Some(v) = version {
            body["version"] = json!(v);
        }
        let val = self.call_json(cfg, "POST", "/api/review/open", Some(&body), 30)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Could not open the page").to_string());
        }
        let page = serde_json::from_value(val.get("page").cloned().unwrap_or_default()).map_err(|e| e.to_string())?;
        let viewing = val.get("viewing").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let list = serde_json::from_value(val).map_err(|e| e.to_string())?;
        Ok(DeskOpened { page, viewing, list })
    }

    fn desk_call(&mut self, cfg: &ShellConfig, method: &str, path: &str, body: Option<&serde_json::Value>) -> Result<DeskList, String> {
        let val = self.call_json(cfg, method, path, body, 10)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("The desk did not answer").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    pub fn desk_list(&mut self, cfg: &ShellConfig) -> Result<DeskList, String> {
        self.desk_call(cfg, "GET", "/api/review", None)
    }

    pub fn review_verdict(&mut self, cfg: &ShellConfig, id: &str, verdict: &str) -> Result<DeskList, String> {
        self.desk_call(cfg, "POST", "/api/review/verdict", Some(&json!({ "id": id, "verdict": verdict })))
    }

    pub fn review_dismiss(&mut self, cfg: &ShellConfig, id: &str) -> Result<DeskList, String> {
        self.desk_call(cfg, "POST", "/api/review/dismiss", Some(&json!({ "id": id })))
    }

    pub fn today_snapshot(&mut self, cfg: &ShellConfig) -> Result<TodaySnapshot, String> {
        let val = self.call_json(cfg, "GET", "/api/today", None, 8)?;
        if val.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(val.get("error").and_then(|e| e.as_str()).unwrap_or("Today failed").to_string());
        }
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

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

    /// Words about a topic, and a title for them.
    pub fn games_words(&mut self, cfg: &ShellConfig, topic: &str) -> Result<(String, Vec<String>), String> {
        let val = self.art_call(cfg, "POST", "/api/games/words", Some(json!({ "topic": topic })), 60)?;
        let words = serde_json::from_value(val.get("words").cloned().unwrap_or_default()).map_err(|e| e.to_string())?;
        Ok((val["title"].as_str().unwrap_or(topic).to_string(), words))
    }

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
