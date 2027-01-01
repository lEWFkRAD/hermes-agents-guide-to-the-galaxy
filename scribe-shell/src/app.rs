use crate::bridge::{
    ArtworkMeta, BridgeClient, BuilderPageSummary, DeployedArtifact, DesktopHostMeta,
    ExcelFileEntry, FleetHostMeta, FleetOpsSnapshot, LivePageOrigin, MangaChapterSummary,
    MangaSeriesSummary, NewspaperEdition, PaperAttachmentMeta, PaperHostFile, PaperStreamEvent,
    ReaderDoc, ReaderFileEntry, SendReply, SessionSummary, Workbook, WorkbookSummary,
};
use crate::games::{GameCommand, GamesState};
use crate::config::{
    adjust_frontlight, frontlight_percent, read_battery_percent, read_clock_hhmm, read_frontlight,
    read_wifi_radio, set_wifi_radio, write_frontlight, ShellConfig,
};
use crate::fb::{
    Canvas, Display, Rect, Waveform, BLACK, DARK_GRAY, KEY_EDGE, LIGHT_BG, MID_GRAY, PANEL, RULE_GRAY, WHITE,
};
use crate::font::Fonts;
use crate::input::{InputEvent, PenTool};
use crate::keyboard::{KeyboardAction, OnScreenKeyboard};
use crate::storage::{LocalStore, NoteToKeep, OutboxItem, OutboxKind, PaperAttachment, PaperPage, PaperReply};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Instant;

mod art;
mod desk;
mod guess;
mod outbox;
mod pages;
mod story;
mod today;

pub use art::{ArtKey, ArtState};
pub use guess::{GuessKey, GuessState};
pub use pages::PagesKey;
pub use story::{StoryKey, StoryState};

const NOUS_SLEEP_SEAL_PNG: &[u8] = include_bytes!("../assets/nous-sleep-seal.png");
const HOME_ART_PNG: &[u8] = include_bytes!("../assets/home-art.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Paper,
    PaperFiles,
    PaperPages,
    Reader,
    ReaderFiles,
    MangaSeries,
    MangaChapters,
    MangaPage,
    Newspaper,
    Desk,
    Builder,
    BuilderPages,
    BuilderCode,
    Sheets,
    SheetFiles,
    Art,
    FleetOps,
    GamesHub,
    GamePlay,
    Story,
    Guess,
    ChatList,
    ChatView,
    Reply,
    Gallery,
    XFeed,
    RemoteDesktop,
    Outbox,
    Settings,
    PinLock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopClickMode {
    Click,
    RightClick,
    DoubleClick,
}

impl DesktopClickMode {
    pub fn label(self) -> &'static str {
        match self {
            DesktopClickMode::Click => "Click",
            DesktopClickMode::RightClick => "R-Click",
            DesktopClickMode::DoubleClick => "2xClick",
        }
    }

    pub fn api_action(self) -> &'static str {
        match self {
            DesktopClickMode::Click => "click",
            DesktopClickMode::RightClick => "right_click",
            DesktopClickMode::DoubleClick => "double_click",
        }
    }

    pub fn next(self) -> Self {
        match self {
            DesktopClickMode::Click => DesktopClickMode::RightClick,
            DesktopClickMode::RightClick => DesktopClickMode::DoubleClick,
            DesktopClickMode::DoubleClick => DesktopClickMode::Click,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopRotation {
    Portrait,
    LandscapeCw,
    LandscapeCcw,
}

impl DesktopRotation {
    pub fn label(self) -> &'static str {
        match self {
            DesktopRotation::Portrait => "Rot 0°",
            DesktopRotation::LandscapeCw => "Rot 90°",
            DesktopRotation::LandscapeCcw => "Rot 270°",
        }
    }

    pub fn next(self) -> Self {
        match self {
            DesktopRotation::Portrait => DesktopRotation::LandscapeCw,
            DesktopRotation::LandscapeCw => DesktopRotation::LandscapeCcw,
            DesktopRotation::LandscapeCcw => DesktopRotation::Portrait,
        }
    }

    pub fn is_landscape(self) -> bool {
        !matches!(self, DesktopRotation::Portrait)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitAction {
    None,
    #[allow(dead_code)]
    LaunchKoreader,
    ExitToKindle,
    Reboot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub points: Vec<(i32, i32, i32)>, // (canvas_x, canvas_y, thickness)
    pub color: u8,
}

#[derive(Debug, Clone)]
pub struct FeedPost {
    pub handle: String,
    pub text: String,
}

fn parse_feed(raw: &str) -> Vec<FeedPost> {
    let mut posts = Vec::new();
    for chunk in raw.split("---") {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }
        let mut lines = chunk.lines();
        let first = lines.next().unwrap_or("").trim().to_string();
        let rest = lines.collect::<Vec<_>>().join("
").trim().to_string();
        if first.is_empty() && rest.is_empty() {
            continue;
        }
        if first.starts_with('@') {
            posts.push(FeedPost { handle: first, text: rest });
        } else if rest.is_empty() {
            posts.push(FeedPost { handle: "@x.com".to_string(), text: first });
        } else {
            posts.push(FeedPost { handle: "@x.com".to_string(), text: format!("{first}
{rest}") });
        }
    }

    posts
}

#[derive(Debug, Clone, Copy)]
pub struct CanvasView {
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
}

impl Default for CanvasView {
    fn default() -> Self {
        Self { zoom: 1.0, pan_x: 0.0, pan_y: 0.0 }
    }
}

impl CanvasView {
    pub fn reset(&mut self) {
        self.zoom = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
    }

    pub fn screen_to_world(&self, crect: Rect, sx: i32, sy: i32) -> (i32, i32) {
        let wx = (self.pan_x + (sx - crect.x) as f32 / self.zoom).round() as i32;
        let wy = (self.pan_y + (sy - crect.y) as f32 / self.zoom).round() as i32;
        (wx, wy)
    }

    pub fn world_to_screen(&self, crect: Rect, wx: i32, wy: i32) -> (i32, i32) {
        let sx = crect.x + ((wx as f32 - self.pan_x) * self.zoom).round() as i32;
        let sy = crect.y + ((wy as f32 - self.pan_y) * self.zoom).round() as i32;
        (sx, sy)
    }

    pub fn zoom_by(&mut self, crect: Rect, factor: f32) {
        let old_zoom = self.zoom;
        let new_zoom = (old_zoom * factor).clamp(0.5, 3.0);
        if (new_zoom - old_zoom).abs() < 0.01 {
            return;
        }
        let cx_world = self.pan_x + (crect.w as f32 * 0.5) / old_zoom;
        let cy_world = self.pan_y + (crect.h as f32 * 0.5) / old_zoom;
        self.zoom = new_zoom;
        self.pan_x = (cx_world - (crect.w as f32 * 0.5) / new_zoom).clamp(-1200.0, 3200.0);
        self.pan_y = (cy_world - (crect.h as f32 * 0.5) / new_zoom).clamp(-600.0, 40000.0);
    }

    pub fn pan_by_screen(&mut self, dx: i32, dy: i32) {
        self.pan_x = (self.pan_x - dx as f32 / self.zoom).clamp(-1200.0, 3200.0);
        self.pan_y = (self.pan_y - dy as f32 / self.zoom).clamp(-600.0, 40000.0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuilderTool {
    Pen,
    Box,
    Split2,
    Line,
    Circle,
    Label,
    Erase,
}

#[derive(Debug, Clone)]
pub struct BuilderLabel {
    pub x: i32,
    pub y: i32,
    pub text: String,
}

#[derive(Debug, Clone, Copy)]
pub enum KeyboardTarget {
    StoryHero,
    StoryWords,
    GuessWord,
    GamesOwnTopic,
    PaperType,
    PaperFileSearch,
    PaperPageSearch,
    BuilderPrompt,
    BuilderLabel,
    BuilderSaveName,
    NewspaperTopics,
    NewspaperPrompt,
    SheetEditCell,
    SheetEditCitation,
    SheetPrompt,
    SheetNewTitle,
    SheetFileSearch,
    ArtSay,
    ArtWish,
    ReaderSearch,
    ReaderArxiv,
    ReaderAsk,
    MangaSearch,
    MangaJumpChapter,
    FleetDispatch,
    DesktopType,
    GamesAiConnectionsTheme,
    GamesAiCrosswordTheme,
    SettingBridgeUrl,
    SettingOnyxUrl,
    SettingLanUrl,
    SettingRemoteKey,
    SettingPinCode,
}

#[derive(Debug, Clone)]
struct HitButton {
    rect: Rect,
    action: BtnAction,
}

#[derive(Debug, Clone)]
enum BtnAction {
    GoHome,
    RefreshToday,
    /// A line of the Today page, and the heading it stands under.
    Discuss(String, &'static str),
    OpenReview(String),
    OpenDesk,
    DeskRefresh,
    DeskDismiss(String),
    DeskApprove,
    DeskVersion(u32),
    DeskNext,
    DeskToggleMore,
    ToggleFollowAgent,
    OpenNewPaper,
    OpenReader,
    OpenManga,
    OpenNewspaper,
    OpenCurrentPage,
    OpenSheets,
    OpenArtStudio,
    OpenFleetOps,
    OpenGames,
    OpenChatHistory,
    OpenXFeed,
    OpenRemoteDesktop,
    DesktopRefresh,
    DesktopRotate,
    DesktopNextHost,
    DesktopCycleClickMode,
    DesktopScrollUp,
    DesktopScrollDown,
    DesktopOpenKeyboard,
    DesktopToggleKeys,
    DesktopToggleAuto,
    DesktopKey(String),
    ArtSetHome,
    CloseQuickShade,
    QuickShadeLightDelta(i32),
    QuickShadeLightMax,
    QuickShadeToggleWifi,
    QuickShadeToggleAirGap,
    FeedScrollUp,
    FeedScrollDown,
    FeedRefresh,
    OpenSettings,
    OpenMorningBrief,
    // Fleet Host Dropdown
    OpenHostDropdown,
    CloseHostDropdown,
    SelectHost(String, String),
    // Paper (multi-page, each page = its own conversation session)
    PaperNew,
    PaperPrevPage,
    PaperNextPage,
    PaperUndo,
    PaperClear,
    PaperOpenFiles,
    PaperSearchFiles,
    PaperAttachFilePath(String),
    PaperBackFromFiles,
    PaperAttachmentPrevPage(usize),
    PaperAttachmentNextPage(usize),
    PaperAttachmentRemove(usize),
    PaperChat,
    PaperType,
    PaperActions,
    PaperSend,
    PaperCancel,
    PaperJumpBottom,
    PaperReplyExpand,
    // Curated Newspaper
    NewsRefresh,
    NewsTopics,
    NewsUndo,
    NewsClear,
    NewsPrompt,
    NewsApply,
    // Builder (Multi-Format Build & Deployed Artifacts)
    BuilderNewPage,
    BuilderSelectTool(BuilderTool),
    BuilderUndo,
    BuilderClear,
    BuilderOpenCode,
    BuilderDeployCurrent,
    BuilderPrompt,
    BuilderPromptKeyboard,
    BuilderPromptUndo,
    BuilderPromptClear,
    BuilderPromptCancel,
    BuilderPromptSend,
    BuilderApply,
    BuilderOpenPages,
    BuilderSaveCurrent,
    BuilderTabBuild,
    BuilderTabDeployed,
    BuilderSelectPage(String),
    BuilderDeletePage(String),
    BuilderForkDeployed(String),
    BuilderUnpublishDeployed(String),
    BuilderBackToCanvas,
    CodeScrollUp,
    CodeScrollDown,
    // Excel / Sheets App (Interactive Grid + Local .xlsx Browser + Formulas + Citations + Numpad)
    SheetNew,
    SheetOpenFiles,
    SheetSearchFiles,
    SheetOpenFilePath(String),
    SheetBackToGrid,
    SheetSelectTab(usize),
    SheetSelectCell(String),
    SheetEditCell,
    SheetNumpadKey(String),
    SheetNumpadBackspace,
    SheetNumpadClear,
    SheetNumpadQwerty,
    SheetNumpadCancel,
    SheetNumpadSave,
    SheetEditCitation,
    SheetExportXlsx,
    SheetPrompt,
    SheetSendInk,
    SheetClearInk,
    SheetScrollUp,
    SheetScrollDown,
    SheetScrollLeft,
    SheetScrollRight,
    // Art
    Art(ArtKey),
    Pages(PagesKey),
    Story(StoryKey),
    Guess(GuessKey),
    // Reader (PDF / EPUB / MD / arXiv + Margin AI)
    ReaderOpenFiles,
    ReaderSearchFiles,
    ReaderFetchArxiv,
    ReaderOpenFilePath(String),
    ReaderBackToPage,
    ReaderPrevPage,
    ReaderNextPage,
    ReaderUndo,
    ReaderClear,
    ReaderAskInk,
    ReaderAskType,
    ReaderToggleDrawer,
    ReaderDrawerScrollUp,
    ReaderDrawerScrollDown,
    // Fleet Ops Mission Control
    FleetRefresh,
    FleetSelectNode(String, String),
    FleetDispatchNode(String),
    // Manga Reader (Series Shelf -> Chapters -> Full-Bleed Reader)
    MangaRefresh,
    MangaSearchBtn,
    MangaToggleSort,
    MangaShelfPrev,
    MangaShelfNext,
    MangaOpenSeries(String),
    MangaContinueSeries(String, String, usize),
    MangaBackToSeries,
    MangaBackToChapters,
    MangaChaptersPrev,
    MangaChaptersNext,
    MangaJumpBtn,
    MangaOpenChapter(String, usize),
    MangaPagePrev,
    MangaPageNext,
    MangaPrevChapter,
    MangaNextChapter,
    MangaToggleRtl,
    MangaToggleHud,
    MangaFlashRefresh,
    // Lists / overlays
    SelectSession(String),
    SelectArtwork(String),
    ReplyBackToPage,
    ReplyTypeFollowup,
    ReplyViewFullChat,
    ChatUseActive,
    ChatReplyType,
    ScrollUp,
    ScrollDown,
    // Outbox
    OpenOutbox,
    SyncOutbox,
    DeleteOutbox(String),
    // Canvas Viewport Zoom & Pan
    ViewZoomOut,
    ViewZoomReset,
    ViewZoomIn,
    // PIN Lock
    PinDigit(char),
    PinBackspace,
    PinClear,
    EditPinCode,
    ClearPinCode,
    // Settings & Hardware
    ToggleAirGap,
    WifiOn,
    WifiOff,
    LightOff,
    LightDown,
    LightUp,
    ToggleRuled,
    EditBridgeUrl,
    EditOnyxUrl,
    EditLanUrl,
    EditRemoteKey,
    TestBridge,
    EnterSleep,
    ExitToKindle,
    RebootKindle,
}

pub struct ToastState {
    pub full_text: String,
    pub char_offset: usize,
    pub last_step: Instant,
    pub created_at: Instant,
    pub finished_at: Option<Instant>,
}

struct PaperSendOutcome {
    reply: SendReply,
    downloaded_attachments: Vec<(PaperAttachmentMeta, Vec<u8>)>,
}

enum PaperJobMsg {
    Status(String),
    Ocr { text: String, mode: String },
    Delta(String),
    Finished(Result<PaperSendOutcome, String>),
}

struct PendingPaperJob {
    rx: Receiver<PaperJobMsg>,
    cancel: Arc<AtomicBool>,
    started: Instant,
    last_anim: Instant,
    last_stream_flush: Instant,
    anim_frame: usize,
    host_label: String,
    phase_label: String,
    ocr_preview: String,
    page_idx: usize,
    reply_idx: usize,
    stream_raw: String,
    committed_len: usize,
    word_count: usize,
    pending_chars: usize,
    saw_newline: bool,
    first_flush_done: bool,
    prev_reply_bot_sy: i32,
    user_panned: bool,
    stroke_watermark: usize,
    from_ink: bool,
    intent: Option<String>,
    fallback_text: Option<String>,
    fallback_png: Option<Vec<u8>>,
    send_id: String,
    initial_line: String,
}

pub struct App {
    pub cfg: ShellConfig,
    pub cfg_path: PathBuf,
    pub store: LocalStore,
    pub fonts: Fonts,
    pub bridge: BridgeClient,
    pub screen: Screen,
    pub exit_action: ExitAction,

    pub bridge_status: String,
    pub toast: Option<ToastState>,
    last_tap_at: Option<Instant>,

    // Hardware sleep & executive PIN lock state
    pub sleeping: bool,
    last_power_at: Option<Instant>,
    ignore_power_until: Option<Instant>,
    saved_frontlight: (i32, i32),
    pin_entry: String,
    pin_return_screen: Screen,

    // Fleet host selector dropdown (all Hermes agents across all machines)
    pub fleet_hosts: Vec<FleetHostMeta>,
    pub host_dropdown_open: bool,

    // Offline outbox
    pub outbox_items: Vec<OutboxItem>,

    // Multi-Page Paper (each page owns its own Hermes conversation session!)
    pub paper_pages: Vec<PaperPage>,
    pub paper_page_idx: usize,
    pub paper_strokes: Vec<Stroke>,
    pub paper_sent_count: usize,
    pub paper_replies: Vec<PaperReply>,
    pub paper_attachments: Vec<PaperAttachment>,
    paper_media_cache: HashMap<String, Canvas>,
    pub paper_files: Vec<PaperHostFile>,
    pub paper_file_query: String,
    pub paper_view: CanvasView,
    active_paper_stroke: Option<Stroke>,
    pending_pen_dirty: Option<Rect>,
    drafts_dirty_at: Option<Instant>,

    // Curated Newspaper state (AI-editable broadsheet)
    pub news_edition: Option<NewspaperEdition>,
    pub news_topics: Vec<String>,
    pub news_image: Option<Canvas>,
    pub news_strokes: Vec<Stroke>,
    pub news_view: CanvasView,
    active_news_stroke: Option<Stroke>,

    // Dedicated Multi-Format Builder (Build Artifacts vs Deployed Artifacts)
    pub live_title: String,
    pub live_revision: String,
    pub live_origin: Option<LivePageOrigin>,
    pub live_image: Option<Canvas>,
    // Remote Desktop (view & control PCs over e-ink)
    pub desktop_hosts: Vec<DesktopHostMeta>,
    pub desktop_host_idx: usize,
    pub desktop_image: Option<Canvas>,
    pub desktop_fit_rect: Rect,
    pub desktop_click_mode: DesktopClickMode,
    pub desktop_rotation: DesktopRotation,
    pub desktop_keys_open: bool,
    pub desktop_live_auto: bool,
    desktop_last_refresh: Instant,
    // Home Screen Art & Pull-Down Quick Settings Shade
    pub home_art: Option<Canvas>,
    // Today page, cycling wallpapers
    pub today: Option<crate::bridge::TodaySnapshot>,
    pub today_auto: bool,
    today_rx: Option<Receiver<Result<crate::bridge::TodaySnapshot, String>>>,
    today_next_check: Option<Instant>,
    pub wallpaper_idx: usize,
    modesty_emblem: Option<Canvas>,
    home_icons: Vec<Canvas>,
    // The Desk: pages agents built, and the one under the pen
    pub desk: Option<crate::bridge::DeskList>,
    pub desk_item: Option<crate::bridge::DeskItem>,
    pub desk_viewing: u32,
    pub desk_more: bool,
    desk_tx: mpsc::Sender<desk::DeskMsg>,
    desk_rx: Receiver<desk::DeskMsg>,
    desk_fetching: bool,
    desk_next_check: Option<Instant>,
    outbox: outbox::OutboxState,
    pages: pages::PagesState,
    pub quick_shade_open: bool,
    pub live_html_source: String,
    pub builder_strokes: Vec<Stroke>,
    pub builder_labels: Vec<BuilderLabel>,
    pub builder_tool: BuilderTool,
    builder_shape_anchor: Option<(i32, i32)>,
    builder_shape_end: Option<(i32, i32)>,
    builder_label_pos: Option<(i32, i32)>,
    pub builder_view: CanvasView,
    active_builder_stroke: Option<Stroke>,
    pub builder_prompt_pad_open: bool,
    pub builder_prompt_strokes: Vec<Stroke>,
    active_builder_prompt_stroke: Option<Stroke>,
    builder_prompt_rect: Rect,
    pub builder_pages: Vec<BuilderPageSummary>,
    pub builder_deployed: Vec<DeployedArtifact>,
    pub builder_show_deployed: bool,
    pub builder_active_page_id: Option<String>,
    pub code_scroll: usize,

    // Dedicated Excel / Sheets App (Interactive Grid + Real .xlsx Browser + Numpad + Citations + AI)
    pub sheets_list: Vec<WorkbookSummary>,
    pub sheet_files: Vec<ExcelFileEntry>,
    pub sheet_file_query: String,
    pub workbook: Option<Workbook>,
    pub sheet_selected_cell: String,
    pub sheet_row_offset: usize,
    pub sheet_col_offset: usize,
    pub sheet_numpad_open: bool,
    pub sheet_numpad_buf: String,
    pub sheet_strokes: Vec<Stroke>,
    active_sheet_stroke: Option<Stroke>,

    // Art Studio state
    pub art: ArtState,
    pub story: StoryState,
    pub guess: GuessState,

    // Chat / Reply viewer state
    pub sessions: Vec<SessionSummary>,
    pub viewer_title: String,
    pub viewer_text: String,
    pub viewer_scroll: usize,
    pub viewer_session_id: String,
    pub reply_page_updated: bool,

    // X.com Feed state
    pub feed_posts: Vec<FeedPost>,
    pub feed_scroll: i32,
    pub feed_loaded: bool,
    pub feed_auth: String,

    // Reader (PDF / EPUB / MD / arXiv + Ink Margin AI)
    pub reader_doc: Option<ReaderDoc>,
    pub reader_page: usize,
    pub reader_image: Option<Canvas>,
    pub reader_files: Vec<ReaderFileEntry>,
    pub reader_file_query: String,
    pub reader_strokes: Vec<Stroke>,
    /// Size of the page frame the reader ink was drawn in.
    reader_ink_frame: (i32, i32),
    active_reader_stroke: Option<Stroke>,
    pub reader_view: CanvasView,
    pub reader_margin_reply: String,
    pub reader_drawer_open: bool,
    pub reader_drawer_scroll: usize,

    // Fleet Ops Mission Control
    pub fleet_ops: Option<FleetOpsSnapshot>,
    pub fleet_dispatch_target: String,
    pub fleet_dispatch_reply: String,
    pub fleet_dispatch_host: String,

    // Native Offline + AI Games Arcade (8 Games!)
    pub games: GamesState,
    /// Where the pen went down on the 2048 board, and where it is now.
    game_pen: Option<((i32, i32), (i32, i32))>,
    /// The line being drawn over the letters of a Word Search.
    game_line: Vec<(i32, i32)>,
    /// Set after the shell was too busy to listen: taps made meanwhile are not meant for what is on screen now.
    pub drop_input: bool,

    // Manga Reader (Series-Sorted Library, Covers & Full-Bleed RTL Reader)
    pub manga_series: Vec<MangaSeriesSummary>,
    pub manga_query: String,
    pub manga_sort_recent: bool,
    pub manga_shelf_page: usize,
    pub manga_cover_cache: HashMap<String, Canvas>,
    pub manga_active_series: Option<MangaSeriesSummary>,
    pub manga_chapters: Vec<MangaChapterSummary>,
    pub manga_chapters_page: usize,
    pub manga_chapters_total_pages: usize,
    pub manga_chapter_id: String,
    pub manga_chapter_label: String,
    pub manga_series_title: String,
    pub manga_prev_chapter_id: String,
    pub manga_next_chapter_id: String,
    pub manga_page_num: usize,
    pub manga_page_count: usize,
    pub manga_page_image: Option<Canvas>,
    pub manga_view: CanvasView,
    pub manga_rtl: bool,
    pub manga_hud_open: bool,

    // On-screen keyboard overlay
    pub keyboard: Option<(OnScreenKeyboard, KeyboardTarget)>,

    // Dynamic layout hitboxes for current rendered frame
    buttons: Vec<HitButton>,
    canvas_rect: Rect,

    // Live terminal-style light-gray status log & looping animation at bottom of page
    pub status_log: Vec<String>,
    pending_paper_job: Option<PendingPaperJob>,
}

impl App {
    pub fn new(cfg: ShellConfig, cfg_path: PathBuf) -> Self {
        let store_root = cfg_path
            .parent()
            .unwrap_or_else(|| Path::new("/mnt/us/hermes-shell"))
            .to_path_buf();
        let store = LocalStore::new(store_root);
        let paper_pages = store.load_paper_pages();
        let paper_page_idx = paper_pages.len().saturating_sub(1);
        let first_page = paper_pages.get(paper_page_idx).cloned();
        let paper_strokes = first_page.as_ref().map(|p| p.strokes.clone()).unwrap_or_default();
        let paper_replies = first_page.as_ref().map(|p| p.replies.clone()).unwrap_or_default();
        let paper_attachments = first_page.as_ref().map(|p| p.attachments.clone()).unwrap_or_default();
        let paper_sent_count = first_page.as_ref().map(|p| p.sent_count).unwrap_or(0);
        let mut paper_media_cache = HashMap::new();
        for att in &paper_attachments {
            if !att.cache_file.is_empty() {
                if let Some(c) = store.load_paper_media_canvas(&att.cache_file) {
                    paper_media_cache.insert(att.cache_file.clone(), c);
                }
            }
        }
        let builder_strokes = store.load_strokes("builder");
        let (live_title, live_revision, live_image) = store.load_cached_live();
        let live_html_source = store.load_cached_html();
        let (news_title, news_image) = store.load_cached_newspaper();
        let game_stats = store.load_game_stats();
        let outbox_items = store.list_outbox();
        let bridge_status = if cfg.air_gap {
            "Air-Gapped".to_string()
        } else {
            "Checking…".to_string()
        };
        let default_fleet = vec![
            FleetHostMeta { id: "primary".into(), label: "Primary Bridge".into(), machine: "primary".into(), is_local: true, reachable: None },
            FleetHostMeta { id: "modesty".into(), label: "Modesty".into(), machine: "Modesty · Barbatos".into(), is_local: false, reachable: None },
        ];

        let home_art = load_home_art(&cfg_path);
        let today_cached = today::load_cached_today(&store);
        let wallpaper_idx = today::load_wallpaper_idx(&store);
        let desk_cached = desk::load_desk_cache(&store);
        let (desk_tx, desk_rx) = mpsc::channel();
        let pages_state = pages::PagesState::new(&store);
        Self {
            cfg,
            cfg_path,
            store,
            fonts: Fonts::load(),
            bridge: BridgeClient::new(),
            screen: Screen::Home,
            exit_action: ExitAction::None,
            bridge_status,
            toast: None,
            last_tap_at: None,
            sleeping: false,
            last_power_at: None,
            ignore_power_until: None,
            saved_frontlight: (0, 0),
            pin_entry: String::new(),
            pin_return_screen: Screen::Home,
            fleet_hosts: default_fleet,
            host_dropdown_open: false,
            outbox_items,
            paper_pages,
            paper_page_idx,
            paper_sent_count,
            paper_strokes,
            paper_replies,
            paper_attachments,
            paper_media_cache,
            paper_files: Vec::new(),
            paper_file_query: String::new(),
            paper_view: CanvasView::default(),
            active_paper_stroke: None,
            pending_pen_dirty: None,
            drafts_dirty_at: None,
            news_edition: Some(NewspaperEdition { title: news_title, ..Default::default() }),
            news_topics: vec![
                "Artificial Intelligence & Local LLMs".into(),
                "Tax, Accounting & CPA Firm Operations".into(),
                "Markets & Economy".into(),
            ],
            news_image,
            news_strokes: Vec::new(),
            news_view: CanvasView::default(),
            active_news_stroke: None,
            live_title,
            live_revision,
            live_origin: None,
            live_image,
            desktop_hosts: Vec::new(),
            desktop_host_idx: 0,
            desktop_image: None,
            desktop_fit_rect: Rect::new(0, 0, 0, 0),
            desktop_click_mode: DesktopClickMode::Click,
            desktop_rotation: DesktopRotation::Portrait,
            desktop_keys_open: false,
            desktop_live_auto: false,
            desktop_last_refresh: Instant::now(),
            home_art,
            today: today_cached,
            today_auto: true,
            today_rx: None,
            today_next_check: None,
            wallpaper_idx,
            modesty_emblem: None,
            home_icons: Vec::new(),
            desk: desk_cached,
            desk_item: None,
            desk_viewing: 0,
            desk_more: false,
            desk_tx,
            desk_rx,
            desk_fetching: false,
            desk_next_check: None,
            outbox: outbox::OutboxState::new(),
            pages: pages_state,
            quick_shade_open: false,
            live_html_source,
            builder_strokes,
            builder_labels: Vec::new(),
            builder_tool: BuilderTool::Pen,
            builder_shape_anchor: None,
            builder_shape_end: None,
            builder_label_pos: None,
            builder_view: CanvasView::default(),
            active_builder_stroke: None,
            builder_prompt_pad_open: false,
            builder_prompt_strokes: Vec::new(),
            active_builder_prompt_stroke: None,
            builder_prompt_rect: Rect::new(0, 1480, 1860, 960),
            builder_pages: Vec::new(),
            builder_deployed: Vec::new(),
            builder_show_deployed: false,
            builder_active_page_id: None,
            code_scroll: 0,
            sheets_list: Vec::new(),
            sheet_files: Vec::new(),
            sheet_file_query: String::new(),
            workbook: None,
            sheet_selected_cell: "A1".to_string(),
            sheet_row_offset: 0,
            sheet_col_offset: 0,
            sheet_numpad_open: false,
            sheet_numpad_buf: String::new(),
            sheet_strokes: Vec::new(),
            active_sheet_stroke: None,
            art: ArtState::default(),
            story: StoryState::default(),
            guess: GuessState::default(),
            sessions: Vec::new(),
            viewer_title: String::new(),
            viewer_text: String::new(),
            viewer_scroll: 0,
            viewer_session_id: String::new(),
            reply_page_updated: false,
            feed_posts: Vec::new(),
            feed_scroll: 0,
            feed_loaded: false,
            feed_auth: String::new(),
            reader_doc: None,
            reader_page: 1,
            reader_image: None,
            reader_files: Vec::new(),
            reader_file_query: String::new(),
            reader_strokes: Vec::new(),
            reader_ink_frame: (0, 0),
            active_reader_stroke: None,
            reader_view: CanvasView::default(),
            reader_margin_reply: String::new(),
            reader_drawer_open: false,
            reader_drawer_scroll: 0,
            fleet_ops: None,
            fleet_dispatch_target: String::new(),
            fleet_dispatch_reply: String::new(),
            fleet_dispatch_host: String::new(),
            games: GamesState::new(game_stats),
            game_pen: None,
            game_line: Vec::new(),
            drop_input: false,
            manga_series: Vec::new(),
            manga_query: String::new(),
            manga_sort_recent: false,
            manga_shelf_page: 0,
            manga_cover_cache: HashMap::new(),
            manga_active_series: None,
            manga_chapters: Vec::new(),
            manga_chapters_page: 1,
            manga_chapters_total_pages: 1,
            manga_chapter_id: String::new(),
            manga_chapter_label: String::new(),
            manga_series_title: String::new(),
            manga_prev_chapter_id: String::new(),
            manga_next_chapter_id: String::new(),
            manga_page_num: 1,
            manga_page_count: 1,
            manga_page_image: None,
            manga_view: CanvasView::default(),
            manga_rtl: true,
            manga_hud_open: true,
            keyboard: None,
            buttons: Vec::new(),
            canvas_rect: Rect::new(0, 240, 1860, 2240),
            status_log: Vec::new(),
            pending_paper_job: None,
        }
    }


    pub fn save_cfg(&self) {
        let _ = self.cfg.save(&self.cfg_path);
    }

    pub fn set_toast(&mut self, msg: impl Into<String>) {
        let collapsed: String = msg
            .into()
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("  ·  ");
        let trimmed: String = collapsed.chars().take(650).collect();
        let now = Instant::now();
        self.toast = Some(ToastState {
            full_text: trimmed,
            char_offset: 0,
            last_step: now,
            created_at: now,
            finished_at: None,
        });
    }

    pub fn status_json(&self) -> String {
        serde_json::json!({
            "ok": true,
            "screen": format!("{:?}", self.screen),
            "active_host": self.cfg.active_host_label(),
            "bridge_status": self.bridge_status,
            "air_gap": self.cfg.air_gap,
            "sleeping": self.sleeping,
            "outbox_count": self.outbox_items.len(),
            "frontlight_pct": frontlight_percent(),
            "paper_strokes": self.paper_strokes.len(),
            "paper_replies": self.paper_replies.len(),
            "builder_strokes": self.builder_strokes.len(),
            "builder_pages": self.builder_pages.len(),
            "art_strokes": self.art.sketch.marks.len(),
            "has_html_page": self.live_image.is_some(),
            "has_artwork": self.has_art_page(),
            "keyboard_open": self.keyboard.is_some(),
        })
        .to_string()
    }

    pub fn probe_bridge_status(&mut self) {
        if self.cfg.air_gap {
            self.bridge_status = "Air-Gapped".to_string();
            return;
        }
        if self.cfg.effective_primary_url().is_empty() && self.cfg.effective_lan_url().is_empty() {
            self.bridge_status = "Setup needed".to_string();
            return;
        }
        match self.bridge.probe(&self.cfg) {
            Ok(_) => {
                self.bridge_status = "Online".to_string();
                if let Ok(mut hosts) = self.bridge.fetch_fleet_hosts(&self.cfg) {
                    if !hosts.is_empty() {
                        if !self.cfg.onyx_bridge_url.trim().is_empty()
                            && !hosts.iter().any(|h| h.id.eq_ignore_ascii_case("modesty"))
                        {
                            hosts.insert(
                                hosts.len().min(1),
                                FleetHostMeta {
                                    id: "modesty".into(),
                                    label: "Modesty".into(),
                                    machine: "Modesty · Barbatos".into(),
                                    is_local: false,
                                    reachable: None,
                                },
                            );
                        }
                        self.fleet_hosts = hosts;
                    }
                }
            }
            Err(_) => self.bridge_status = "Offline".to_string(),
        }
    }


    pub fn enter_sleep(&mut self, display: &mut Display) {
        self.flush_all_drafts();
        let cur_fl = read_frontlight();
        if cur_fl.0 > 0 || cur_fl.1 > 0 {
            self.saved_frontlight = cur_fl;
        }
        write_frontlight(0, 0);
        self.sleeping = true;
        self.toast = None;
        self.last_power_at = Some(Instant::now());
        self.keyboard = None;
        self.advance_wallpaper();
        self.draw_sleep_cover(display);
    }

    pub fn wake_from_sleep(&mut self, display: &mut Display) {
        self.sleeping = false;
        self.today_next_check = None;
        self.last_power_at = Some(Instant::now());
        if self.saved_frontlight.0 > 0 || self.saved_frontlight.1 > 0 {
            write_frontlight(self.saved_frontlight.0, self.saved_frontlight.1);
        }
        if !self.cfg.air_gap {
            // Gently ensure Wi-Fi + Tailscale come back up cleanly after sleep
            set_wifi_radio(true);
            self.outbox.hurry(std::time::Duration::from_secs(4));
            self.pages.hurry();
            let _ = std::process::Command::new("sh")
                .args(["-c", "if [ -f /mnt/us/koreader/plugins/tailscale.koplugin/tsctl.sh ]; then sh /mnt/us/koreader/plugins/tailscale.koplugin/tsctl.sh start >/dev/null 2>&1 & fi"])
                .spawn();
        }
        if !self.cfg.pin_code.trim().is_empty() && self.screen != Screen::PinLock {
            self.pin_return_screen = self.screen;
            self.pin_entry.clear();
            self.screen = Screen::PinLock;
        }
        self.render(display, Waveform::Gc16Full);
    }

    /// Called automatically by the event loop whenever Linux hardware suspend/resume is detected.
    /// Prevents powerd/KEY_POWER races from ever locking the screen or leaving Amazon's screensaver painted.
    pub fn on_hardware_resume(&mut self, display: &mut Display) {
        // Ignore the wake press of KEY_POWER for 2s so waking from powerd sleep never re-sleeps hermes-shell!
        self.ignore_power_until = Some(Instant::now() + std::time::Duration::from_secs(2));
        // Brief pause lets Kindle powerd finish clearing its screensaver before we reclaim /dev/fb0
        std::thread::sleep(std::time::Duration::from_millis(450));
        self.wake_from_sleep(display);
    }

    // ---- Rendering --------------------------------------------------------

    pub fn render(&mut self, display: &mut Display, waveform: Waveform) {
        // The cover stays while the Kindle sleeps: a page on top of it looks awake and answers no touch. Waking draws the screen.
        if self.sleeping {
            return;
        }
        // Black and white only would wipe the ruled lines and the gray strips off the page.
        let waveform = if matches!(waveform, Waveform::Du) && self.on_pages() && self.keyboard.is_none() { Waveform::Gl16 } else { waveform };
        self.compose(display);
        // Black and white only would wipe the grays off a board: squares, marks and used keys vanish.
        if waveform == Waveform::Du && matches!(self.screen, Screen::GamesHub | Screen::GamePlay | Screen::Story | Screen::Guess) {
            display.flush_changes();
        } else {
            display.flush_full(waveform);
        }
    }

    fn on_pages(&self) -> bool {
        matches!(self.screen, Screen::Paper | Screen::PaperPages)
    }

    /// Draws the screen anew but sends only `area` to the panel, so the rest stays still.
    fn render_part(&mut self, display: &mut Display, area: Rect, waveform: Waveform) {
        self.compose(display);
        display.flush(area, waveform);
    }

    /// For the simulator: presses the main key of the question or keyboard that is open.
    pub fn sim_yes(&mut self, display: &mut Display) {
        if let Some((kb, target)) = self.keyboard.take() {
            self.on_keyboard_submit(target, kb.buffer, display);
        } else {
            self.art_key_pressed(ArtKey::CardGo, display);
        }
    }

    fn compose(&mut self, display: &mut Display) {
        self.buttons.clear();
        let w = display.width();
        let h = display.height();
        display.canvas.clear(WHITE);

        match self.screen {
            Screen::Home => self.draw_home(&mut display.canvas, w, h),
            Screen::Paper => self.draw_paper(&mut display.canvas, w, h),
            Screen::PaperFiles => self.draw_paper_files(&mut display.canvas, w, h),
            Screen::PaperPages => self.draw_paper_pages(&mut display.canvas, w, h),
            Screen::Reader => self.draw_reader(&mut display.canvas, w, h),
            Screen::ReaderFiles => self.draw_reader_files(&mut display.canvas, w, h),
            Screen::MangaSeries => self.draw_manga_series(&mut display.canvas, w, h),
            Screen::MangaChapters => self.draw_manga_chapters(&mut display.canvas, w, h),
            Screen::MangaPage => self.draw_manga_page(&mut display.canvas, w, h),
            Screen::Newspaper => self.draw_newspaper(&mut display.canvas, w, h),
            Screen::Desk => self.draw_desk(&mut display.canvas, w, h),
            Screen::Builder => self.draw_builder(&mut display.canvas, w, h),
            Screen::BuilderPages => self.draw_builder_pages(&mut display.canvas, w, h),
            Screen::BuilderCode => self.draw_builder_code(&mut display.canvas, w, h),
            Screen::Sheets => self.draw_sheets(&mut display.canvas, w, h),
            Screen::SheetFiles => self.draw_sheet_files(&mut display.canvas, w, h),
            Screen::Art => self.draw_art(&mut display.canvas, w, h),
            Screen::FleetOps => self.draw_fleet_ops(&mut display.canvas, w, h),
            Screen::GamesHub => self.games.draw_hub(&mut display.canvas, &self.fonts, w, h),
            Screen::GamePlay => self.games.draw_active(&mut display.canvas, &self.fonts, w, h),
            Screen::Story => self.draw_story(&mut display.canvas, w, h),
            Screen::Guess => self.draw_guess(&mut display.canvas, w, h),
            Screen::ChatList => self.draw_chat_list(&mut display.canvas, w, h),
            Screen::ChatView => self.draw_text_viewer(&mut display.canvas, w, h, false),
            Screen::Reply => self.draw_text_viewer(&mut display.canvas, w, h, true),
            Screen::Gallery => self.draw_gallery(&mut display.canvas, w, h),
            Screen::XFeed => self.draw_xfeed(&mut display.canvas, w, h),
            Screen::RemoteDesktop => self.draw_remote_desktop(&mut display.canvas, w, h),
            Screen::Outbox => self.draw_outbox(&mut display.canvas, w, h),
            Screen::Settings => self.draw_settings(&mut display.canvas, w, h),
            Screen::PinLock => self.draw_pin_lock(&mut display.canvas, w, h),
        }

        if self.host_dropdown_open {
            self.draw_host_dropdown(&mut display.canvas, w, h);
        } else if let Some((ref mut kb, _)) = self.keyboard {
            kb.draw(&mut display.canvas, &self.fonts);
        } else if self.quick_shade_open {
            self.draw_quick_shade(&mut display.canvas, w, h);
        } else if !self.status_log.is_empty() {
            self.paint_terminal_status_strip(&mut display.canvas, w, h);
        } else if self.toast.is_some() {
            self.paint_toast_box(&mut display.canvas, w, h);
        }
    }

    /// Single unified sleek black bottom status/response bar (never overlaps zoom pills or draws a second box!).
    fn toast_box_rect(w: i32, h: i32) -> Rect {
        let x = 366;
        let bw = (w - 366 - 230).max(520);
        Rect::new(x, h - 96, bw, 76)
    }

    fn paint_toast_box(&self, canvas: &mut Canvas, w: i32, h: i32) {
        let Some(ref t) = self.toast else { return };
        let tr = Self::toast_box_rect(w, h);
        canvas.fill_rounded_rect(tr, 16, BLACK, None);
        let slice_str = toast_window(&t.full_text, t.char_offset, TOAST_WINDOW_CHARS);
        self.fonts.draw_centered(
            canvas,
            tr.x + tr.w / 2,
            tr.y + tr.h / 2,
            &slice_str,
            27.0,
            true,
            WHITE,
            Some(tr.w - 40),
        );
    }

    fn terminal_strip_rect(w: i32, h: i32) -> Rect {
        Self::toast_box_rect(w, h)
    }

    fn paint_terminal_status_strip(&self, canvas: &mut Canvas, w: i32, h: i32) {
        let r = Self::toast_box_rect(w, h);
        canvas.fill_rounded_rect(r, 16, BLACK, None);
        if let Some(curr) = self.status_log.last() {
            let clean = curr.trim_start_matches("> ").trim();
            self.fonts.draw_centered(
                canvas,
                r.x + r.w / 2,
                r.y + r.h / 2,
                clean,
                26.0,
                true,
                WHITE,
                Some(r.w - 40),
            );
        }
    }


    /// Single unified black bottom bar for live Hermes progress (never draws a white box over the black bar!)
    fn draw_busy_banner(&mut self, display: &mut Display, text: &str) {
        self.toast = None;
        let w = display.width();
        let h = display.height();
        let r = Self::toast_box_rect(w, h);
        display.canvas.fill_rounded_rect(r, 16, BLACK, None);
        let line = format!("[ ● ○ ○ ]  {text}");
        self.fonts.draw_centered(
            &mut display.canvas,
            r.x + r.w / 2,
            r.y + r.h / 2,
            &line,
            26.0,
            true,
            WHITE,
            Some(r.w - 40),
        );
        display.flush(r, Waveform::Du);
    }

    /// Repaints ONLY the Paper canvas area (ruled lines, attachments, replies, ink, zoom pills, status strip)
    /// without touching the header/toolbar or duplicating hit-buttons — ideal for zero-flash partial DU streaming.
    fn repaint_paper_canvas_streaming(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let crect = self.canvas_rect;
        if crect.w <= 0 || crect.h <= 0 {
            return;
        }
        let saved_buttons = self.buttons.clone();
        let view = self.paper_view;
        self.paint_paper_background(canvas, crect, view);
        self.draw_paper_inline_attachments(canvas, crect);
        self.draw_paper_inline_replies(canvas, crect);
        self.paint_paper_strokes(canvas, crect, view);
        self.draw_zoom_pill(canvas, crect, view);
        if !self.status_log.is_empty() {
            self.paint_terminal_status_strip(canvas, w, h);
        }
        self.buttons = saved_buttons;
    }

    /// Drives live token streaming on Paper, e-ink loading status updates, and background completions
    /// without freezing stylus input. Returns `true` if the display was updated.
    pub fn tick_async(&mut self, display: &mut Display) -> bool {
        let mut did_paint = self.poll_today(display);
        did_paint |= self.poll_desk(display);
        did_paint |= self.poll_art(display);
        did_paint |= self.poll_outbox(display);
        did_paint |= self.poll_pages(display);
        did_paint |= self.poll_story(display);
        did_paint |= self.poll_guess(display);
        let mut finished: Option<(Result<PaperSendOutcome, String>, PendingPaperJob)> = None;
        let mut need_anim_flush = false;
        let mut need_stream_flush: Option<(usize, i32, bool, bool)> = None; // (reply_idx, prev_bot_sy, user_panned, is_first_flush)

        if let Some(mut job) = self.pending_paper_job.take() {
            let mut status_changed = false;
            loop {
                match job.rx.try_recv() {
                    Ok(PaperJobMsg::Status(msg)) => {
                        if !msg.is_empty() && job.phase_label != msg {
                            job.phase_label = msg;
                            status_changed = true;
                        }
                    }
                    Ok(PaperJobMsg::Ocr { text, mode }) => {
                        let compact: String = text
                            .replace('\n', " ")
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        if !compact.is_empty() {
                            let preview = if mode == "drawing" {
                                "Read sketch".to_string()
                            } else if compact.chars().count() > 26 {
                                let head: String = compact.chars().take(25).collect();
                                format!("Read \"{head}…\"")
                            } else {
                                format!("Read \"{compact}\"")
                            };
                            job.ocr_preview = preview;
                            status_changed = true;
                        }
                    }
                    Ok(PaperJobMsg::Delta(chunk)) => {
                        if !chunk.is_empty() {
                            job.stream_raw.push_str(&chunk);
                            job.pending_chars += chunk.chars().count();
                            job.word_count = job.stream_raw.split_whitespace().count();
                            if chunk.contains('\n') {
                                job.saw_newline = true;
                            }
                            let writing_lbl = if job.word_count >= 3 {
                                format!("{} writing · {}w", job.host_label, job.word_count)
                            } else {
                                format!("{} writing…", job.host_label)
                            };
                            if job.phase_label != writing_lbl {
                                job.phase_label = writing_lbl;
                                status_changed = true;
                            }
                        }
                    }
                    Ok(PaperJobMsg::Finished(res)) => {
                        finished = Some((res, job));
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        finished = Some((Err("Worker disconnected".to_string()), job));
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        let can_paint_paper = self.screen == Screen::Paper
                            && self.paper_page_idx == job.page_idx
                            && !self.sleeping
                            && self.keyboard.is_none()
                            && !self.host_dropdown_open
                            && !self.quick_shade_open;

                        let elapsed_stream_ms = job.last_stream_flush.elapsed().as_millis();
                        let should_try_flush = can_paint_paper
                            && job.pending_chars > 0
                            && ((!job.first_flush_done
                                && (job.pending_chars >= 8 || job.saw_newline || elapsed_stream_ms >= 150))
                                || (elapsed_stream_ms >= 220 && (job.pending_chars >= 12 || job.saw_newline))
                                || elapsed_stream_ms >= 480);

                        if should_try_flush {
                            let force_partial = elapsed_stream_ms >= 360;
                            let next_commit = find_word_boundary_commit_len(
                                &job.stream_raw,
                                job.committed_len,
                                force_partial,
                            );
                            if next_commit > job.committed_len {
                                let new_slice = &job.stream_raw[job.committed_len..next_commit];
                                if self.paper_page_idx == job.page_idx {
                                    if let Some(r) = self.paper_replies.get_mut(job.reply_idx) {
                                        r.text.push_str(new_slice);
                                    }
                                } else if let Some(pg) = self.paper_pages.get_mut(job.page_idx) {
                                    if let Some(r) = pg.replies.get_mut(job.reply_idx) {
                                        r.text.push_str(new_slice);
                                    }
                                }
                                job.committed_len = next_commit;
                                job.pending_chars = job.stream_raw[job.committed_len..].chars().count();
                                job.saw_newline = job.stream_raw[job.committed_len..].contains('\n');
                                job.last_stream_flush = Instant::now();
                                let is_first = !job.first_flush_done;
                                job.first_flush_done = true;
                                need_stream_flush = Some((
                                    job.reply_idx,
                                    job.prev_reply_bot_sy,
                                    job.user_panned,
                                    is_first,
                                ));
                            }
                        }

                        if status_changed || job.last_anim.elapsed().as_millis() >= 680 {
                            job.last_anim = Instant::now();
                            job.anim_frame = (job.anim_frame + 1) % 4;
                            let spinner = match job.anim_frame {
                                0 => "[ ● ○ ○ ]",
                                1 => "[ ○ ● ○ ]",
                                2 => "[ ○ ○ ● ]",
                                _ => "[ ○ ● ○ ]",
                            };
                            let secs = job.started.elapsed().as_secs_f32();
                            let base_phase = if !job.phase_label.is_empty() {
                                job.phase_label.clone()
                            } else if secs < 1.5 {
                                format!("Uploading to {}…", job.host_label)
                            } else {
                                format!("{} thinking…", job.host_label)
                            };
                            let phase = if !job.ocr_preview.is_empty() && !job.first_flush_done {
                                format!("{} · {}", job.ocr_preview, base_phase)
                            } else {
                                base_phase
                            };
                            self.status_log.clear();
                            self.status_log.push(job.initial_line.clone());
                            self.status_log.push(format!("> {spinner}  {phase}  ({secs:.1}s)"));
                            need_anim_flush = true;
                        }
                        self.pending_paper_job = Some(job);
                        break;
                    }
                }
            }
        }

        if let Some((reply_idx, prev_bot_sy, user_panned, is_first_flush)) = need_stream_flush {
            let w = display.width();
            let h = display.height();
            let crect = self.canvas_rect;
            if let Some(reply_snap) = self.paper_replies.get(reply_idx).cloned() {
                let top_wy = reply_snap.start_y.max(80);
                let bot_wy = self.reply_bottom_world_y(&reply_snap, crect);
                let mut did_pan = false;
                if !user_panned && crect.h > 420 {
                    let (_, bot_sy) = self.paper_view.world_to_screen(crect, 0, bot_wy);
                    if bot_sy > crect.y + crect.h - 150 {
                        let target_pan = (bot_wy as f32 - (crect.h - 320) as f32 / self.paper_view.zoom)
                            .clamp(0.0, 40000.0);
                        if target_pan > self.paper_view.pan_y + 12.0 {
                            self.paper_view.pan_y = target_pan;
                            did_pan = true;
                        }
                    }
                }
                let (_, top_sy) = self.paper_view.world_to_screen(crect, 0, top_wy - 40);
                let (_, new_bot_sy) = self.paper_view.world_to_screen(crect, 0, bot_wy + 28);
                if let Some(ref mut job) = self.pending_paper_job {
                    job.prev_reply_bot_sy = new_bot_sy;
                }
                self.repaint_paper_canvas_streaming(&mut display.canvas, w, h);
                if did_pan {
                    display.flush(crect, Waveform::Du);
                } else {
                    // Tail-only dirty-band flush: lines already painted above stay 100% shimmer-free!
                    let min_y = if !is_first_flush && prev_bot_sy > crect.y + 40 {
                        (prev_bot_sy - 92).max(top_sy)
                    } else {
                        top_sy
                    }
                    .clamp(crect.y, crect.y + crect.h - 1);
                    let max_y = new_bot_sy
                        .max(prev_bot_sy + 24)
                        .clamp(min_y + 1, crect.y + crect.h);
                    let dirty = Rect::new(crect.x, min_y, crect.w, (max_y - min_y).max(1));
                    display.flush(dirty, Waveform::Du);
                }
                need_anim_flush = false;
                did_paint = true;
            }
        }

        if need_anim_flush && !self.sleeping {
            let w = display.width();
            let h = display.height();
            self.paint_terminal_status_strip(&mut display.canvas, w, h);
            display.flush(Self::terminal_strip_rect(w, h), Waveform::Du);
            did_paint = true;
        }

        // Smoothly scroll long responses inside the black bottom toast box instead of truncating statically!
        let mut toast_needs_redraw = false;
        let mut toast_expired = false;
        if self.keyboard.is_none() && !self.host_dropdown_open && self.status_log.is_empty() {
            if let Some(ref mut t) = self.toast {
                let total_chars = t.full_text.chars().count();
                let window_chars = TOAST_WINDOW_CHARS;
                if total_chars <= window_chars {
                    if t.created_at.elapsed().as_secs() >= 5 {
                        toast_expired = true;
                    }
                } else {
                    let max_offset = total_chars.saturating_sub(window_chars);
                    if t.char_offset < max_offset {
                        // Brief 1.1s pause at start so user reads the opening words, then scroll ~14 chars every 620ms
                        let wait_ms = if t.char_offset == 0 { 1100 } else { 620 };
                        if t.last_step.elapsed().as_millis() >= wait_ms {
                            t.last_step = Instant::now();
                            t.char_offset = (t.char_offset + 14).min(max_offset);
                            if t.char_offset >= max_offset {
                                t.finished_at = Some(Instant::now());
                            }
                            toast_needs_redraw = true;
                        }
                    } else if let Some(fin) = t.finished_at {
                        if fin.elapsed().as_secs() >= 4 {
                            toast_expired = true;
                        }
                    } else {
                        t.finished_at = Some(Instant::now());
                    }
                }
            }
        }
        if toast_expired {
            self.toast = None;
            if !self.sleeping {
                if self.on_pages() {
                    let bar = Self::toast_box_rect(display.width(), display.height());
                    self.render_part(display, bar, Waveform::Gl16);
                } else {
                    self.render(display, Waveform::Du);
                }
                did_paint = true;
            }
        } else if toast_needs_redraw && !self.sleeping {
            let w = display.width();
            let h = display.height();
            self.paint_toast_box(&mut display.canvas, w, h);
            display.flush(Self::toast_box_rect(w, h), Waveform::Du);
            did_paint = true;
        }

        if let Some((res, job)) = finished {
            self.status_log.clear();
            let same_page = self.paper_page_idx == job.page_idx;
            let elapsed_ms = job.started.elapsed().as_millis().min(u32::MAX as u128) as u32;
            match res {
                Ok(outcome) => {
                    let reply = outcome.reply;
                    self.bridge_status = "Online".to_string();
                    if !reply.session_id.is_empty() {
                        if same_page {
                            self.set_active_paper_session_id(reply.session_id.clone());
                        } else if let Some(pg) = self.paper_pages.get_mut(job.page_idx) {
                            pg.session_id = reply.session_id.clone();
                        }
                    }
                    // Preserve any brand-new strokes the user already began writing while streaming!
                    if job.from_ink && same_page {
                        self.paper_sent_count = self.paper_sent_count.max(job.stroke_watermark);
                    }
                    let crect = self.canvas_rect;
                    let cleaned = clean_reply_for_paper(&reply.text);
                    let mut first_new_y = 120;
                    let mut next_y = 120;

                    if same_page {
                        if let Some(existing) = self.paper_replies.get_mut(job.reply_idx) {
                            first_new_y = existing.start_y;
                            if !cleaned.is_empty() {
                                existing.text = cleaned;
                                existing.elapsed_ms = elapsed_ms;
                                let snap = existing.clone();
                                next_y = self.reply_bottom_world_y(&snap, crect) + 36;
                            } else {
                                self.paper_replies.remove(job.reply_idx);
                                next_y = first_new_y;
                            }
                        } else if !cleaned.is_empty() {
                            first_new_y = self.paper_content_bottom_world_y(crect) + 44;
                            let inline = PaperReply {
                                text: cleaned,
                                start_y: first_new_y,
                                host: job.host_label.clone(),
                                elapsed_ms,
                                ..Default::default()
                            };
                            next_y = self.reply_bottom_world_y(&inline, crect) + 36;
                            self.paper_replies.push(inline);
                        }

                        for (meta, png_bytes) in outcome.downloaded_attachments {
                            if let Some(att) = self.build_paper_attachment_from_png(
                                &meta,
                                &png_bytes,
                                next_y,
                                &job.host_label,
                                crect,
                            ) {
                                next_y = att.start_y + att.world_h + 44;
                                self.paper_attachments.push(att);
                            }
                        }
                        self.sync_current_paper_page();

                        if !job.user_panned && crect.h > 400 {
                            let vis_h_world = crect.h as f32 / self.paper_view.zoom;
                            let write_margin = 260.0 / self.paper_view.zoom;
                            let vis_bottom = self.paper_view.pan_y + vis_h_world - write_margin;
                            if next_y as f32 > vis_bottom {
                                let reply_h = (next_y - first_new_y) as f32;
                                let target_pan = if job.first_flush_done || reply_h < vis_h_world - write_margin - 80.0 {
                                    (next_y as f32 - (vis_h_world - write_margin)).max(0.0)
                                } else {
                                    (first_new_y as f32 - 180.0).max(0.0)
                                };
                                let clamped = target_pan.clamp(0.0, 40000.0);
                                if (clamped - self.paper_view.pan_y).abs() > 8.0 {
                                    self.paper_view.pan_y = clamped;
                                }
                            }
                        }
                    } else if let Some(pg) = self.paper_pages.get_mut(job.page_idx) {
                        if let Some(existing) = pg.replies.get_mut(job.reply_idx) {
                            if !cleaned.is_empty() {
                                existing.text = cleaned;
                                existing.elapsed_ms = elapsed_ms;
                            } else {
                                pg.replies.remove(job.reply_idx);
                            }
                            pg.touch();
                        }
                    }

                    if same_page && self.screen == Screen::Paper && !self.sleeping {
                        // Wait for any in-flight DU streaming update before issuing one single clean
                        // non-flashing GL16 full-canvas pass (prevents MTK hwtcon_v2 mixed-waveform drop
                        // and guarantees crisp jet-black text, Send button, Full pill, and cleared status strip!)
                        display.wait_for_last_update();
                        self.render(display, Waveform::Gl16);
                    } else {
                        self.set_toast(format!("{} replied on Page {}", job.host_label, job.page_idx + 1));
                        self.render(display, Waveform::Du);
                    }
                    self.drafts_dirty_at = Some(Instant::now());
                    did_paint = true;
                }
                Err(e) => {
                    if e == "cancelled" {
                        self.render(display, Waveform::Gl16);
                        did_paint = true;
                    } else {
                        self.sync_current_paper_page();
                        let slot = self.paper_pages.get(job.page_idx).and_then(|p| p.replies.get(job.reply_idx));
                        let had_partial = slot.is_some_and(|r| !r.text.trim().is_empty());
                        if had_partial {
                            self.drafts_dirty_at = Some(Instant::now());
                        }
                        if !had_partial && self.should_queue_offline(&e) {
                            self.bridge_status = "Offline".to_string();
                            if job.from_ink && same_page {
                                self.paper_sent_count = self.paper_sent_count.max(job.stroke_watermark);
                            }
                            let note = NoteToKeep {
                                text: job.fallback_text.as_deref(),
                                png: job.fallback_png.as_deref(),
                                intent: job.intent.as_deref(),
                                send_id: &job.send_id,
                                ..Default::default()
                            };
                            let crect = Self::paper_crect(display.width(), display.height());
                            match self.keep_paper_note(job.page_idx, Some(job.reply_idx), note, crect) {
                                Ok(()) => self.set_toast("No connection. Your note goes out by itself once there is one."),
                                Err(oe) => self.set_toast(format!("Offline & outbox error: {oe}")),
                            }
                        } else {
                            if !had_partial {
                                self.edit_paper_page(job.page_idx, |page| {
                                    if page.replies.get(job.reply_idx).is_some_and(|r| r.text.trim().is_empty()) {
                                        page.replies.remove(job.reply_idx);
                                    }
                                });
                                self.drafts_dirty_at = Some(Instant::now());
                            }
                            self.set_toast(format!("Send failed: {e}"));
                        }
                        self.render(display, Waveform::Gl16);
                        did_paint = true;
                    }
                }
            }
        }
        if self.screen == Screen::RemoteDesktop
            && self.desktop_live_auto
            && self.keyboard.is_none()
            && !self.host_dropdown_open
            && !self.cfg.air_gap
            && self.desktop_last_refresh.elapsed().as_millis() >= 2500
        {
            self.refresh_remote_desktop(display, true);
            did_paint = true;
        }
        did_paint
    }


    fn draw_quick_shade(&mut self, canvas: &mut Canvas, w: i32, _h: i32) {
        self.buttons.clear();
        let shade_h = 650;
        let panel = Rect::new(0, 0, w, shade_h);
        canvas.fill_rect(panel, WHITE);
        canvas.fill_rect(Rect::new(0, shade_h - 6, w, 6), BLACK);
        // Subtle drag handle centered near the bottom edge
        canvas.fill_rounded_rect(Rect::new(w / 2 - 70, shade_h - 28, 140, 10), 5, DARK_GRAY, None);

        let clock = read_clock_hhmm();
        let batt = read_battery_percent()
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "Scribe".to_string());
        let fl_pct = frontlight_percent();
        let wifi_on = read_wifi_radio().unwrap_or(true);
        let wifi_txt = if wifi_on { "Wi-Fi ON" } else { "Wi-Fi OFF" };
        let status_line = format!("{clock}  ·  Battery {batt}  ·  Light {fl_pct}%  ·  {wifi_txt}");

        let pad = 36;
        self.fonts.draw_text(canvas, pad, 34, "Quick Settings", 40.0, true, BLACK, Some(w - 340));
        self.fonts.draw_text(canvas, pad, 90, &status_line, 26.0, false, DARK_GRAY, Some(w - 340));
        self.draw_button(
            canvas,
            Rect::new(w - 260, 28, 224, 86),
            "Close ▲",
            true,
            BtnAction::CloseQuickShade,
        );
        canvas.fill_rect(Rect::new(pad, 138, w - pad * 2, 3), RULE_GRAY);

        // Row 1: Frontlight brightness controls
        let r1_y = 160;
        self.fonts.draw_text(
            canvas,
            pad,
            r1_y + 24,
            &format!("Frontlight ({fl_pct}%)"),
            28.0,
            true,
            BLACK,
            Some(360),
        );
        let light_x = 400;
        let light_gap = 14;
        let light_w = (w - light_x - pad - light_gap * 5) / 6;
        let light_specs: [(&str, BtnAction); 6] = [
            ("Off", BtnAction::LightOff),
            ("-20%", BtnAction::QuickShadeLightDelta(-20)),
            ("-5%", BtnAction::QuickShadeLightDelta(-5)),
            ("+5%", BtnAction::QuickShadeLightDelta(5)),
            ("+20%", BtnAction::QuickShadeLightDelta(20)),
            ("Max", BtnAction::QuickShadeLightMax),
        ];
        for (i, (lbl, act)) in light_specs.into_iter().enumerate() {
            let r = Rect::new(light_x + i as i32 * (light_w + light_gap), r1_y, light_w, 88);
            self.draw_button(canvas, r, lbl, false, act);
        }

        // Row 2: Connectivity & Host switcher
        let r2_y = 282;
        let gap = 20;
        let c3_w = (w - pad * 2 - gap * 2) / 3;
        let wifi_btn = if wifi_on { "Wi-Fi: ON" } else { "Wi-Fi: OFF" };
        let ag_btn = if self.cfg.air_gap { "Air-Gap: ON" } else { "Air-Gap: OFF" };
        let host_btn = format!("Host: {} v", self.cfg.active_host_label());
        self.draw_button(
            canvas,
            Rect::new(pad, r2_y, c3_w, 102),
            wifi_btn,
            wifi_on,
            BtnAction::QuickShadeToggleWifi,
        );
        self.draw_button(
            canvas,
            Rect::new(pad + c3_w + gap, r2_y, c3_w, 102),
            ag_btn,
            self.cfg.air_gap,
            BtnAction::QuickShadeToggleAirGap,
        );
        self.draw_button(
            canvas,
            Rect::new(pad + (c3_w + gap) * 2, r2_y, c3_w, 102),
            &host_btn,
            false,
            BtnAction::OpenHostDropdown,
        );

        // Row 3: Quick Navigation & System
        let r3_y = 416;
        let c4_w = (w - pad * 2 - gap * 3) / 4;
        let nav_specs: [(&str, bool, BtnAction); 4] = [
            ("Home", false, BtnAction::GoHome),
            ("Full Settings", false, BtnAction::OpenSettings),
            ("Sleep", false, BtnAction::EnterSleep),
            ("Exit to Kindle", false, BtnAction::ExitToKindle),
        ];
        for (i, (lbl, prim, act)) in nav_specs.into_iter().enumerate() {
            let r = Rect::new(pad + i as i32 * (c4_w + gap), r3_y, c4_w, 104);
            self.draw_button(canvas, r, lbl, prim, act);
        }

        self.fonts.draw_centered(
            canvas,
            w / 2,
            568,
            "Swipe up or tap below to dismiss",
            24.0,
            false,
            DARK_GRAY,
            Some(w - 120),
        );
    }

    fn draw_host_dropdown(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        // Clear existing hitboxes so taps target the dropdown cleanly
        self.buttons.clear();
        let hosts = self.fleet_hosts.clone();
        let row_h = 98;
        let header_h = 96;
        let max_rows = hosts.len().min(10);
        let box_w = 880;
        let box_h = header_h + max_rows as i32 * row_h + 36;
        let bx = ((w - box_w) / 2).max(40);
        let by = ((h - box_h) / 2).max(150);
        let panel = Rect::new(bx, by, box_w, box_h);

        canvas.fill_rounded_rect(panel, 20, WHITE, Some((5, BLACK)));
        self.fonts.draw_text(canvas, bx + 36, by + 26, "Select Active Hermes Host", 36.0, true, BLACK, Some(box_w - 220));
        let close_r = Rect::new(bx + box_w - 172, by + 16, 146, 66);
        self.draw_button(canvas, close_r, "Close", false, BtnAction::CloseHostDropdown);
        canvas.fill_rect(Rect::new(bx + 20, by + header_h - 4, box_w - 40, 3), BLACK);

        let active_id = self.cfg.active_host.to_ascii_lowercase();
        let mut ry = by + header_h + 12;
        for host in hosts.into_iter().take(max_rows) {
            let is_sel = active_id == host.id.to_ascii_lowercase()
                || (active_id.is_empty() && host.is_local);
            let rr = Rect::new(bx + 24, ry, box_w - 48, row_h - 12);
            let fill = if is_sel { LIGHT_BG } else { WHITE };
            canvas.fill_rounded_rect(rr, 12, fill, Some((if is_sel { 4 } else { 2 }, BLACK)));
            let bullet = if is_sel { "●" } else { "○" };
            let title = format!("{bullet}  {}", host.label);
            self.fonts.draw_text(canvas, rr.x + 26, rr.y + 16, &title, 31.0, is_sel, BLACK, Some(rr.w - 280));
            let clean_machine = sanitize_public_host_info(&host.machine);
            let sub = match (host.is_local, clean_machine.as_deref()) {
                (true, Some(m)) => format!("Direct bridge · {m}"),
                (true, None) => "Direct bridge · Local".to_string(),
                (false, Some(m)) => format!("Hermes fleet · {m}"),
                (false, None) => "Hermes fleet · Connected".to_string(),
            };
            self.fonts.draw_text(canvas, rr.x + 62, rr.y + 52, &sub, 22.0, false, DARK_GRAY, Some(rr.w - 280));
            let badge = if is_sel { "Active" } else { "Use" };
            let br = Rect::new(rr.x + rr.w - 166, rr.y + 12, 146, 62);
            self.draw_button(
                canvas,
                br,
                badge,
                is_sel,
                BtnAction::SelectHost(host.id.clone(), host.label.clone()),
            );
            // Also make the full row clickable
            self.buttons.push(HitButton {
                rect: rr,
                action: BtnAction::SelectHost(host.id, host.label),
            });
            ry += row_h;
        }
    }


    fn draw_button(&mut self, canvas: &mut Canvas, rect: Rect, label: &str, primary: bool, action: BtnAction) {
        self.draw_key(canvas, rect, label, 30.0, primary);
        self.buttons.push(HitButton { rect, action });
    }

    /// An Instrument key cap: a light face on a darker lip. `dark` is the
    /// charcoal key used for the main action or the selected state.
    fn draw_key(&self, canvas: &mut Canvas, rect: Rect, label: &str, size: f32, dark: bool) {
        let face = self.draw_key_blank(canvas, rect, dark);
        let fg = if dark { WHITE } else { BLACK };
        self.fonts.draw_centered(canvas, face.x + face.w / 2, face.y + face.h / 2, label, size, true, fg, Some(face.w - 20));
    }

    /// The key without a label. Returns the face, for custom contents.
    fn draw_key_blank(&self, canvas: &mut Canvas, rect: Rect, dark: bool) -> Rect {
        let lip = (rect.h / 12).clamp(3, 7);
        let radius = (rect.h / 7).clamp(6, 14);
        let face = Rect::new(rect.x, rect.y, rect.w, rect.h - lip);
        let (fill, lip_fill) = if dark { (0x1A, BLACK) } else { (WHITE, 0x8A) };
        canvas.fill_rounded_rect(Rect::new(rect.x, rect.y + lip, rect.w, rect.h - lip), radius, lip_fill, Some((2, KEY_EDGE)));
        canvas.fill_rounded_rect(face, radius, fill, Some((2, KEY_EDGE)));
        face
    }

    /// The aluminium strip that carries a screen's title or its dock.
    fn draw_panel(&self, canvas: &mut Canvas, rect: Rect) {
        canvas.fill_rect(rect, PANEL);
        canvas.fill_rect(Rect::new(rect.x, rect.y, rect.w, 2), WHITE);
        canvas.fill_rect(Rect::new(rect.x, rect.y + rect.h - 3, rect.w, 3), KEY_EDGE);
    }

    fn draw_header(
        &mut self,
        canvas: &mut Canvas,
        w: i32,
        left_label: Option<(&str, BtnAction)>,
        title: &str,
        subtitle: &str,
        right_label: Option<(&str, BtnAction)>,
    ) -> i32 {
        let header_h = 128;
        self.draw_panel(canvas, Rect::new(0, 0, w, header_h));

        let mut text_left = 44;
        if let Some((lbl, act)) = left_label {
            let r = Rect::new(28, 22, 210, 82);
            self.draw_button(canvas, r, lbl, false, act);
            text_left = STRIP_TEXT_LEFT;
        }
        let mut text_right = w - 44;
        if let Some((lbl, act)) = right_label {
            let r = Rect::new(w - 258, 22, 230, 82);
            self.draw_button(canvas, r, lbl, false, act);
            text_right = w - 280;
        }

        self.draw_strip_text(canvas, text_left, text_right, title, subtitle);
        header_h
    }

    /// Title and subtitle on the grey strip, between `left` and `right`.
    fn draw_strip_text(&self, canvas: &mut Canvas, left: i32, right: i32, title: &str, subtitle: &str) {
        let avail_w = (right - left).max(200);
        self.fonts.draw_embossed(canvas, left, 18, title, 44.0, 1, Some(avail_w));
        self.fonts.draw_mono_text(canvas, left, 76, subtitle, 22.0, DARK_GRAY, Some(avail_w));
    }

    fn draw_app_icon_glyph(&self, canvas: &mut Canvas, r: Rect, kind: &str) {
        let cx = r.x + r.w / 2;
        let cy = r.y + r.h / 2;
        match kind {
            "paper" => {
                // Crisp ruled sheet + diagonal fountain pen
                let sheet = Rect::new(cx - 72, cy - 84, 134, 168);
                canvas.fill_rounded_rect(sheet, 14, WHITE, Some((5, BLACK)));
                for i in 0..4 {
                    let ly = sheet.y + 40 + i * 32;
                    canvas.fill_rect(Rect::new(sheet.x + 22, ly, 90, 4), RULE_GRAY);
                }
                canvas.draw_thick_line(cx + 12, cy + 54, cx + 82, cy - 42, 12, BLACK);
                canvas.fill_circle(cx + 8, cy + 58, 7, BLACK);
            }
            "reader" => {
                // Open book with crisp spine + margin bookmark ribbon
                let left_pg = Rect::new(cx - 94, cy - 72, 92, 144);
                let right_pg = Rect::new(cx + 2, cy - 72, 92, 144);
                canvas.fill_rounded_rect(left_pg, 10, WHITE, Some((5, BLACK)));
                canvas.fill_rounded_rect(right_pg, 10, WHITE, Some((5, BLACK)));
                canvas.fill_rect(Rect::new(cx - 3, cy - 72, 6, 144), BLACK);
                for i in 0..4 {
                    let ly = cy - 42 + i * 26;
                    canvas.fill_rect(Rect::new(left_pg.x + 18, ly, 56, 5), DARK_GRAY);
                    canvas.fill_rect(Rect::new(right_pg.x + 18, ly, 56, 5), if i == 1 { BLACK } else { MID_GRAY });
                }
                // Bookmark tab at top right
                canvas.fill_rect(Rect::new(right_pg.x + 56, right_pg.y - 4, 22, 36), BLACK);
            }
            "manga" => {
                // Classic Japanese 3-panel manga page with action lines & speech bubble!
                let frame = Rect::new(cx - 76, cy - 82, 152, 164);
                canvas.fill_rounded_rect(frame, 10, WHITE, Some((5, BLACK)));
                // Top wide action panel (shaded with speed lines)
                let p1 = Rect::new(frame.x + 12, frame.y + 12, frame.w - 24, 62);
                canvas.fill_rect(p1, LIGHT_BG);
                canvas.stroke_rect(p1, 4, BLACK);
                canvas.draw_thick_line(p1.x + 8, p1.y + 14, p1.x + p1.w - 10, p1.y + 44, 5, BLACK);
                canvas.draw_thick_line(p1.x + 16, p1.y + 52, p1.x + p1.w - 20, p1.y + 18, 4, DARK_GRAY);
                // Bottom-left dramatic panel
                let p2 = Rect::new(frame.x + 12, frame.y + 84, 56, 68);
                canvas.fill_rect(p2, BLACK);
                canvas.fill_circle(p2.x + 28, p2.y + 34, 16, WHITE);
                // Bottom-right speech bubble panel
                let p3 = Rect::new(frame.x + 76, frame.y + 84, 64, 68);
                canvas.fill_rect(p3, WHITE);
                canvas.stroke_rect(p3, 4, BLACK);
                canvas.fill_rounded_rect(Rect::new(p3.x + 10, p3.y + 12, 44, 34), 14, WHITE, Some((3, BLACK)));
                canvas.fill_rect(Rect::new(p3.x + 20, p3.y + 24, 24, 5), BLACK);
                canvas.fill_rect(Rect::new(p3.x + 24, p3.y + 34, 16, 4), DARK_GRAY);
            }
            "fleet" => {
                // Live Mission Control radar hub + 4 satellite nodes
                canvas.draw_thick_line(cx, cy, cx - 64, cy - 52, 6, DARK_GRAY);
                canvas.draw_thick_line(cx, cy, cx + 64, cy - 52, 6, DARK_GRAY);
                canvas.draw_thick_line(cx, cy, cx - 64, cy + 52, 6, DARK_GRAY);
                canvas.draw_thick_line(cx, cy, cx + 64, cy + 52, 6, DARK_GRAY);
                canvas.fill_circle(cx, cy, 30, BLACK);
                canvas.fill_circle(cx, cy, 14, WHITE);
                canvas.fill_circle(cx - 64, cy - 52, 18, BLACK);
                canvas.fill_circle(cx + 64, cy - 52, 18, BLACK);
                canvas.fill_circle(cx - 64, cy + 52, 18, DARK_GRAY);
                canvas.fill_circle(cx + 64, cy + 52, 18, BLACK);
                canvas.fill_circle(cx + 64, cy + 52, 8, WHITE);
            }
            "games" => {
                // 2x2 e-ink arcade emblem (Wordle tile + Chess Knight + Crossword + Die)
                let sq = 76;
                let g = 14;
                let ox = cx - sq - g / 2;
                let oy = cy - sq - g / 2;
                let q1 = Rect::new(ox, oy, sq, sq);
                let q2 = Rect::new(ox + sq + g, oy, sq, sq);
                let q3 = Rect::new(ox, oy + sq + g, sq, sq);
                let q4 = Rect::new(ox + sq + g, oy + sq + g, sq, sq);
                canvas.fill_rounded_rect(q1, 14, BLACK, None);
                self.fonts.draw_centered(canvas, q1.x + sq / 2, q1.y + sq / 2, "W", 44.0, true, WHITE, Some(sq));
                canvas.fill_rounded_rect(q2, 14, WHITE, Some((4, BLACK)));
                self.fonts.draw_centered(canvas, q2.x + sq / 2, q2.y + sq / 2, "♞", 50.0, false, BLACK, Some(sq));
                canvas.fill_rounded_rect(q3, 14, RULE_GRAY, Some((4, BLACK)));
                self.fonts.draw_centered(canvas, q3.x + sq / 2, q3.y + sq / 2, "9", 42.0, true, BLACK, Some(sq));
                canvas.fill_rounded_rect(q4, 14, WHITE, Some((4, BLACK)));
                canvas.fill_circle(q4.x + 24, q4.y + 24, 8, BLACK);
                canvas.fill_circle(q4.x + sq - 24, q4.y + sq - 24, 8, BLACK);
                canvas.fill_circle(q4.x + sq / 2, q4.y + sq / 2, 8, BLACK);
            }
            "newspaper" => {
                // Classic NYT front-page broadsheet icon
                let page = Rect::new(cx - 86, cy - 82, 172, 164);
                canvas.fill_rounded_rect(page, 12, WHITE, Some((5, BLACK)));
                // Masthead bar
                canvas.fill_rect(Rect::new(page.x + 18, page.y + 20, page.w - 36, 18), BLACK);
                canvas.fill_rect(Rect::new(page.x + 18, page.y + 44, page.w - 36, 4), BLACK);
                // Left column article + lead photo block
                canvas.fill_rect(Rect::new(page.x + 18, page.y + 58, 66, 44), DARK_GRAY);
                canvas.fill_rect(Rect::new(page.x + 18, page.y + 114, 66, 6), BLACK);
                canvas.fill_rect(Rect::new(page.x + 18, page.y + 130, 66, 5), MID_GRAY);
                // Center rule + right column lines
                canvas.fill_rect(Rect::new(cx + 4, page.y + 56, 3, 92), BLACK);
                for i in 0..4 {
                    canvas.fill_rect(Rect::new(cx + 16, page.y + 62 + i * 22, 54, 6), if i == 0 { BLACK } else { MID_GRAY });
                }
            }
            "desk" => {
                // Two stacked proofs, the front one ticked: pages awaiting a verdict
                let back = Rect::new(cx - 58, cy - 88, 150, 150);
                canvas.fill_rounded_rect(back, 12, WHITE, Some((4, BLACK)));
                let front = Rect::new(cx - 92, cy - 62, 150, 150);
                canvas.fill_rounded_rect(front, 12, WHITE, Some((5, BLACK)));
                canvas.fill_rect(Rect::new(front.x + 22, front.y + 24, 106, 10), BLACK);
                canvas.fill_rect(Rect::new(front.x + 22, front.y + 48, 86, 6), MID_GRAY);
                canvas.fill_rect(Rect::new(front.x + 22, front.y + 66, 98, 6), MID_GRAY);
                canvas.draw_thick_line(front.x + 36, front.y + 108, front.x + 60, front.y + 130, 10, BLACK);
                canvas.draw_thick_line(front.x + 60, front.y + 130, front.x + 118, front.y + 86, 10, BLACK);
            }
            "builder" => {
                // Browser / Artifact window + bold </> code emblem
                let win = Rect::new(cx - 88, cy - 76, 176, 152);
                canvas.fill_rounded_rect(win, 16, WHITE, Some((5, BLACK)));
                canvas.fill_rect(Rect::new(win.x, win.y + 34, win.w, 4), BLACK);
                canvas.fill_circle(win.x + 22, win.y + 18, 6, BLACK);
                canvas.fill_circle(win.x + 42, win.y + 18, 6, BLACK);
                canvas.fill_circle(win.x + 62, win.y + 18, 6, BLACK);
                self.fonts.draw_centered(canvas, cx, cy + 16, "</>", 54.0, true, BLACK, Some(150));
            }
            "sheets" => {
                // Crisp 3x3 Excel grid + black [c] citation pill
                let grid = Rect::new(cx - 84, cy - 76, 168, 152);
                canvas.fill_rounded_rect(grid, 14, WHITE, Some((5, BLACK)));
                canvas.fill_rect(Rect::new(grid.x + 4, grid.y + 4, grid.w - 8, 36), LIGHT_BG);
                canvas.fill_rect(Rect::new(grid.x, grid.y + 40, grid.w, 4), BLACK);
                canvas.fill_rect(Rect::new(grid.x, grid.y + 80, grid.w, 3), RULE_GRAY);
                canvas.fill_rect(Rect::new(grid.x, grid.y + 116, grid.w, 3), RULE_GRAY);
                canvas.fill_rect(Rect::new(grid.x + 56, grid.y, 3, grid.h), RULE_GRAY);
                canvas.fill_rect(Rect::new(grid.x + 112, grid.y, 3, grid.h), RULE_GRAY);
                let c_pill = Rect::new(grid.x + 122, grid.y + 46, 36, 28);
                canvas.fill_rounded_rect(c_pill, 6, BLACK, None);
                self.fonts.draw_centered(canvas, c_pill.x + 18, c_pill.y + 14, "c", 20.0, true, WHITE, Some(30));
            }
            "brief" => {
                // Sun rising over horizon + bold newspaper headline bars
                canvas.fill_circle(cx, cy - 16, 44, BLACK);
                canvas.fill_circle(cx, cy - 16, 34, WHITE);
                canvas.fill_rect(Rect::new(cx - 92, cy - 12, 184, 96), WHITE);
                canvas.fill_rect(Rect::new(cx - 86, cy - 10, 172, 6), BLACK);
                // Sun rays
                canvas.draw_thick_line(cx, cy - 86, cx, cy - 70, 6, BLACK);
                canvas.draw_thick_line(cx - 64, cy - 64, cx - 52, cy - 52, 6, BLACK);
                canvas.draw_thick_line(cx + 64, cy - 64, cx + 52, cy - 52, 6, BLACK);
                // Front-page headlines below horizon
                canvas.fill_rect(Rect::new(cx - 74, cy + 12, 148, 12), BLACK);
                canvas.fill_rect(Rect::new(cx - 74, cy + 36, 108, 7), DARK_GRAY);
                canvas.fill_rect(Rect::new(cx - 74, cy + 54, 134, 7), MID_GRAY);
            }
            "meeting" => {
                // Checklist with checkmarks + action lines
                let card = Rect::new(cx - 78, cy - 82, 156, 164);
                canvas.fill_rounded_rect(card, 16, WHITE, Some((5, BLACK)));
                for i in 0..3 {
                    let y = card.y + 28 + i * 44;
                    let chk = Rect::new(card.x + 22, y, 26, 26);
                    canvas.fill_rounded_rect(chk, 5, if i < 2 { BLACK } else { WHITE }, Some((4, BLACK)));
                    canvas.fill_rect(Rect::new(card.x + 62, y + 8, 70, 9), if i < 2 { BLACK } else { MID_GRAY });
                }
            }
            "art" => {
                // Framed artwork with bold geometric mountain + sun
                let frame = Rect::new(cx - 84, cy - 76, 168, 152);
                canvas.fill_rounded_rect(frame, 14, WHITE, Some((5, BLACK)));
                canvas.fill_circle(frame.x + 124, frame.y + 38, 18, BLACK);
                canvas.draw_thick_line(frame.x + 18, frame.y + 126, frame.x + 68, frame.y + 52, 8, BLACK);
                canvas.draw_thick_line(frame.x + 68, frame.y + 52, frame.x + 112, frame.y + 112, 8, BLACK);
                canvas.draw_thick_line(frame.x + 96, frame.y + 92, frame.x + 124, frame.y + 70, 7, BLACK);
                canvas.draw_thick_line(frame.x + 124, frame.y + 70, frame.x + 150, frame.y + 126, 7, BLACK);
            }
            "xfeed" => {
                // Bold X lettermark for the X.com feed
                canvas.draw_thick_line(cx - 58, cy - 58, cx + 58, cy + 58, 20, BLACK);
                canvas.draw_thick_line(cx + 58, cy - 58, cx - 58, cy + 58, 20, BLACK);
            }
            "desktop" => {
                // Crisp desktop monitor + stand + cursor arrow
                let screen_r = Rect::new(cx - 84, cy - 72, 168, 114);
                canvas.fill_rounded_rect(screen_r, 14, WHITE, Some((6, BLACK)));
                canvas.fill_rect(Rect::new(screen_r.x + 14, screen_r.y + 14, screen_r.w - 28, 18), LIGHT_BG);
                canvas.fill_rect(Rect::new(cx - 12, cy + 42, 24, 24), BLACK);
                canvas.fill_rounded_rect(Rect::new(cx - 48, cy + 64, 96, 12), 4, BLACK, None);
                canvas.draw_thick_line(cx - 14, cy - 18, cx + 22, cy + 16, 8, BLACK);
                canvas.fill_circle(cx - 14, cy - 18, 9, BLACK);
            }
            _ => {
                // Overlapping chat bubbles
                let b1 = Rect::new(cx - 84, cy - 72, 128, 92);
                let b2 = Rect::new(cx - 40, cy - 16, 124, 88);
                canvas.fill_rounded_rect(b1, 20, WHITE, Some((5, BLACK)));
                canvas.fill_rect(Rect::new(b1.x + 22, b1.y + 28, 80, 7), BLACK);
                canvas.fill_rect(Rect::new(b1.x + 22, b1.y + 48, 56, 7), MID_GRAY);
                canvas.fill_rounded_rect(b2, 20, BLACK, None);
                canvas.fill_rect(Rect::new(b2.x + 22, b2.y + 28, 76, 7), WHITE);
                canvas.fill_rect(Rect::new(b2.x + 22, b2.y + 48, 52, 7), LIGHT_BG);
            }
        }
    }


    fn paper_strip_text(&self) -> (String, String) {
        let mode_str = if self.cfg.ruled_paper { "Ruled" } else { "Blank" };
        let strokes_str = if self.paper_strokes.is_empty() {
            "Ready".to_string()
        } else if self.paper_strokes.len() == 1 {
            "1 stroke".to_string()
        } else {
            format!("{} strokes", self.paper_strokes.len())
        };
        let page_num = self.paper_page_idx + 1;
        let page_total = self.paper_pages.len().max(1);
        let host = self.cfg.active_host_label();
        (
            format!("Paper · Page {page_num}/{page_total}"),
            format!("{mode_str}  ·  {strokes_str}  ·  {host} {}", self.bridge_status),
        )
    }

    fn draw_paper(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let (title, sub) = self.paper_strip_text();
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            &title,
            &sub,
            Some(("Next >", BtnAction::PaperNextPage)),
        );
        // "< Prev" page switcher pill right beside "Next >"
        let prev_r = Rect::new(w - 498, 22, 224, 82);
        self.draw_button(canvas, prev_r, "< Prev", false, BtnAction::PaperPrevPage);

        let bar_h = 112;
        let bar_y = top + 8;
        let is_streaming = self.pending_paper_job.is_some();
        let specs: [(&str, bool, BtnAction); PAPER_KEYS as usize] = [
            ("Pages", false, BtnAction::Pages(PagesKey::Open)),
            ("New", false, BtnAction::PaperNew),
            ("Undo", false, BtnAction::PaperUndo),
            ("Clear", false, BtnAction::PaperClear),
            ("Chat", false, BtnAction::PaperChat),
            ("Type", false, BtnAction::PaperType),
            if is_streaming {
                ("Stop", true, BtnAction::PaperCancel)
            } else {
                ("Send", true, BtnAction::PaperSend)
            },
        ];
        for (i, (lbl, prim, act)) in specs.into_iter().enumerate() {
            self.draw_button(canvas, Self::paper_key_rect(w, i as i32), lbl, prim, act);
        }

        let div_y = bar_y + bar_h - 4;
        canvas.fill_rect(Rect::new(0, div_y, w, 4), BLACK);

        let crect = Self::paper_crect(w, h);
        self.canvas_rect = crect;
        let view = self.paper_view;
        // Layer order: ruled paper -> inline attachments -> inline Hermes text -> user stylus strokes ON TOP
        self.paint_paper_background(canvas, crect, view);
        self.draw_paper_inline_attachments(canvas, crect);
        self.draw_paper_inline_replies(canvas, crect);
        self.paint_paper_strokes(canvas, crect, view);
        self.draw_zoom_pill(canvas, crect, view);
    }

    fn draw_zoom_pill(&mut self, canvas: &mut Canvas, crect: Rect, view: CanvasView) {
        let py = crect.y + crect.h - 92;
        let out_r = Rect::new(28, py, 82, 68);
        let pct_r = Rect::new(118, py, 136, 68);
        let in_r = Rect::new(262, py, 82, 68);
        let pct_lbl = format!("{}%", (view.zoom * 100.0).round() as i32);
        let moved = (view.zoom - 1.0).abs() > 0.02 || view.pan_x.abs() > 8.0 || view.pan_y.abs() > 8.0;
        self.draw_button(canvas, out_r, "-", false, BtnAction::ViewZoomOut);
        self.draw_button(canvas, pct_r, &pct_lbl, moved, BtnAction::ViewZoomReset);
        self.draw_button(canvas, in_r, "+", false, BtnAction::ViewZoomIn);
    }

    fn paint_paper_background(&self, canvas: &mut Canvas, crect: Rect, view: CanvasView) {
        canvas.fill_rect(crect, WHITE);
        if self.cfg.ruled_paper {
            // Endless ruled lines in world coordinates (supports infinite vertical pan & smooth zoom!)
            let world_top = view.pan_y;
            let world_bot = view.pan_y + crect.h as f32 / view.zoom;
            let k_start = ((world_top - 110.0) / 84.0).floor() as i32;
            let k_end = ((world_bot - 110.0) / 84.0).ceil() as i32;
            for k in k_start.max(0)..=k_end {
                let wy = 110 + k * 84;
                let (_, sy) = view.world_to_screen(crect, 0, wy);
                if sy >= crect.y + 4 && sy < crect.y + crect.h - 4 {
                    canvas.fill_rect(Rect::new(48, sy, crect.w - 96, 2), RULE_GRAY);
                }
            }
        }
        if self.paper_strokes.is_empty()
            && self.active_paper_stroke.is_none()
            && self.paper_replies.is_empty()
            && self.paper_attachments.is_empty()
        {
            self.fonts.draw_centered(
                canvas,
                crect.x + crect.w / 2,
                crect.y + 58,
                "Write anywhere, drag with finger to pan, or tap +/- to zoom.",
                27.0,
                false,
                MID_GRAY,
                Some(crect.w - 120),
            );
        }
    }


    fn paint_paper_strokes(&self, canvas: &mut Canvas, crect: Rect, view: CanvasView) {
        for s in &self.paper_strokes {
            draw_stroke_view(canvas, crect, s, view, None);
        }
        if let Some(ref s) = self.active_paper_stroke {
            draw_stroke_view(canvas, crect, s, view, None);
        }
    }


    fn paper_content_bottom_world_y(&self, crect: Rect) -> i32 {
        self.content_bottom_world_y(&self.paper_strokes, &self.paper_replies, &self.paper_attachments, crect)
    }

    fn page_bottom_world_y(&self, page: &PaperPage, crect: Rect) -> i32 {
        self.content_bottom_world_y(&page.strokes, &page.replies, &page.attachments, crect)
    }

    fn content_bottom_world_y(&self, strokes: &[Stroke], replies: &[PaperReply], attachments: &[PaperAttachment], crect: Rect) -> i32 {
        let lowest = |dots: bool| {
            strokes.iter().filter(|s| dots || !is_stray_micro_dot(s)).flat_map(|s| s.points.iter()).map(|p| p.1).max()
        };
        let ink = lowest(false).or_else(|| lowest(true));
        let answers = replies
            .iter()
            .filter(|r| !r.text.trim().is_empty() || !r.waiting.is_empty())
            .map(|r| self.reply_bottom_world_y(r, crect))
            .max();
        let pictures = attachments.iter().map(|a| a.start_y + a.world_h).max();
        ink.into_iter().chain(answers).chain(pictures).max().unwrap_or(110).max(110)
    }

    /// The keys above the page, from the left.
    fn paper_key_rect(w: i32, place: i32) -> Rect {
        let key_w = (w - 36 - 14 * (PAPER_KEYS - 1)) / PAPER_KEYS;
        Rect::new(18 + place * (key_w + 14), 136, key_w, 96)
    }

    /// Where the page lies on the screen, below the title and the keys.
    fn paper_crect(w: i32, h: i32) -> Rect {
        Rect::new(0, 248, w, h - 248)
    }

    fn paper_attachment_card_world_rect(att: &PaperAttachment, crect: Rect) -> Rect {
        let card_x = 76;
        let card_w = (crect.w - 152).max(600);
        Rect::new(card_x, att.start_y, card_w, att.world_h)
    }

    fn build_paper_attachment_from_png(
        &mut self,
        meta: &PaperAttachmentMeta,
        png_bytes: &[u8],
        desired_y: i32,
        host_label: &str,
        crect: Rect,
    ) -> Option<PaperAttachment> {
        let decoded = Canvas::decode_image(png_bytes).ok()?;
        let cache_key = format!("{}-p{}", meta.id, meta.page.max(1));
        let cache_file = self.store.save_paper_media_png(&cache_key, png_bytes)?;
        let img_w = (decoded.width as f32).max(1.0);
        let img_h = (decoded.height as f32).max(1.0);
        let card_w = (crect.w - 152).max(600) as f32;
        let inner_w = (card_w - 16.0).max(400.0);
        let footer_h = 52.0;
        let raw_img_h = (inner_w * (img_h / img_w)).clamp(240.0, 1620.0);
        let total_h = (raw_img_h + footer_h + 16.0).round() as i32;
        let start_y = desired_y.max(80);
        self.paper_media_cache.insert(cache_file.clone(), decoded);
        Some(PaperAttachment {
            id: meta.id.clone(),
            title: if meta.title.is_empty() {
                "Attachment".to_string()
            } else {
                meta.title.clone()
            },
            format: if meta.format.is_empty() {
                "image".to_string()
            } else {
                meta.format.clone()
            },
            page: meta.page.max(1),
            page_count: meta.page_count.max(1),
            start_y,
            world_h: total_h.max(280),
            cache_file,
            host: host_label.to_string(),
        })
    }

    fn ensure_paper_attachment_canvas(&mut self, cache_file: &str) -> bool {
        if cache_file.is_empty() {
            return false;
        }
        if self.paper_media_cache.contains_key(cache_file) {
            return true;
        }
        if let Some(c) = self.store.load_paper_media_canvas(cache_file) {
            self.paper_media_cache.insert(cache_file.to_string(), c);
            return true;
        }
        false
    }

    fn draw_paper_inline_attachments(&mut self, canvas: &mut Canvas, crect: Rect) {
        if self.paper_attachments.is_empty() {
            return;
        }
        let view = self.paper_view;
        let atts = self.paper_attachments.clone();
        for (idx, att) in atts.iter().enumerate() {
            let world_card = Self::paper_attachment_card_world_rect(att, crect);
            let (sx0, sy0) = view.world_to_screen(crect, world_card.x, world_card.y);
            let (sx1, sy1) = view.world_to_screen(crect, world_card.x + world_card.w, world_card.y + world_card.h);
            let sw = (sx1 - sx0).max(1);
            let sh = (sy1 - sy0).max(1);
            if sy1 < crect.y || sy0 >= crect.y + crect.h {
                continue;
            }
            let card_rect = Rect::new(sx0, sy0, sw, sh);
            let clipped = card_rect.clamp(crect.x + crect.w, crect.y + crect.h);
            let vis_top = clipped.y.max(crect.y);
            let vis_bot = (clipped.y + clipped.h).min(crect.y + crect.h);
            if vis_bot <= vis_top {
                continue;
            }
            let vis_left = clipped.x.max(crect.x);
            let vis_right = (clipped.x + clipped.w).min(crect.x + crect.w);
            let vis_card = Rect::new(vis_left, vis_top, vis_right - vis_left, vis_bot - vis_top);
            if vis_card.w <= 2 || vis_card.h <= 2 {
                continue;
            }

            // Soft white breathing wash behind visual so ruled lines never cut through artwork/HTML/PDFs
            let wash_top = (vis_top - 12).max(crect.y);
            let wash_bot = (vis_bot + 12).min(crect.y + crect.h);
            canvas.fill_rect(
                Rect::new((vis_left - 12).max(crect.x), wash_top, (vis_card.w + 24).min(crect.w), (wash_bot - wash_top).max(1)),
                WHITE,
            );

            // Clean gallery hairline frame (replaces chunky wireframe box)
            let footer_h = ((52.0 * view.zoom).round() as i32).clamp(34, 72);
            let pad = ((8.0 * view.zoom).round() as i32).max(3);
            let body_dest = Rect::new(
                sx0 + pad,
                sy0 + pad,
                (sw - pad * 2).max(1),
                (sh - footer_h - pad * 2).max(1),
            );
            let clip_body = Rect::new(
                crect.x + 2,
                crect.y + 2,
                (crect.w - 4).max(1),
                (crect.h - 4).max(1),
            );
            if self.ensure_paper_attachment_canvas(&att.cache_file) {
                if let Some(img) = self.paper_media_cache.get(&att.cache_file) {
                    let scale = (body_dest.w as f32 / img.width as f32).min(body_dest.h as f32 / img.height as f32);
                    let fit_w = ((img.width as f32 * scale).round() as i32).max(1);
                    let fit_h = ((img.height as f32 * scale).round() as i32).max(1);
                    let fit_rect = Rect::new(
                        body_dest.x + (body_dest.w - fit_w) / 2,
                        body_dest.y + (body_dest.h - fit_h) / 2,
                        fit_w,
                        fit_h,
                    );
                    canvas.blit_scaled_clipped_gray(img, fit_rect, clip_body);
                    // Subtle 2px hairline border around the actual visual
                    let frame_top = fit_rect.y.max(crect.y);
                    let frame_bot = (fit_rect.y + fit_rect.h).min(crect.y + crect.h);
                    let frame_left = fit_rect.x.max(crect.x);
                    let frame_right = (fit_rect.x + fit_rect.w).min(crect.x + crect.w);
                    if frame_bot > frame_top + 4 && frame_right > frame_left + 4 {
                        canvas.stroke_rect(
                            Rect::new(frame_left, frame_top, frame_right - frame_left, frame_bot - frame_top),
                            2,
                            MID_GRAY,
                        );
                    }
                }
            } else {
                self.fonts.draw_centered(
                    canvas,
                    vis_card.x + vis_card.w / 2,
                    vis_card.y + vis_card.h / 2,
                    "Rendering preview…",
                    26.0,
                    false,
                    MID_GRAY,
                    Some(vis_card.w - 40),
                );
            }

            // Quiet caption footer strip below visual (title + discreet controls)
            let foot_y = sy1 - footer_h;
            if foot_y >= crect.y && foot_y + footer_h <= crect.y + crect.h - 104 {
                let caption = if att.page_count > 1 {
                    format!("{}  ·  Page {}/{}", att.title, att.page, att.page_count)
                } else {
                    att.title.clone()
                };
                let right_ctrl_w = if att.page_count > 1 { 216 } else { 64 };
                self.fonts.draw_text(
                    canvas,
                    vis_left + 8,
                    foot_y + ((footer_h - 24) / 2).max(4),
                    &caption,
                    (22.0 * view.zoom).clamp(16.0, 30.0),
                    false,
                    DARK_GRAY,
                    Some((vis_card.w - right_ctrl_w - 20).max(120)),
                );
                let btn_h = (footer_h - 8).clamp(30, 52);
                let btn_y = foot_y + (footer_h - btn_h) / 2;
                let mut rx = vis_right - 4;
                let rm_r = Rect::new(rx - 52, btn_y, 52, btn_h);
                self.draw_button(canvas, rm_r, "×", false, BtnAction::PaperAttachmentRemove(idx));
                rx -= 60;
                if att.page_count > 1 {
                    let next_r = Rect::new(rx - 64, btn_y, 64, btn_h);
                    self.draw_button(canvas, next_r, ">", att.page < att.page_count, BtnAction::PaperAttachmentNextPage(idx));
                    rx -= 72;
                    let prev_r = Rect::new(rx - 64, btn_y, 64, btn_h);
                    self.draw_button(canvas, prev_r, "<", att.page > 1, BtnAction::PaperAttachmentPrevPage(idx));
                }
            }
        }
    }


    fn draw_paper_files(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let host = self.cfg.active_host_label();
        let sub = if self.paper_file_query.is_empty() {
            format!("PDFs, images, Word docs & spreadsheets on {host} — tap Drop to place on Paper")
        } else {
            format!("Filter: '{}' · {} file(s) found on {host}", self.paper_file_query, self.paper_files.len())
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Paper", BtnAction::PaperBackFromFiles)),
            "Attach File to Paper",
            &sub,
            Some(("Refresh", BtnAction::PaperOpenFiles)),
        );

        let bar_y = top + 12;
        self.draw_button(canvas, Rect::new(36, bar_y, 260, 82), "Search Files", false, BtnAction::PaperSearchFiles);
        self.draw_button(canvas, Rect::new(316, bar_y, 220, 82), "Refresh", false, BtnAction::PaperOpenFiles);

        let mut y = bar_y + 106;
        let files = self.paper_files.clone();
        if files.is_empty() {
            self.fonts.draw_centered(
                canvas,
                w / 2,
                h / 2,
                "No PDFs, images, Word docs, or spreadsheets found in watched folders.",
                30.0,
                false,
                DARK_GRAY,
                Some(w - 160),
            );
            return;
        }
        let row_h = 114;
        for f in files.into_iter().take(15) {
            if y + row_h > h - 40 {
                break;
            }
            let r = Rect::new(36, y, w - 72, row_h - 14);
            canvas.fill_rounded_rect(r, 14, WHITE, Some((3, BLACK)));
            let kb = (f.size as f32 / 1024.0).max(0.1);
            let ext_tag = if f.ext.is_empty() {
                f.format.to_ascii_uppercase()
            } else {
                f.ext.to_ascii_uppercase()
            };
            let badge = Rect::new(r.x + 18, r.y + 22, 114, 54);
            canvas.fill_rounded_rect(badge, 8, BLACK, None);
            self.fonts.draw_centered(
                canvas,
                badge.x + badge.w / 2,
                badge.y + badge.h / 2,
                &ext_tag,
                22.0,
                true,
                WHITE,
                Some(102),
            );
            self.fonts.draw_text(canvas, r.x + 150, r.y + 18, &f.name, 30.0, true, BLACK, Some(r.w - 374));
            let meta = format!("Folder: {}  ·  {kb:.1} KB", f.folder);
            self.fonts.draw_text(canvas, r.x + 150, r.y + 56, &meta, 23.0, false, DARK_GRAY, Some(r.w - 374));
            let drop_r = Rect::new(r.x + r.w - 196, r.y + 14, 174, 72);
            self.draw_button(canvas, drop_r, "Drop", true, BtnAction::PaperAttachFilePath(f.path.clone()));
            y += row_h;
        }
    }


    fn reply_bottom_world_y(&self, reply: &PaperReply, crect: Rect) -> i32 {
        let top_wy = reply.start_y.max(80);
        let mut wy = top_wy + 32; // compact speaker label strip
        let text_w_world = (crect.w - 188).max(200);
        let blocks = parse_rich_paper_blocks(&reply.text);
        for blk in &blocks {
            match blk {
                RichPaperBlock::Rule => wy += 28,
                RichPaperBlock::H1(t) => {
                    let n = self.fonts.wrap_lines(t, 42.0, true, text_w_world).len().max(1) as i32;
                    wy += n * 52 + 18;
                }
                RichPaperBlock::H2(t) => {
                    let n = self.fonts.wrap_lines(t, 35.0, true, text_w_world).len().max(1) as i32;
                    wy += 10 + n * 48 + 8;
                }
                RichPaperBlock::Code(lines) => {
                    let mut total_lines = 0i32;
                    for ln in lines {
                        total_lines += self
                            .fonts
                            .wrap_mono_lines(ln, 26.0, text_w_world - 52)
                            .len()
                            .max(1) as i32;
                    }
                    wy += total_lines.max(1) * 38 + 30;
                }
                RichPaperBlock::Quote(lines) => {
                    let mut total_lines = 0i32;
                    for ln in lines {
                        total_lines += self
                            .fonts
                            .wrap_script_lines(ln, 38.0, text_w_world - 52)
                            .len()
                            .max(1) as i32;
                    }
                    wy += total_lines.max(1) * 50 + 28;
                }
                RichPaperBlock::Table { headers, rows } => {
                    let col_ws = compute_table_col_widths(headers, rows, text_w_world);
                    let hdr_lines = headers
                        .iter()
                        .enumerate()
                        .map(|(ci, h)| {
                            let cw = (col_ws.get(ci).copied().unwrap_or(140) - 24).max(60);
                            wrap_inline_spans(&self.fonts, h, 28.0, cw).len().max(1) as i32
                        })
                        .max()
                        .unwrap_or(1);
                    let mut th = hdr_lines * 40 + 20;
                    for row in rows {
                        let r_lines = (0..col_ws.len())
                            .map(|ci| {
                                let cell = row.get(ci).map(|s| s.as_str()).unwrap_or("");
                                let cw = (col_ws[ci] - 24).max(60);
                                wrap_inline_spans(&self.fonts, cell, 28.0, cw).len().max(1) as i32
                            })
                            .max()
                            .unwrap_or(1);
                        th += r_lines * 40 + 18;
                    }
                    wy += th + 18;
                }
                RichPaperBlock::Bullet(_, rich) => {
                    let n = wrap_inline_spans(&self.fonts, rich, 35.0, text_w_world - 48)
                        .len()
                        .max(1) as i32;
                    wy += n * 48 + 10;
                }
                RichPaperBlock::Paragraph(rich) => {
                    let n = wrap_inline_spans(&self.fonts, rich, 36.0, text_w_world)
                        .len()
                        .max(1) as i32;
                    wy += n * 50 + 14;
                }
            }
        }
        wy.max(top_wy + 64)
    }

    /// The place kept for the answer to a note in the outbox.
    fn draw_waiting_answer(&self, canvas: &mut Canvas, crect: Rect, reply: &PaperReply) {
        let view = self.paper_view;
        let (x0, y0) = view.world_to_screen(crect, 62, reply.start_y);
        let (x1, y1) = view.world_to_screen(crect, crect.w - 62, reply.start_y + 64);
        if y0 < crect.y || y1 > crect.y + crect.h - 100 {
            return;
        }
        let card = Rect::new(x0, y0, x1 - x0, y1 - y0);
        canvas.fill_rounded_rect(card, 12, WHITE, Some((2, MID_GRAY)));
        let text = format!("{} answers here once this note is sent.", reply.host);
        let size = (27.0 * view.zoom).clamp(14.0, 54.0);
        self.fonts.draw_text(canvas, x0 + 26, y0 + (card.h - size as i32) / 2 - 2, &text, size, false, DARK_GRAY, Some(card.w - 52));
    }

    /// Renders ALL stacked turns (typed `YOU` notes + model replies) as crisp e-ink editorial passages:
    /// full-bleed white wash clearing ruled lines cleanly, speaker & latency header (`MODESTY · 1.8s` / `● LIVE`),
    /// true inline **bold** and monospace `code` pills, pixel-aligned monospace code/ASCII cards,
    /// multi-line wrapped Markdown tables, and a live streaming cursor.
    fn draw_paper_inline_replies(&mut self, canvas: &mut Canvas, crect: Rect) {
        if self.paper_replies.is_empty() {
            return;
        }
        let streaming_idx = self
            .pending_paper_job
            .as_ref()
            .filter(|j| j.page_idx == self.paper_page_idx)
            .map(|j| j.reply_idx);
        let replies = self.paper_replies.clone();
        let view = self.paper_view;
        let label_sz = (22.0 * view.zoom).clamp(14.0, 44.0);
        let h1_sz = (42.0 * view.zoom).clamp(21.0, 84.0);
        let h2_sz = (35.0 * view.zoom).clamp(18.0, 70.0);
        let body_sz = (36.0 * view.zoom).clamp(18.0, 72.0);
        let bullet_sz = (35.0 * view.zoom).clamp(18.0, 70.0);
        let quote_sz = (38.0 * view.zoom).clamp(19.0, 76.0);
        let code_sz = (26.0 * view.zoom).clamp(14.0, 52.0);
        let table_sz = (28.0 * view.zoom).clamp(15.0, 56.0);
        let text_w_world = (crect.w - 188).max(200);
        let text_x_world = 96;
        let ink_color: u8 = BLACK;
        let safe_bottom = crect.y + crect.h - 108;

        for (r_idx, reply) in replies.iter().enumerate() {
            let is_live = streaming_idx == Some(r_idx);
            if reply.text.trim().is_empty() {
                if !reply.waiting.is_empty() {
                    self.draw_waiting_answer(canvas, crect, reply);
                } else if is_live && r_idx > 0 && self.paper_pages.get(self.paper_page_idx).is_some_and(|p| p.title == replies[r_idx - 1].text) {
                    // A talk about a line of the Today page: looking it up takes a while, and an empty page looks dead.
                    let (x, y) = view.world_to_screen(crect, text_x_world, reply.start_y.max(80));
                    if y >= crect.y && y + 60 < safe_bottom {
                        let (left, _) = view.world_to_screen(crect, 42, 0);
                        canvas.fill_rect(Rect::new(left.max(0), y - 6, crect.w - 2 * left.max(0), 74), WHITE);
                        self.fonts.draw_text(canvas, x, y, &format!("{} is looking this up…", reply.host), h1_sz, true, BLACK, Some(crect.w - x - 64));
                    }
                }
                continue;
            }
            let is_user_note = reply.host.eq_ignore_ascii_case("you");
            let top_wy = reply.start_y.max(80);
            let bot_wy = self.reply_bottom_world_y(reply, crect);

            // Full-bleed white editorial wash cleanly covering ruled lines (x=42..w-42, zero left stubs)
            let (wx0, wy0) = view.world_to_screen(crect, 42, top_wy - 16);
            let (wx1, wy1) = view.world_to_screen(crect, crect.w - 42, bot_wy + 12);
            if wy1 >= crect.y && wy0 < crect.y + crect.h {
                let wash_top = wy0.max(crect.y);
                let wash_bot = wy1.min(crect.y + crect.h - 102);
                let wash_left = wx0.max(crect.x);
                let wash_right = wx1.min(crect.x + crect.w);
                if wash_bot > wash_top && wash_right > wash_left {
                    if is_user_note {
                        canvas.fill_rounded_rect(
                            Rect::new(wash_left, wash_top, wash_right - wash_left, wash_bot - wash_top),
                            14,
                            LIGHT_BG,
                            Some((2, RULE_GRAY)),
                        );
                    } else {
                        canvas.fill_rect(
                            Rect::new(wash_left, wash_top, wash_right - wash_left, wash_bot - wash_top),
                            WHITE,
                        );
                    }
                }
                // Crisp vertical marginalia accent bar
                let (tx, ty0) = view.world_to_screen(crect, 62, top_wy);
                let (_, ty1) = view.world_to_screen(crect, 62, bot_wy - 8);
                let bar_top = ty0.max(crect.y + 4);
                let bar_bot = ty1.min(safe_bottom);
                if bar_bot > bar_top + 6 && tx >= crect.x && tx < crect.x + crect.w {
                    let bw = (4.0 * view.zoom).round().clamp(2.0, 7.0) as i32;
                    let bar_col = if is_live || is_user_note { BLACK } else { DARK_GRAY };
                    canvas.fill_rect(Rect::new(tx, bar_top, bw, bar_bot - bar_top), bar_col);
                }
            }

            // Compact speaker attribution + timing tag at top of each turn
            {
                let host_name = if reply.host.trim().is_empty() {
                    "HERMES".to_string()
                } else {
                    reply.host.trim().to_ascii_uppercase()
                };
                let tag = if is_live {
                    format!("● {host_name}  ·  LIVE")
                } else if is_user_note {
                    "YOU  ·  TYPED".to_string()
                } else if reply.elapsed_ms >= 200 {
                    format!("{host_name}  ·  {:.1}s", reply.elapsed_ms as f32 / 1000.0)
                } else {
                    host_name
                };
                let (lx, ly) = view.world_to_screen(crect, text_x_world, top_wy - 2);
                if ly >= crect.y - 12 && ly < safe_bottom {
                    self.fonts.draw_text(
                        canvas,
                        lx,
                        ly,
                        &tag,
                        label_sz,
                        true,
                        BLACK,
                        Some((crect.w - lx - 64).max(120)),
                    );
                }
            }

            let mut wy = top_wy + 32;
            let blocks = parse_rich_paper_blocks(&reply.text);
            let block_count = blocks.len();
            for (b_idx, blk) in blocks.iter().enumerate() {
                let is_last_block = is_live && b_idx + 1 == block_count;
                match blk {
                    RichPaperBlock::Rule => {
                        let (sx, sy) = view.world_to_screen(crect, text_x_world, wy + 12);
                        if sy >= crect.y && sy < safe_bottom {
                            let rw = ((text_w_world as f32 * 0.65) * view.zoom).round() as i32;
                            canvas.fill_rect(Rect::new(sx, sy, rw.min(crect.w - sx - 64).max(40), 2), MID_GRAY);
                        }
                        wy += 28;
                    }
                    RichPaperBlock::H1(title) => {
                        let wrapped = self.fonts.wrap_lines(title, 42.0, true, text_w_world);
                        for (i, line) in wrapped.iter().enumerate() {
                            let (sx, sy) = view.world_to_screen(crect, text_x_world, wy);
                            if sy >= crect.y - 16 && sy < safe_bottom {
                                let drawn_w = self.fonts.draw_text(
                                    canvas,
                                    sx,
                                    sy,
                                    line,
                                    h1_sz,
                                    true,
                                    BLACK,
                                    Some((crect.w - sx - 64).max(120)),
                                );
                                if i + 1 == wrapped.len() {
                                    if is_last_block {
                                        draw_stream_cursor(canvas, sx + drawn_w + 6, sy, h1_sz, view.zoom);
                                    }
                                    let uw = ((text_w_world as f32 * 0.34) * view.zoom).round() as i32;
                                    canvas.fill_rect(Rect::new(sx, sy + (h1_sz as i32) + 8, uw.min(crect.w - sx - 64), 2), DARK_GRAY);
                                }
                            }
                            wy += 52;
                        }
                        wy += 18;
                    }
                    RichPaperBlock::H2(title) => {
                        wy += 10;
                        let wrapped = self.fonts.wrap_lines(title, 35.0, true, text_w_world);
                        for (i, line) in wrapped.iter().enumerate() {
                            let (sx, sy) = view.world_to_screen(crect, text_x_world, wy);
                            if sy >= crect.y - 16 && sy < safe_bottom {
                                let drawn_w = self.fonts.draw_text(
                                    canvas,
                                    sx,
                                    sy,
                                    line,
                                    h2_sz,
                                    true,
                                    BLACK,
                                    Some((crect.w - sx - 64).max(120)),
                                );
                                if is_last_block && i + 1 == wrapped.len() {
                                    draw_stream_cursor(canvas, sx + drawn_w + 6, sy, h2_sz, view.zoom);
                                }
                            }
                            wy += 48;
                        }
                        wy += 8;
                    }
                    RichPaperBlock::Quote(raw_lines) => {
                        let mut wrapped_all = Vec::new();
                        for ln in raw_lines {
                            let wls = self.fonts.wrap_script_lines(ln, 38.0, text_w_world - 52);
                            if wls.is_empty() {
                                wrapped_all.push(String::new());
                            } else {
                                wrapped_all.extend(wls);
                            }
                        }
                        let q_h = wrapped_all.len().max(1) as i32 * 50 + 16;
                        let (bx, by0) = view.world_to_screen(crect, text_x_world, wy - 4);
                        let (_, by1) = view.world_to_screen(crect, text_x_world, wy + q_h);
                        let vis_t = by0.max(crect.y);
                        let vis_b = by1.min(safe_bottom);
                        if vis_b > vis_t + 4 {
                            let bw = ((text_w_world as f32) * view.zoom).round().min((crect.w - bx - 64) as f32) as i32;
                            if bw > 80 {
                                canvas.fill_rounded_rect(Rect::new(bx, vis_t, bw, vis_b - vis_t), 10, LIGHT_BG, None);
                                canvas.fill_rect(Rect::new(bx, vis_t, 5, vis_b - vis_t), DARK_GRAY);
                            }
                        }
                        let mut qy = wy + 6;
                        let total_ql = wrapped_all.len();
                        for (qi, line) in wrapped_all.iter().enumerate() {
                            let (sx, sy) = view.world_to_screen(crect, text_x_world + 26, qy);
                            if sy >= crect.y - 16 && sy < safe_bottom {
                                let drawn_w = self.fonts.draw_script_text(
                                    canvas,
                                    sx,
                                    sy,
                                    line,
                                    quote_sz,
                                    DARK_GRAY,
                                    Some((crect.w - sx - 72).max(120)),
                                );
                                if is_last_block && qi + 1 == total_ql {
                                    draw_stream_cursor(canvas, sx + drawn_w + 6, sy, quote_sz * 0.85, view.zoom);
                                }
                            }
                            qy += 50;
                        }
                        wy += q_h + 12;
                    }
                    RichPaperBlock::Code(raw_lines) => {
                        let mut wrapped_all = Vec::new();
                        for ln in raw_lines {
                            let wls = self.fonts.wrap_mono_lines(ln, 26.0, text_w_world - 52);
                            if wls.is_empty() {
                                wrapped_all.push(String::new());
                            } else {
                                wrapped_all.extend(wls);
                            }
                        }
                        let c_h = wrapped_all.len().max(1) as i32 * 38 + 18;
                        let (bx, by0) = view.world_to_screen(crect, text_x_world, wy - 4);
                        let (_, by1) = view.world_to_screen(crect, text_x_world, wy + c_h);
                        let vis_t = by0.max(crect.y);
                        let vis_b = by1.min(safe_bottom);
                        if vis_b > vis_t + 4 {
                            let bw = ((text_w_world as f32) * view.zoom).round().min((crect.w - bx - 64) as f32) as i32;
                            if bw > 80 {
                                canvas.fill_rounded_rect(Rect::new(bx, vis_t, bw, vis_b - vis_t), 12, LIGHT_BG, Some((2, RULE_GRAY)));
                            }
                        }
                        let mut cy = wy + 8;
                        let total_cl = wrapped_all.len();
                        for (ci, line) in wrapped_all.iter().enumerate() {
                            let (sx, sy) = view.world_to_screen(crect, text_x_world + 22, cy);
                            if sy >= crect.y - 16 && sy < safe_bottom {
                                let drawn_w = self.fonts.draw_mono_text(
                                    canvas,
                                    sx,
                                    sy,
                                    line,
                                    code_sz,
                                    BLACK,
                                    Some((crect.w - sx - 72).max(120)),
                                );
                                if is_last_block && ci + 1 == total_cl {
                                    draw_stream_cursor(canvas, sx + drawn_w + 6, sy, code_sz, view.zoom);
                                }
                            }
                            cy += 38;
                        }
                        wy += c_h + 12;
                    }
                    RichPaperBlock::Table { headers, rows } => {
                        let col_ws = compute_table_col_widths(headers, rows, text_w_world);
                        let ncols = col_ws.len().max(1);
                        let mut col_xs = Vec::with_capacity(ncols);
                        let mut acc_x = text_x_world;
                        for &cw in &col_ws {
                            col_xs.push(acc_x);
                            acc_x += cw;
                        }

                        // Pre-wrap header + every body row so row heights fit multi-line cells cleanly!
                        let hdr_wrapped: Vec<Vec<Vec<StyledWord>>> = (0..ncols)
                            .map(|ci| {
                                let txt = headers.get(ci).map(|s| s.as_str()).unwrap_or("");
                                let cw = (col_ws[ci] - 24).max(60);
                                wrap_inline_spans(&self.fonts, txt, 28.0, cw)
                            })
                            .collect();
                        let hdr_h = hdr_wrapped.iter().map(|v| v.len().max(1) as i32).max().unwrap_or(1) * 40 + 20;

                        let mut row_wrapped: Vec<(i32, Vec<Vec<Vec<StyledWord>>>)> = Vec::with_capacity(rows.len());
                        let mut total_h = hdr_h;
                        for row in rows {
                            let cells_w: Vec<Vec<Vec<StyledWord>>> = (0..ncols)
                                .map(|ci| {
                                    let txt = row.get(ci).map(|s| s.as_str()).unwrap_or("");
                                    let cw = (col_ws[ci] - 24).max(60);
                                    wrap_inline_spans(&self.fonts, txt, 28.0, cw)
                                })
                                .collect();
                            let rh = cells_w.iter().map(|v| v.len().max(1) as i32).max().unwrap_or(1) * 40 + 18;
                            total_h += rh;
                            row_wrapped.push((rh, cells_w));
                        }

                        // Draw rounded outer table card + shaded header strip
                        let (tbx, tby0) = view.world_to_screen(crect, text_x_world, wy);
                        let (_, tby1) = view.world_to_screen(crect, text_x_world, wy + total_h);
                        let (_, hby1) = view.world_to_screen(crect, text_x_world, wy + hdr_h);
                        let tbw = ((text_w_world as f32) * view.zoom)
                            .round()
                            .min((crect.w - tbx - 56) as f32) as i32;
                        let vis_t = tby0.max(crect.y);
                        let vis_b = tby1.min(safe_bottom);
                        if vis_b > vis_t + 6 && tbw > 120 {
                            canvas.fill_rounded_rect(
                                Rect::new(tbx, vis_t, tbw, vis_b - vis_t),
                                10,
                                WHITE,
                                Some((2, DARK_GRAY)),
                            );
                            let h_top = tby0.max(crect.y) + 2;
                            let h_bot = hby1.min(safe_bottom);
                            if h_bot > h_top + 4 {
                                canvas.fill_rect(Rect::new(tbx + 2, h_top, (tbw - 4).max(1), h_bot - h_top), LIGHT_BG);
                                canvas.fill_rect(Rect::new(tbx + 2, h_bot - 2, (tbw - 4).max(1), 2), BLACK);
                            }
                            // Subtle vertical column dividers
                            for &cx_w in col_xs.iter().skip(1) {
                                let (vx, _) = view.world_to_screen(crect, cx_w, wy);
                                if vx > tbx + 4 && vx < tbx + tbw - 4 {
                                    canvas.fill_rect(Rect::new(vx, vis_t + 2, 1, (vis_b - vis_t - 4).max(1)), RULE_GRAY);
                                }
                            }
                        }

                        // Paint header cells (always bold)
                        for (ci, lines) in hdr_wrapped.iter().enumerate() {
                            let mut cy = wy + 10;
                            let cw_scr = (((col_ws[ci] - 24).max(40)) as f32 * view.zoom).round() as i32;
                            for ln in lines {
                                let (sx, sy) = view.world_to_screen(crect, col_xs[ci] + 12, cy);
                                if sy >= crect.y - 16 && sy < safe_bottom {
                                    // Render header words bold while preserving code pills
                                    let bold_ln: Vec<StyledWord> = ln
                                        .iter()
                                        .map(|w| StyledWord {
                                            text: w.text.clone(),
                                            style: if w.style == InlineStyle::Code {
                                                InlineStyle::Code
                                            } else {
                                                InlineStyle::Bold
                                            },
                                            space_before: w.space_before,
                                        })
                                        .collect();
                                    draw_inline_line(&self.fonts, canvas, sx, sy, &bold_ln, table_sz, view.zoom, BLACK, cw_scr);
                                }
                                cy += 40;
                            }
                        }

                        // Paint wrapped body rows
                        let mut ry = wy + hdr_h;
                        let n_rows = row_wrapped.len();
                        for (ri, (rh, cells_w)) in row_wrapped.iter().enumerate() {
                            for (ci, lines) in cells_w.iter().enumerate() {
                                let mut cy = ry + 9;
                                let cw_scr = (((col_ws[ci] - 24).max(40)) as f32 * view.zoom).round() as i32;
                                for (li, ln) in lines.iter().enumerate() {
                                    let (sx, sy) = view.world_to_screen(crect, col_xs[ci] + 12, cy);
                                    if sy >= crect.y - 16 && sy < safe_bottom {
                                        let drawn_w = draw_inline_line(
                                            &self.fonts,
                                            canvas,
                                            sx,
                                            sy,
                                            ln,
                                            table_sz,
                                            view.zoom,
                                            ink_color,
                                            cw_scr,
                                        );
                                        if is_last_block && ri + 1 == n_rows && ci + 1 == ncols && li + 1 == lines.len() {
                                            draw_stream_cursor(canvas, sx + drawn_w + 6, sy, table_sz, view.zoom);
                                        }
                                    }
                                    cy += 40;
                                }
                            }
                            ry += *rh;
                            if ri + 1 < n_rows {
                                let (_, dsy) = view.world_to_screen(crect, text_x_world, ry);
                                if dsy > crect.y + 4 && dsy < safe_bottom && tbw > 40 {
                                    canvas.fill_rect(Rect::new(tbx + 2, dsy, (tbw - 4).max(1), 1), RULE_GRAY);
                                }
                            }
                        }
                        wy += total_h + 18;
                    }
                    RichPaperBlock::Bullet(marker, rich) => {
                        let wrapped = wrap_inline_spans(&self.fonts, rich, 35.0, text_w_world - 48);
                        let total_wl = wrapped.len();
                        for (i, line) in wrapped.iter().enumerate() {
                            let (sx, sy) = view.world_to_screen(crect, text_x_world + 44, wy);
                            if sy >= crect.y - 16 && sy < safe_bottom {
                                if i == 0 {
                                    let (mx, my) = view.world_to_screen(crect, text_x_world + 8, wy);
                                    if marker == "•" {
                                        canvas.fill_circle(
                                            mx + 8,
                                            my + (bullet_sz * 0.52) as i32,
                                            (4.5 * view.zoom).round().max(2.0) as i32,
                                            BLACK,
                                        );
                                    } else {
                                        self.fonts.draw_text(canvas, mx, my, marker, bullet_sz, true, BLACK, Some(44));
                                    }
                                }
                                let drawn_w = draw_inline_line(
                                    &self.fonts,
                                    canvas,
                                    sx,
                                    sy,
                                    line,
                                    bullet_sz,
                                    view.zoom,
                                    ink_color,
                                    (crect.w - sx - 64).max(120),
                                );
                                if is_last_block && i + 1 == total_wl {
                                    draw_stream_cursor(canvas, sx + drawn_w + 6, sy, bullet_sz, view.zoom);
                                }
                            }
                            wy += 48;
                        }
                        wy += 10;
                    }
                    RichPaperBlock::Paragraph(rich) => {
                        let wrapped = wrap_inline_spans(&self.fonts, rich, 36.0, text_w_world);
                        let total_wl = wrapped.len();
                        for (i, line) in wrapped.iter().enumerate() {
                            let (sx, sy) = view.world_to_screen(crect, text_x_world, wy);
                            if sy >= crect.y - 16 && sy < safe_bottom {
                                let drawn_w = draw_inline_line(
                                    &self.fonts,
                                    canvas,
                                    sx,
                                    sy,
                                    line,
                                    body_sz,
                                    view.zoom,
                                    ink_color,
                                    (crect.w - sx - 64).max(120),
                                );
                                if is_last_block && i + 1 == total_wl {
                                    draw_stream_cursor(canvas, sx + drawn_w + 6, sy, body_sz, view.zoom);
                                }
                            }
                            wy += 50;
                        }
                        wy += 14;
                    }
                }
            }
        }

        // Floating "↓ Write" jump pill at top-right whenever content extends below viewport
        let bottom_wy = self.paper_content_bottom_world_y(crect);
        let (_, bottom_sy) = view.world_to_screen(crect, 0, bottom_wy);
        if bottom_sy > crect.y + crect.h - 40 {
            let jr = Rect::new(crect.w - 196, crect.y + 16, 168, 60);
            self.draw_button(canvas, jr, "↓ Write", false, BtnAction::PaperJumpBottom);
        }

        // Subtle bottom-right "Full" pill to open the complete scrollable thread view
        let btn_y = crect.y + crect.h - 92;
        let fr = Rect::new(crect.w - 206, btn_y, 164, 68);
        self.draw_button(canvas, fr, "Full", false, BtnAction::PaperReplyExpand);
    }

    fn active_desktop_host_id(&self) -> String {
        self.desktop_hosts
            .get(self.desktop_host_idx)
            .map(|h| h.id.clone())
            .unwrap_or_else(|| "local".to_string())
    }

    fn active_desktop_host_label(&self) -> String {
        self.desktop_hosts
            .get(self.desktop_host_idx)
            .map(|h| {
                if h.label.trim().is_empty() {
                    h.id.clone()
                } else {
                    h.label.clone()
                }
            })
            .unwrap_or_else(|| self.cfg.active_host_label())
    }

    fn draw_remote_desktop(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let pc_label = self.active_desktop_host_label();
        let title = format!("Desktop · {pc_label}");
        let auto_lbl = if self.desktop_live_auto { "Auto ON" } else { "Manual" };
        let pc_count = self.desktop_hosts.len().max(1);
        let sub = format!(
            "Tap screen to {}  ·  {auto_lbl}  ·  PC {}/{pc_count}",
            self.desktop_click_mode.label(),
            (self.desktop_host_idx + 1).min(pc_count)
        );
        let right_btn = if self.desktop_hosts.len() > 1 {
            Some(("Switch PC", BtnAction::DesktopNextHost))
        } else {
            Some(("Refresh", BtnAction::DesktopRefresh))
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            &title,
            &sub,
            right_btn,
        );

        let bar_h = 98;
        let bar_y = top + 6;
        let mode_lbl = self.desktop_click_mode.label();
        let rot_lbl = self.desktop_rotation.label();
        let live_lbl = if self.desktop_live_auto { "Auto*" } else { "Auto" };
        let specs: [(&str, bool, BtnAction); 8] = [
            ("Refresh", false, BtnAction::DesktopRefresh),
            (rot_lbl, self.desktop_rotation.is_landscape(), BtnAction::DesktopRotate),
            (mode_lbl, true, BtnAction::DesktopCycleClickMode),
            ("Scr ▲", false, BtnAction::DesktopScrollUp),
            ("Scr ▼", false, BtnAction::DesktopScrollDown),
            ("Type", false, BtnAction::DesktopOpenKeyboard),
            ("Keys", self.desktop_keys_open, BtnAction::DesktopToggleKeys),
            (live_lbl, self.desktop_live_auto, BtnAction::DesktopToggleAuto),
        ];
        let pad_x = 18;
        let gap = 10;
        let btn_w = (w - pad_x * 2 - gap * 7) / 8;
        for (i, (lbl, prim, act)) in specs.into_iter().enumerate() {
            let r = Rect::new(pad_x + i as i32 * (btn_w + gap), bar_y, btn_w, bar_h - 14);
            self.draw_button(canvas, r, lbl, prim, act);
        }

        let mut vp_top = bar_y + bar_h;
        if self.desktop_keys_open {
            let key_h = 78;
            let keys: [(&str, &str); 8] = [
                ("Enter", "return"),
                ("Esc", "escape"),
                ("Tab", "tab"),
                ("Back", "backspace"),
                ("Ctrl+C", "ctrl+c"),
                ("Ctrl+V", "ctrl+v"),
                ("Alt+Tab", "alt+tab"),
                ("Win", "super"),
            ];
            let kw = (w - pad_x * 2 - gap * 7) / 8;
            for (i, (lbl, code)) in keys.into_iter().enumerate() {
                let r = Rect::new(pad_x + i as i32 * (kw + gap), vp_top, kw, key_h - 10);
                self.draw_button(canvas, r, lbl, false, BtnAction::DesktopKey(code.to_string()));
            }
            vp_top += key_h + 4;
        }

        let margin = 18;
        let vp = Rect::new(margin, vp_top + 4, w - margin * 2, (h - vp_top - 24).max(200));
        canvas.fill_rounded_rect(vp, 12, LIGHT_BG, Some((3, BLACK)));

        if let Some(ref raw_img) = self.desktop_image {
            let rotated_storage;
            let img = match self.desktop_rotation {
                DesktopRotation::Portrait => raw_img,
                DesktopRotation::LandscapeCw => {
                    rotated_storage = raw_img.rotate_90_cw();
                    &rotated_storage
                }
                DesktopRotation::LandscapeCcw => {
                    rotated_storage = raw_img.rotate_90_ccw();
                    &rotated_storage
                }
            };
            let pad = 6;
            let inner = Rect::new(vp.x + pad, vp.y + pad, (vp.w - pad * 2).max(1), (vp.h - pad * 2).max(1));
            let scale = (inner.w as f32 / img.width.max(1) as f32)
                .min(inner.h as f32 / img.height.max(1) as f32);
            let fit_w = ((img.width as f32 * scale).round() as i32).max(1);
            let fit_h = ((img.height as f32 * scale).round() as i32).max(1);
            let fit_rect = Rect::new(
                inner.x + (inner.w - fit_w) / 2,
                inner.y + (inner.h - fit_h) / 2,
                fit_w,
                fit_h,
            );
            canvas.blit_scaled_clipped_gray(img, fit_rect, inner);
            canvas.stroke_rect(fit_rect, 2, BLACK);
            self.desktop_fit_rect = fit_rect;
        } else {
            self.desktop_fit_rect = Rect::new(0, 0, 0, 0);
            self.fonts.draw_centered(
                canvas,
                vp.x + vp.w / 2,
                vp.y + vp.h / 2 - 28,
                "Connecting to Remote PC…",
                36.0,
                true,
                BLACK,
                Some(vp.w - 80),
            );
            self.fonts.draw_centered(
                canvas,
                vp.x + vp.w / 2,
                vp.y + vp.h / 2 + 28,
                "Tap Refresh to capture the desktop screen.",
                26.0,
                false,
                DARK_GRAY,
                Some(vp.w - 80),
            );
        }
    }

    fn open_remote_desktop(&mut self, display: &mut Display) {
        self.screen = Screen::RemoteDesktop;
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to control your PC.");
            self.render(display, Waveform::Gl16);
            return;
        }
        self.render(display, Waveform::Gl16);
        self.draw_busy_banner(display, "Connecting to PC desktop…");
        if let Ok(hosts) = self.bridge.desktop_hosts(&self.cfg) {
            if !hosts.is_empty() {
                self.desktop_hosts = hosts;
                if self.desktop_host_idx >= self.desktop_hosts.len() {
                    self.desktop_host_idx = 0;
                }
            }
        }
        self.refresh_remote_desktop(display, false);
    }

    fn refresh_remote_desktop(&mut self, display: &mut Display, quiet: bool) {
        if self.cfg.air_gap {
            if !quiet {
                self.set_toast("Air-Gap ON · Cannot refresh remote desktop.");
                self.render(display, Waveform::Du);
            }
            return;
        }
        let host_id = self.active_desktop_host_id();
        let (w, h) = if self.desktop_rotation.is_landscape() {
            (
                (display.height() - 280).clamp(1000, 2200),
                (display.width() - 48).clamp(800, 1800),
            )
        } else {
            (
                (display.width() - 48).max(800),
                (display.height() - 280).max(800),
            )
        };
        if !quiet {
            let lbl = self.active_desktop_host_label();
            self.draw_busy_banner(display, &format!("Capturing {lbl}…"));
        }
        self.desktop_last_refresh = Instant::now();
        match self.bridge.desktop_frame(&self.cfg, &host_id, w, h) {
            Ok(png) => match Canvas::decode_image(&png) {
                Ok(img) => {
                    self.desktop_image = Some(img);
                    self.bridge_status = "Online".to_string();
                    self.render(display, if quiet { Waveform::Du } else { Waveform::Gl16 });
                }
                Err(e) => {
                    if !quiet {
                        self.set_toast(format!("Frame decode error: {e}"));
                        self.render(display, Waveform::Du);
                    }
                }
            },
            Err(e) => {
                if !quiet {
                    self.set_toast(format!("Desktop: {e}"));
                    self.render(display, Waveform::Du);
                }
            }
        }
    }

    fn send_desktop_input(
        &mut self,
        action: &str,
        x: Option<f32>,
        y: Option<f32>,
        text: Option<&str>,
        key: Option<&str>,
        display: &mut Display,
    ) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Cannot send desktop input.");
            self.render(display, Waveform::Du);
            return;
        }
        let host_id = self.active_desktop_host_id();
        match self.bridge.desktop_input(&self.cfg, &host_id, action, x, y, text, key) {
            Ok(()) => {
                std::thread::sleep(std::time::Duration::from_millis(180));
                self.refresh_remote_desktop(display, true);
            }
            Err(e) => {
                self.set_toast(format!("Input failed: {e}"));
                self.render(display, Waveform::Du);
            }
        }
    }

    fn open_builder_url(&mut self, url: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to capture web pages.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, &format!("Capturing web page…"));
        match self.bridge.publish_live_page_url(&self.cfg, url, "snapshot") {
            Ok(meta) => {
                self.live_revision = meta.revision;
                self.live_title = meta.title.clone();
                self.live_origin = meta.origin.filter(|o| o.is_present());
                self.builder_strokes.clear();
                self.builder_labels.clear();
                self.store.save_strokes("builder", &self.builder_strokes);
                self.sync_builder_render_and_source(display);
                self.set_toast(format!("Loaded web page: {}", self.live_title));
                self.screen = Screen::Builder;
                self.render(display, Waveform::Gc16Full);
            }
            Err(e) => {
                self.set_toast(format!("Web page failed: {e}"));
                self.screen = Screen::Builder;
                self.render(display, Waveform::Gl16);
            }
        }
    }

    fn live_origin_label(&self) -> Option<String> {
        self.live_origin
            .as_ref()
            .filter(|o| o.is_present())
            .map(LivePageOrigin::display_label)
    }

    fn builder_strip_text(&self) -> (String, String) {
        let title = if self.live_image.is_some() && !self.live_title.is_empty() {
            self.live_title.clone()
        } else {
            "Sketch page".to_string()
        };
        let state_str = if self.live_image.is_some() {
            "Live HTML"
        } else {
            "Blueprint Grid"
        };
        let markup_str = if self.builder_strokes.is_empty() {
            "No markups".to_string()
        } else if self.builder_strokes.len() == 1 {
            "1 markup".to_string()
        } else {
            format!("{} markups", self.builder_strokes.len())
        };
        let host = self.cfg.active_host_label();
        let sub = match self.live_origin_label() {
            Some(lbl) => format!("{state_str}  ·  {markup_str}  ·  from: {lbl}"),
            None => format!("{state_str}  ·  {markup_str}  ·  {host}"),
        };
        (title, sub)
    }

    fn draw_builder(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        if self.desk_item.is_some() && !self.desk_more {
            self.draw_review(canvas, w, h);
            return;
        }
        let (title, sub) = self.builder_strip_text();
        let origin_label = self.live_origin_label();
        let total_artifacts = self.builder_pages.len() + self.builder_deployed.len();
        let pages_lbl = if total_artifacts == 0 {
            "Library".to_string()
        } else {
            format!("Library ({total_artifacts})")
        };
        let reviewing = self.desk_item.is_some();
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Desk", BtnAction::OpenDesk)),
            &title,
            &sub,
            Some(if reviewing { ("Fewer tools", BtnAction::DeskToggleMore) } else { (pages_lbl.as_str(), BtnAction::BuilderOpenPages) }),
        );

        let bar_h = 104;
        let bar_y = top + 6;
        let action_lbl = if origin_label.is_some() {
            "Send"
        } else if self.live_image.is_some() {
            "Apply"
        } else {
            "Build"
        };
        let specs: [(&str, bool, BtnAction); 7] = [
            ("New", false, BtnAction::BuilderNewPage),
            ("Undo", false, BtnAction::BuilderUndo),
            ("Clear", false, BtnAction::BuilderClear),
            ("Code", false, BtnAction::BuilderOpenCode),
            ("Deploy", false, BtnAction::BuilderDeployCurrent),
            ("Prompt", false, BtnAction::BuilderPrompt),
            (action_lbl, true, BtnAction::BuilderApply),
        ];
        let pad_x = 18;
        let gap = 12;
        let btn_w = (w - pad_x * 2 - gap * 6) / 7;
        for (i, (lbl, prim, act)) in specs.into_iter().enumerate() {
            let r = Rect::new(pad_x + i as i32 * (btn_w + gap), bar_y, btn_w, bar_h - 14);
            self.draw_button(canvas, r, lbl, prim, act);
        }

        // Compact Wireframe Drawing Tool Strip (makes sketching clean layouts effortless on e-ink!)
        let tool_y = bar_y + bar_h - 2;
        let tool_h = 74;
        canvas.fill_rect(Rect::new(0, tool_y - 4, w, tool_h + 6), LIGHT_BG);
        let tools: [(&str, BuilderTool); 7] = [
            ("Pen", BuilderTool::Pen),
            ("Box", BuilderTool::Box),
            ("2-Col", BuilderTool::Split2),
            ("Line", BuilderTool::Line),
            ("Circle", BuilderTool::Circle),
            ("+ Label", BuilderTool::Label),
            ("Erase", BuilderTool::Erase),
        ];
        for (i, (lbl, tool)) in tools.into_iter().enumerate() {
            let r = Rect::new(pad_x + i as i32 * (btn_w + gap), tool_y + 2, btn_w, tool_h - 10);
            let active = self.builder_tool == tool;
            let (fill, fg) = if active { (BLACK, WHITE) } else { (WHITE, BLACK) };
            canvas.fill_rounded_rect(r, 10, fill, Some((if active { 4 } else { 2 }, BLACK)));
            self.fonts.draw_centered(
                canvas,
                r.x + r.w / 2,
                r.y + r.h / 2,
                lbl,
                26.0,
                true,
                fg,
                Some(r.w - 12),
            );
            self.buttons.push(HitButton {
                rect: r,
                action: BtnAction::BuilderSelectTool(tool),
            });
        }

        let div_y = tool_y + tool_h + 2;
        canvas.fill_rect(Rect::new(0, div_y, w, 4), BLACK);

        let crect = Rect::new(0, div_y + 4, w, h - (div_y + 4));
        self.canvas_rect = crect;
        let view = self.builder_view;
        self.paint_builder_canvas(canvas, crect, view);
        if self.builder_prompt_pad_open {
            self.draw_builder_prompt_pad(canvas, w, h);
        } else {
            self.draw_zoom_pill(canvas, crect, view);
        }
    }


    fn draw_builder_prompt_pad(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        // Clear underlying canvas buttons so taps target the Prompt Pad cleanly
        self.buttons.clear();
        let pad_h = 980;
        let pad_y = h - pad_h;
        let header_h = 112;
        let panel = Rect::new(0, pad_y, w, pad_h);

        // Crisp dark top divider & header bar
        canvas.fill_rect(panel, WHITE);
        canvas.fill_rect(Rect::new(0, pad_y, w, 6), BLACK);
        canvas.fill_rect(Rect::new(0, pad_y + 6, w, header_h), LIGHT_BG);
        canvas.fill_rect(Rect::new(0, pad_y + 6 + header_h, w, 3), BLACK);

        self.fonts.draw_text(
            canvas,
            32,
            pad_y + 24,
            "Write Prompt for Hermes",
            34.0,
            true,
            BLACK,
            Some(520),
        );
        self.fonts.draw_text(
            canvas,
            32,
            pad_y + 68,
            "Handwrite layout, design, or live data instructions below",
            22.0,
            false,
            DARK_GRAY,
            Some(640),
        );

        let btn_y = pad_y + 20;
        let btn_h = 80;
        self.draw_button(canvas, Rect::new(w - 1012, btn_y, 198, btn_h), "Type (KB)", false, BtnAction::BuilderPromptKeyboard);
        self.draw_button(canvas, Rect::new(w - 798, btn_y, 148, btn_h), "Undo", false, BtnAction::BuilderPromptUndo);
        self.draw_button(canvas, Rect::new(w - 634, btn_y, 154, btn_h), "Clear", false, BtnAction::BuilderPromptClear);
        self.draw_button(canvas, Rect::new(w - 464, btn_y, 174, btn_h), "Cancel", false, BtnAction::BuilderPromptCancel);
        self.draw_button(canvas, Rect::new(w - 274, btn_y, 246, btn_h), "Send", true, BtnAction::BuilderPromptSend);

        let write_rect = Rect::new(0, pad_y + 6 + header_h + 3, w, pad_h - header_h - 9);
        self.builder_prompt_rect = write_rect;
        canvas.fill_rect(write_rect, WHITE);

        // Crisp ruled lines inside the handwriting prompt pad
        let mut ly = write_rect.y + 92;
        while ly < write_rect.y + write_rect.h - 28 {
            canvas.fill_rect(Rect::new(48, ly, w - 96, 2), RULE_GRAY);
            ly += 86;
        }
        if self.builder_prompt_strokes.is_empty() && self.active_builder_prompt_stroke.is_none() {
            self.fonts.draw_centered(
                canvas,
                w / 2,
                write_rect.y + 52,
                "Write with your pen here (e.g. 'Add 5-day weather forecast & stock sparklines')…",
                25.0,
                false,
                MID_GRAY,
                Some(w - 120),
            );
        }
        for s in &self.builder_prompt_strokes {
            draw_stroke_on(canvas, write_rect, s, None);
        }
        if let Some(ref s) = self.active_builder_prompt_stroke {
            draw_stroke_on(canvas, write_rect, s, None);
        }
    }


    fn paint_builder_canvas(&self, canvas: &mut Canvas, crect: Rect, view: CanvasView) {
        if let Some(ref img) = self.live_image {
            canvas.blit_viewport_gray(img, crect, view.zoom, view.pan_x, view.pan_y);
        } else {
            // Distinct blueprint dot-grid wireframe canvas (supports zoom & pan!)
            canvas.fill_rect(crect, WHITE);
            let step = 64;
            let world_left = view.pan_x;
            let world_right = view.pan_x + crect.w as f32 / view.zoom;
            let world_top = view.pan_y;
            let world_bot = view.pan_y + crect.h as f32 / view.zoom;
            let gx0 = (world_left / step as f32).floor() as i32;
            let gx1 = (world_right / step as f32).ceil() as i32;
            let gy0 = (world_top / step as f32).floor() as i32;
            let gy1 = (world_bot / step as f32).ceil() as i32;
            let dot_sz = (4.0 * view.zoom).round().clamp(2.0, 8.0) as i32;
            for gy in gy0..=gy1 {
                let (_, sy) = view.world_to_screen(crect, 0, gy * step);
                if sy < crect.y + 8 || sy >= crect.y + crect.h - 8 {
                    continue;
                }
                for gx in gx0..=gx1 {
                    let (sx, _) = view.world_to_screen(crect, gx * step, 0);
                    if sx >= crect.x + 8 && sx < crect.x + crect.w - 8 {
                        canvas.fill_rect(Rect::new(sx, sy, dot_sz, dot_sz), MID_GRAY);
                    }
                }
            }
            if self.builder_strokes.is_empty()
                && self.builder_labels.is_empty()
                && self.active_builder_stroke.is_none()
            {
                let box_r = Rect::new(crect.x + crect.w / 2 - 580, crect.y + 56, 1160, 86);
                canvas.fill_rounded_rect(box_r, 14, WHITE, Some((2, RULE_GRAY)));
                self.fonts.draw_centered(
                    canvas,
                    box_r.x + box_r.w / 2,
                    box_r.y + box_r.h / 2,
                    "Use Box, 2-Col, Line, Circle, + Label, or Pen to wireframe -> tap Build.",
                    26.0,
                    false,
                    DARK_GRAY,
                    Some(box_r.w - 36),
                );
            }
        }
        for s in &self.builder_strokes {
            draw_stroke_view(canvas, crect, s, view, None);
        }
        if let Some(ref s) = self.active_builder_stroke {
            draw_stroke_view(canvas, crect, s, view, None);
        }
        for lbl in &self.builder_labels {
            let (sx, sy) = view.world_to_screen(crect, lbl.x, lbl.y);
            if sx < crect.x - 400 || sx > crect.x + crect.w + 20 || sy < crect.y - 60 || sy > crect.y + crect.h + 20 {
                continue;
            }
            let font_sz = (32.0 * view.zoom).clamp(18.0, 56.0);
            let measured = self.fonts.measure_width(&lbl.text, font_sz, true);
            let pill_w = (measured + 36).clamp(96, crect.w - 40);
            let pill_h = (font_sz * 1.65).round() as i32;
            let pr = Rect::new(sx.max(crect.x + 6), (sy - pill_h / 2).max(crect.y + 6), pill_w, pill_h);
            canvas.fill_rounded_rect(pr, 8, WHITE, Some((3, BLACK)));
            self.fonts.draw_text(
                canvas,
                pr.x + 18,
                pr.y + (pill_h as f32 * 0.20) as i32,
                &lbl.text,
                font_sz,
                true,
                BLACK,
                Some(pr.w - 24),
            );
        }
    }


    fn draw_builder_pages(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let build_count = self.builder_pages.len();
        let dep_count = self.builder_deployed.len();
        let sub = format!(
            "{build_count} pages  ·  {dep_count} deployed  ·  HTML, PDF, Word, Excel, images"
        );
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Page", BtnAction::BuilderBackToCanvas)),
            "Library",
            &sub,
            Some(("Save", BtnAction::BuilderSaveCurrent)),
        );

        let pad = 44;
        let mut y = top + 24;

        // Distinct Build Artifacts vs Deployed Artifacts section tabs
        let tab_gap = 20;
        let tab_w = (w - pad * 2 - tab_gap) / 2;
        let build_tab = Rect::new(pad, y, tab_w, 96);
        let dep_tab = Rect::new(pad + tab_w + tab_gap, y, tab_w, 96);
        let build_lbl = format!("Pages ({build_count})");
        let dep_lbl = format!("Deployed ({dep_count})");
        self.draw_button(canvas, build_tab, &build_lbl, !self.builder_show_deployed, BtnAction::BuilderTabBuild);
        self.draw_button(canvas, dep_tab, &dep_lbl, self.builder_show_deployed, BtnAction::BuilderTabDeployed);
        y += 120;

        if !self.builder_show_deployed {
            let new_r = Rect::new(pad, y, w - pad * 2, 104);
            self.draw_button(
                canvas,
                new_r,
                "+  New blank page",
                false,
                BtnAction::BuilderNewPage,
            );
            y += 126;

            if self.builder_pages.is_empty() {
                self.fonts.draw_centered(
                    canvas,
                    w / 2,
                    h / 2 + 60,
                    "No build artifacts yet. Build a page with Hermes or import PDF/DOCX/XLSX/Images.",
                    31.0,
                    false,
                    DARK_GRAY,
                    Some(w - 120),
                );
                return;
            }

            let row_h = 140;
            let max_rows = ((h - y - 40) / (row_h + 18)).max(1) as usize;
            let items: Vec<BuilderPageSummary> = self.builder_pages.iter().take(max_rows).cloned().collect();
            let active_id = self.builder_active_page_id.clone();

            for pg in items {
                let is_active = active_id.as_deref() == Some(pg.id.as_str());
                let r = Rect::new(pad, y, w - pad * 2, row_h);
                let fill = if is_active { LIGHT_BG } else { WHITE };
                canvas.fill_rounded_rect(r, 16, fill, Some((if is_active { 5 } else { 3 }, BLACK)));

                let fmt_tag = pg.format.to_ascii_uppercase();
                let title = if pg.title.is_empty() { "Untitled Artifact".to_string() } else { pg.title.clone() };
                let deployed_tag = if !pg.deploy_slug.is_empty() { "  [LIVE]" } else { "" };
                self.fonts.draw_text(
                    canvas,
                    r.x + 32,
                    r.y + 26,
                    &format!("[{fmt_tag}]  {title}{deployed_tag}"),
                    32.0,
                    true,
                    BLACK,
                    Some(r.w - 480),
                );
                let kb = (pg.bytes as f32 / 1024.0).max(0.1);
                let date_part = pg.updated_at.get(..16).unwrap_or(&pg.updated_at).replace('T', " ");
                let meta = format!("{kb:.1} KB  ·  {} pg  ·  {date_part}", pg.page_count.max(1));
                self.fonts.draw_text(canvas, r.x + 32, r.y + 80, &meta, 24.0, false, DARK_GRAY, Some(r.w - 480));

                let open_r = Rect::new(r.x + r.w - 412, r.y + 24, 186, 90);
                let del_r = Rect::new(r.x + r.w - 208, r.y + 24, 182, 90);
                self.draw_button(canvas, open_r, "Open", !is_active, BtnAction::BuilderSelectPage(pg.id.clone()));
                self.draw_button(canvas, del_r, "Delete", false, BtnAction::BuilderDeletePage(pg.id));
                y += row_h + 18;
            }
        } else {
            if self.builder_deployed.is_empty() {
                self.fonts.draw_centered(
                    canvas,
                    w / 2,
                    h / 2 + 40,
                    "No deployed artifacts yet. Open an HTML build and tap Deploy to publish an interactive live app.",
                    31.0,
                    false,
                    DARK_GRAY,
                    Some(w - 140),
                );
                return;
            }
            let row_h = 148;
            let max_rows = ((h - y - 40) / (row_h + 18)).max(1) as usize;
            let items: Vec<DeployedArtifact> = self.builder_deployed.iter().take(max_rows).cloned().collect();
            for dep in items {
                let r = Rect::new(pad, y, w - pad * 2, row_h);
                canvas.fill_rounded_rect(r, 16, WHITE, Some((4, BLACK)));
                self.fonts.draw_text(
                    canvas,
                    r.x + 32,
                    r.y + 24,
                    &format!("LIVE  ·  {}", dep.title),
                    33.0,
                    true,
                    BLACK,
                    Some(r.w - 480),
                );
                let url_line = format!("{}  ·  {}", dep.deploy_path, dep.deployed_at.get(..16).unwrap_or(&dep.deployed_at).replace('T', " "));
                self.fonts.draw_text(canvas, r.x + 32, r.y + 82, &url_line, 24.0, false, DARK_GRAY, Some(r.w - 480));

                let fork_r = Rect::new(r.x + r.w - 432, r.y + 28, 198, 90);
                let unpub_r = Rect::new(r.x + r.w - 216, r.y + 28, 192, 90);
                self.draw_button(canvas, fork_r, "Fork Edit", true, BtnAction::BuilderForkDeployed(dep.slug.clone()));
                self.draw_button(canvas, unpub_r, "Unpub", false, BtnAction::BuilderUnpublishDeployed(dep.slug));
                y += row_h + 18;
            }
        }
    }


    fn draw_newspaper(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let ed_title = self
            .news_edition
            .as_ref()
            .filter(|e| !e.title.is_empty())
            .map(|e| e.title.clone())
            .unwrap_or_else(|| "The Morning Hermes".to_string());
        let src_lbl = self
            .news_edition
            .as_ref()
            .filter(|e| !e.source.is_empty())
            .map(|e| e.source.clone())
            .unwrap_or_else(|| "curated".to_string());
        let is_brief = src_lbl == "executive-daily-agenda";
        let host = self.cfg.active_host_label();
        let sub = if is_brief {
            format!("Daily Agenda ({host})  ·  Check off items or mark up with pen")
        } else {
            format!("Curated Broadsheet ({src_lbl})  ·  AI on page ({host})")
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            &ed_title,
            &sub,
            Some(("Topics", BtnAction::NewsTopics)),
        );

        let bar_h = 112;
        let bar_y = top + 8;
        let specs: [(&str, bool, BtnAction); 6] = [
            ("Edition", false, BtnAction::NewsRefresh),
            ("Daily Brief", is_brief, BtnAction::OpenMorningBrief),
            ("Undo", false, BtnAction::NewsUndo),
            ("Clear", false, BtnAction::NewsClear),
            ("Ask AI", false, BtnAction::NewsPrompt),
            ("Apply Ink", true, BtnAction::NewsApply),
        ];
        let pad_x = 18;
        let gap = 14;
        let btn_w = (w - pad_x * 2 - gap * 5) / 6;
        for (i, (lbl, prim, act)) in specs.into_iter().enumerate() {
            let r = Rect::new(pad_x + i as i32 * (btn_w + gap), bar_y, btn_w, bar_h - 16);
            self.draw_button(canvas, r, lbl, prim, act);
        }

        let div_y = bar_y + bar_h - 4;
        canvas.fill_rect(Rect::new(0, div_y, w, 4), BLACK);
        let crect = Rect::new(0, div_y + 4, w, h - (div_y + 4));
        self.canvas_rect = crect;
        let view = self.news_view;

        if let Some(ref img) = self.news_image {
            canvas.blit_viewport_gray(img, crect, view.zoom, view.pan_x, view.pan_y);
        } else {
            canvas.fill_rect(crect, WHITE);
            self.fonts.draw_centered(canvas, w / 2, crect.y + 180, "THE MORNING HERMES", 54.0, true, BLACK, Some(w - 140));
            self.fonts.draw_centered(
                canvas,
                w / 2,
                crect.y + 260,
                "Tap Edition for today's curated broadsheet, or Daily Brief for your Executive Agenda.",
                30.0,
                false,
                DARK_GRAY,
                Some(w - 180),
            );
            let topics_str = format!("Active beats: {}", self.news_topics.join("  ·  "));
            self.fonts.draw_centered(canvas, w / 2, crect.y + 340, &topics_str, 26.0, false, DARK_GRAY, Some(w - 180));
        }
        for s in &self.news_strokes {
            draw_stroke_view(canvas, crect, s, view, None);
        }
        if let Some(ref s) = self.active_news_stroke {
            draw_stroke_view(canvas, crect, s, view, None);
        }
        self.draw_zoom_pill(canvas, crect, view);
    }

    /// The page is fitted into its frame, so when the margin panel opens or closes it changes
    /// size. The ink has to change with it, or a ring ends up around the wrong words.
    fn refit_reader_ink(&mut self, frame: (i32, i32)) {
        let old = std::mem::replace(&mut self.reader_ink_frame, frame);
        if old == frame || old.0 <= 0 || old.1 <= 0 {
            return;
        }
        let Some(page) = self.reader_image.as_ref().map(|i| (i.width as f32, i.height as f32)) else {
            return;
        };
        if page.0 <= 0.0 || page.1 <= 0.0 {
            return;
        }
        let fit = |(w, h): (i32, i32)| {
            let (w, h) = (w as f32, h as f32);
            let k = (w / page.0).min(h / page.1);
            (k, (w - page.0 * k) * 0.5, (h - page.1 * k) * 0.5)
        };
        let ((k0, x0, y0), (k1, x1, y1)) = (fit(old), fit(frame));
        for s in self.reader_strokes.iter_mut().chain(self.active_reader_stroke.iter_mut()) {
            for (x, y, _) in s.points.iter_mut() {
                *x = ((*x as f32 - x0) / k0 * k1 + x1).round() as i32;
                *y = ((*y as f32 - y0) / k0 * k1 + y1).round() as i32;
            }
        }
    }

    /// Label of the margin button, and whether it asks (or else shows and hides the panel).
    pub(crate) fn margin_button(&self) -> (&'static str, bool) {
        let has_drawer = !self.reader_margin_reply.trim().is_empty();
        let asks = !has_drawer || !self.reader_strokes.is_empty();
        (if !asks && self.reader_drawer_open { "Hide AI" } else { "Margin AI" }, asks)
    }

    fn draw_reader(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let doc_title = self
            .reader_doc
            .as_ref()
            .filter(|d| !d.title.is_empty())
            .map(|d| d.title.clone())
            .unwrap_or_else(|| "Hermes Reader".to_string());
        let page_total = self.reader_doc.as_ref().map(|d| d.page_count.max(1)).unwrap_or(1);
        let fmt = self
            .reader_doc
            .as_ref()
            .map(|d| d.format.to_uppercase())
            .unwrap_or_else(|| "PDF/EPUB".to_string());
        let sub = if self.reader_doc.is_some() {
            format!("{fmt}  ·  Page {} of {page_total}  ·  Circle or underline to ask Margin AI", self.reader_page)
        } else {
            "PDF, EPUB, Manga & arXiv  ·  Tap Library, Manga, or arXiv".to_string()
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            &doc_title,
            &sub,
            Some(("Library", BtnAction::ReaderOpenFiles)),
        );

        let bar_h = 108;
        let bar_y = top + 8;
        let has_drawer = !self.reader_margin_reply.trim().is_empty();
        let (margin_lbl, margin_asks) = self.margin_button();
        let specs: [(&str, bool, BtnAction); 8] = [
            ("< Prev", false, BtnAction::ReaderPrevPage),
            ("Next >", false, BtnAction::ReaderNextPage),
            ("Manga", false, BtnAction::OpenManga),
            ("arXiv", false, BtnAction::ReaderFetchArxiv),
            ("Undo", false, BtnAction::ReaderUndo),
            ("Clear", false, BtnAction::ReaderClear),
            ("Ask AI", false, BtnAction::ReaderAskType),
            (
                margin_lbl,
                true,
                if margin_asks { BtnAction::ReaderAskInk } else { BtnAction::ReaderToggleDrawer },
            ),
        ];
        let pad_x = 18;
        let gap = 12;
        let btn_w = (w - pad_x * 2 - gap * 7) / 8;
        for (i, (lbl, prim, act)) in specs.into_iter().enumerate() {
            let r = Rect::new(pad_x + i as i32 * (btn_w + gap), bar_y, btn_w, bar_h - 14);
            self.draw_button(canvas, r, lbl, prim, act);
        }

        let div_y = bar_y + bar_h - 4;
        canvas.fill_rect(Rect::new(0, div_y, w, 4), BLACK);

        let drawer_h = if self.reader_drawer_open && has_drawer { 680 } else { 0 };
        let crect = Rect::new(0, div_y + 4, w, h - (div_y + 4) - drawer_h);
        self.canvas_rect = crect;
        self.refit_reader_ink((crect.w, crect.h));
        let view = self.reader_view;

        if let Some(ref img) = self.reader_image {
            canvas.blit_viewport_gray(img, crect, view.zoom, view.pan_x, view.pan_y);
        } else {
            canvas.fill_rect(crect, WHITE);
            self.fonts.draw_centered(canvas, w / 2, crect.y + 240, "HERMES READER", 54.0, true, BLACK, Some(w - 160));
            self.fonts.draw_centered(
                canvas,
                w / 2,
                crect.y + 330,
                "Open any PDF, EPUB, Markdown, DOCX, Manga series, or arXiv paper.",
                32.0,
                false,
                DARK_GRAY,
                Some(w - 180),
            );
            self.fonts.draw_centered(
                canvas,
                w / 2,
                crect.y + 390,
                "Circle an equation or underline a passage with the Scribe pen, then tap Margin AI.",
                28.0,
                false,
                MID_GRAY,
                Some(w - 180),
            );
            let bw = 360;
            let bgap = 36;
            let start_x = (w - (bw * 3 + bgap * 2)) / 2;
            let by = crect.y + 490;
            self.draw_button(canvas, Rect::new(start_x, by, bw, 108), "Documents", true, BtnAction::ReaderOpenFiles);
            self.draw_button(canvas, Rect::new(start_x + bw + bgap, by, bw, 108), "Manga Series", true, BtnAction::OpenManga);
            self.draw_button(canvas, Rect::new(start_x + (bw + bgap) * 2, by, bw, 108), "arXiv PDF", false, BtnAction::ReaderFetchArxiv);
        }

        for s in &self.reader_strokes {
            draw_stroke_view(canvas, crect, s, view, None);
        }
        if let Some(ref s) = self.active_reader_stroke {
            draw_stroke_view(canvas, crect, s, view, None);
        }
        self.draw_zoom_pill(canvas, crect, view);

        // Collapsible Margin AI Drawer at bottom
        if drawer_h > 0 {
            let dy = h - drawer_h;
            canvas.fill_rect(Rect::new(0, dy, w, 6), BLACK);
            canvas.fill_rect(Rect::new(0, dy + 6, w, drawer_h - 6), LIGHT_BG);
            let hdr_y = dy + 22;
            self.fonts.draw_text(
                canvas,
                36,
                hdr_y + 12,
                &format!("MARGIN AI  ·  Page {}", self.reader_page),
                28.0,
                true,
                BLACK,
                Some(w - 640),
            );
            self.draw_button(canvas, Rect::new(w - 580, hdr_y, 136, 62), "Up", false, BtnAction::ReaderDrawerScrollUp);
            self.draw_button(canvas, Rect::new(w - 428, hdr_y, 152, 62), "Down", false, BtnAction::ReaderDrawerScrollDown);
            self.draw_button(canvas, Rect::new(w - 260, hdr_y, 224, 62), "Close", true, BtnAction::ReaderToggleDrawer);

            let body_r = Rect::new(32, dy + 100, w - 64, drawer_h - 122);
            canvas.fill_rounded_rect(body_r, 18, WHITE, Some((3, BLACK)));
            let lines = self.fonts.wrap_lines(&self.reader_margin_reply, 28.0, false, body_r.w - 48);
            let mut ly = body_r.y + 24;
            for line in lines.iter().skip(self.reader_drawer_scroll) {
                if ly > body_r.y + body_r.h - 44 {
                    break;
                }
                self.fonts.draw_text(canvas, body_r.x + 24, ly, line, 28.0, false, BLACK, Some(body_r.w - 48));
                ly += 40;
            }
        }
    }


    fn draw_reader_files(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let sub = if self.reader_file_query.is_empty() {
            format!("{} documents across host folders  ·  PDF, EPUB, MD, DOCX", self.reader_files.len())
        } else {
            format!("Search: '{}'  ·  {} matches", self.reader_file_query, self.reader_files.len())
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Reader", BtnAction::ReaderBackToPage)),
            "Reader · Documents",
            &sub,
            Some(("Refresh", BtnAction::ReaderOpenFiles)),
        );

        let pad = 40;
        let bar_y = top + 16;
        // Segmented Reader mode switcher (Documents | Manga)
        self.draw_button(canvas, Rect::new(pad, bar_y, 230, 74), "Documents", true, BtnAction::ReaderOpenFiles);
        self.draw_button(canvas, Rect::new(pad + 242, bar_y, 190, 74), "Manga", false, BtnAction::OpenManga);
        // Right-aligned search & arXiv actions
        self.draw_button(canvas, Rect::new(w - pad - 300 - 16 - 280, bar_y, 280, 74), "Search Docs", false, BtnAction::ReaderSearchFiles);
        self.draw_button(canvas, Rect::new(w - pad - 300, bar_y, 300, 74), "Fetch arXiv PDF", false, BtnAction::ReaderFetchArxiv);

        let list_y = bar_y + 102;
        if self.reader_files.is_empty() {
            self.fonts.draw_centered(
                canvas,
                w / 2,
                list_y + 180,
                "No documents found yet. Tap Search Library or Fetch arXiv PDF.",
                32.0,
                false,
                DARK_GRAY,
                Some(w - 140),
            );
            return;
        }

        let files = self.reader_files.clone();
        let row_h = 136;
        let max_rows = ((h - list_y - 40) / (row_h + 16)).max(1) as usize;
        for (i, f) in files.iter().take(max_rows).enumerate() {
            let ry = list_y + i as i32 * (row_h + 16);
            let card = Rect::new(40, ry, w - 80, row_h);
            canvas.fill_rounded_rect(card, 20, WHITE, Some((3, BLACK)));

            let badge = Rect::new(card.x + 24, card.y + 32, 118, 68);
            canvas.fill_rounded_rect(badge, 12, BLACK, None);
            let fmt_lbl = f.format.to_uppercase();
            self.fonts.draw_centered(canvas, badge.x + 59, badge.y + 34, &fmt_lbl, 25.0, true, WHITE, Some(108));

            let tx = badge.x + badge.w + 28;
            let tw = card.w - (tx - card.x) - 210;
            let display_name = if !f.title.is_empty() { &f.title } else { &f.name };
            self.fonts.draw_text(canvas, tx, card.y + 24, display_name, 33.0, true, BLACK, Some(tw));
            let kb = (f.size / 1024).max(1);
            let pg_info = if f.page_count > 0 {
                format!("p.{}/{}", f.last_page.max(1), f.page_count)
            } else {
                format!("{kb} KB")
            };
            let meta = format!("{}  ·  {}", f.folder, pg_info);
            self.fonts.draw_text(canvas, tx, card.y + 74, &meta, 24.0, false, DARK_GRAY, Some(tw));

            self.draw_button(
                canvas,
                Rect::new(card.x + card.w - 180, card.y + 30, 152, 74),
                "Open",
                i == 0,
                BtnAction::ReaderOpenFilePath(f.path.clone()),
            );
        }
    }


    fn draw_fleet_ops(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let sub = if let Some(ref snap) = self.fleet_ops {
            format!(
                "{}/{} hosts online  ·  {} sessions  ·  Bridge up {}m",
                snap.online_count,
                snap.total_count,
                snap.session_count,
                (snap.bridge_uptime_sec / 60).max(1)
            )
        } else {
            "Live Hermes Fleet Telemetry & Steering".to_string()
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            "FLEET OPS",
            &sub,
            Some(("Refresh", BtnAction::FleetRefresh)),
        );

        let pad = 48;
        let mut y = top + 30;

        // 1. Local Workstation Vitals Card
        let v_card_h = 330;
        let v_rect = Rect::new(pad, y, w - pad * 2, v_card_h);
        canvas.fill_rounded_rect(v_rect, 26, LIGHT_BG, Some((4, BLACK)));
        if let Some(ref snap) = self.fleet_ops {
            let v = &snap.vitals;
            let up_hrs = v.uptime_sec / 3600;
            let up_mins = (v.uptime_sec % 3600) / 60;
            self.fonts.draw_text(
                canvas,
                pad + 34,
                y + 26,
                &format!("LOCAL WORKSTATION: {}  ({})", v.hostname, v.platform),
                32.0,
                true,
                BLACK,
                Some(v_rect.w - 380),
            );
            self.fonts.draw_text(
                canvas,
                v_rect.x + v_rect.w - 320,
                y + 28,
                &format!("Up {}h {:02}m", up_hrs, up_mins),
                27.0,
                true,
                DARK_GRAY,
                Some(290),
            );

            // 3 metric tiles: CPU, RAM, Disk (or GPU!)
            let tile_w = (v_rect.w - 68 - 40) / 3;
            let ty = y + 92;
            let th = 204;

            // CPU Tile
            let cpu_r = Rect::new(pad + 34, ty, tile_w, th);
            canvas.fill_rounded_rect(cpu_r, 18, WHITE, Some((3, BLACK)));
            self.fonts.draw_text(canvas, cpu_r.x + 24, ty + 20, "CPU LOAD", 24.0, true, DARK_GRAY, Some(tile_w - 40));
            self.fonts.draw_text(canvas, cpu_r.x + 24, ty + 68, &format!("{:.2}", v.load1), 54.0, true, BLACK, Some(tile_w - 40));
            self.fonts.draw_text(
                canvas,
                cpu_r.x + 24,
                ty + 144,
                &format!("{} cores  ·  5m: {:.2}", v.cpu_count, v.load5),
                24.0,
                false,
                DARK_GRAY,
                Some(tile_w - 40),
            );

            // RAM Tile
            let ram_r = Rect::new(pad + 34 + tile_w + 20, ty, tile_w, th);
            canvas.fill_rounded_rect(ram_r, 18, WHITE, Some((3, BLACK)));
            self.fonts.draw_text(canvas, ram_r.x + 24, ty + 20, "MEMORY", 24.0, true, DARK_GRAY, Some(tile_w - 40));
            self.fonts.draw_text(canvas, ram_r.x + 24, ty + 68, &format!("{}%", v.mem_pct), 54.0, true, BLACK, Some(tile_w - 40));
            self.fonts.draw_text(
                canvas,
                ram_r.x + 24,
                ty + 144,
                &format!("{:.1} / {:.1} GB", v.mem_used_gb, v.mem_total_gb),
                24.0,
                false,
                DARK_GRAY,
                Some(tile_w - 40),
            );

            // GPU or Disk Tile
            let g_r = Rect::new(pad + 34 + (tile_w + 20) * 2, ty, tile_w, th);
            canvas.fill_rounded_rect(g_r, 18, WHITE, Some((3, BLACK)));
            if let Some(gpu) = v.gpus.first() {
                self.fonts.draw_text(canvas, g_r.x + 24, ty + 20, "GPU PULSE", 24.0, true, DARK_GRAY, Some(tile_w - 40));
                self.fonts.draw_text(
                    canvas,
                    g_r.x + 24,
                    ty + 68,
                    &format!("{}% · {}C", gpu.util_pct, gpu.temp_c),
                    48.0,
                    true,
                    BLACK,
                    Some(tile_w - 40),
                );
                let vram = format!(
                    "{:.1}/{:.1} GB VRAM",
                    gpu.mem_used_mb as f32 / 1024.0,
                    gpu.mem_total_mb as f32 / 1024.0
                );
                self.fonts.draw_text(canvas, g_r.x + 24, ty + 144, &vram, 23.0, false, DARK_GRAY, Some(tile_w - 40));
            } else if let Some(ref disk) = v.disk {
                self.fonts.draw_text(canvas, g_r.x + 24, ty + 20, "DISK ROOT", 24.0, true, DARK_GRAY, Some(tile_w - 40));
                self.fonts.draw_text(canvas, g_r.x + 24, ty + 68, &format!("{}%", disk.used_pct), 54.0, true, BLACK, Some(tile_w - 40));
                self.fonts.draw_text(
                    canvas,
                    g_r.x + 24,
                    ty + 144,
                    &format!("{:.0} GB free / {:.0} GB", disk.avail_gb, disk.total_gb),
                    23.0,
                    false,
                    DARK_GRAY,
                    Some(tile_w - 40),
                );
            } else {
                self.fonts.draw_text(canvas, g_r.x + 24, ty + 20, "ACTIVE HOST", 24.0, true, DARK_GRAY, Some(tile_w - 40));
                self.fonts.draw_text(canvas, g_r.x + 24, ty + 76, &self.cfg.active_host_label(), 36.0, true, BLACK, Some(tile_w - 40));
            }
        } else {
            self.fonts.draw_centered(
                canvas,
                w / 2,
                y + v_card_h / 2,
                "Tap Refresh to probe live workstation & fleet vitals.",
                32.0,
                false,
                DARK_GRAY,
                Some(v_rect.w - 80),
            );
        }

        y += v_card_h + 34;

        // 2. Fleet Nodes Grid (2 columns)
        self.fonts.draw_text(canvas, pad, y, "FLEET NODES  (Tap 'Use' to switch host or 'Directive' to steer)", 28.0, true, BLACK, Some(w - pad * 2));
        y += 46;

        let hosts_list = self
            .fleet_ops
            .as_ref()
            .map(|s| s.hosts.clone())
            .unwrap_or_default();
        let active_id = self.cfg.active_host.clone();
        let col_w = (w - pad * 2 - 28) / 2;
        let card_h = 178;
        let max_nodes = 8;

        for (i, host) in hosts_list.iter().take(max_nodes).enumerate() {
            let r_i = (i / 2) as i32;
            let c_i = (i % 2) as i32;
            let cx = pad + c_i * (col_w + 28);
            let cy = y + r_i * (card_h + 22);
            let rect = Rect::new(cx, cy, col_w, card_h);
            let is_active = host.id == active_id;
            canvas.fill_rounded_rect(rect, 22, if is_active { LIGHT_BG } else { WHITE }, Some((if is_active { 5 } else { 3 }, BLACK)));

            // Status pill
            let pill = Rect::new(cx + 24, cy + 24, 152, 46);
            let (pbg, pfg, plbl) = if host.reachable {
                (BLACK, WHITE, "ONLINE")
            } else {
                (LIGHT_BG, DARK_GRAY, "OFFLINE")
            };
            canvas.fill_rounded_rect(pill, 12, pbg, Some((2, BLACK)));
            self.fonts.draw_centered(canvas, pill.x + 76, pill.y + 23, plbl, 22.0, true, pfg, Some(140));

            self.fonts.draw_text(
                canvas,
                cx + 194,
                cy + 26,
                &host.label,
                32.0,
                true,
                BLACK,
                Some(col_w - 220),
            );
            let meta = format!(
                "{}  ·  {}ms{}",
                host.machine,
                host.latency_ms,
                if is_active { "  ·  ACTIVE" } else { "" }
            );
            self.fonts.draw_text(canvas, cx + 24, cy + 84, &meta, 23.0, false, DARK_GRAY, Some(col_w - 48));

            let btn_y = cy + card_h - 68;
            self.draw_button(
                canvas,
                Rect::new(cx + 24, btn_y, 200, 52),
                if is_active { "Active" } else { "Use Host" },
                is_active,
                BtnAction::FleetSelectNode(host.id.clone(), host.label.clone()),
            );
            self.draw_button(
                canvas,
                Rect::new(cx + 242, btn_y, col_w - 266, 52),
                "Send Directive",
                false,
                BtnAction::FleetDispatchNode(host.id.clone()),
            );
        }

        let rows_used = ((hosts_list.len().min(max_nodes) + 1) / 2) as i32;
        y += rows_used.max(1) * (card_h + 22) + 20;

        // 3. Last Directive Reply OR Recent Fleet Threads box
        let rem_h = (h - y - 48).max(200);
        let box_r = Rect::new(pad, y, w - pad * 2, rem_h);
        canvas.fill_rounded_rect(box_r, 22, WHITE, Some((4, BLACK)));
        self.draw_button(
            canvas,
            Rect::new(box_r.x + box_r.w - 252, box_r.y + 14, 224, 54),
            "All Threads",
            false,
            BtnAction::OpenChatHistory,
        );
        if !self.fleet_dispatch_reply.trim().is_empty() {
            self.fonts.draw_text(
                canvas,
                box_r.x + 28,
                box_r.y + 24,
                &format!("LAST DIRECTIVE RESPONSE ({})", self.fleet_dispatch_host),
                26.0,
                true,
                BLACK,
                Some(box_r.w - 300),
            );
            let mut ly = box_r.y + 82;
            for line in self.fonts.wrap_lines(&self.fleet_dispatch_reply, 26.0, false, box_r.w - 56) {
                if ly > box_r.y + box_r.h - 42 {
                    break;
                }
                self.fonts.draw_text(canvas, box_r.x + 28, ly, &line, 26.0, false, BLACK, Some(box_r.w - 56));
                ly += 36;
            }
        } else if let Some(ref snap) = self.fleet_ops {
            self.fonts.draw_text(canvas, box_r.x + 28, box_r.y + 24, "RECENT FLEET THREADS", 26.0, true, BLACK, Some(box_r.w - 300));
            let mut ly = box_r.y + 84;
            if snap.recent_sessions.is_empty() {
                self.fonts.draw_text(canvas, box_r.x + 28, ly, "No recent sessions logged yet.", 26.0, false, DARK_GRAY, Some(box_r.w - 56));
            } else {
                let sessions = snap.recent_sessions.clone();
                for s in sessions {
                    if ly > box_r.y + box_r.h - 44 {
                        break;
                    }
                    let row_txt = format!("• {}  ({} msgs)", s.title, s.message_count);
                    self.fonts.draw_text(canvas, box_r.x + 28, ly, &row_txt, 26.0, false, BLACK, Some(box_r.w - 56));
                    if !s.id.is_empty() {
                        self.buttons.push(HitButton {
                            rect: Rect::new(box_r.x + 16, ly - 6, box_r.w - 32, 40),
                            action: BtnAction::SelectSession(s.id),
                        });
                    }
                    ly += 44;
                }
            }
        }
    }

    fn draw_manga_series(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let sort_lbl = if self.manga_sort_recent { "Recent" } else { "A-Z" };
        let sub = if self.manga_query.is_empty() {
            format!("{} Series  ·  Sorted by {sort_lbl}  ·  Tap cover for chapters", self.manga_series.len())
        } else {
            format!("Search: '{}'  ·  {} matches", self.manga_query, self.manga_series.len())
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Reader", BtnAction::ReaderBackToPage)),
            "Reader · Manga",
            &sub,
            Some(("Refresh", BtnAction::MangaRefresh)),
        );

        let pad = 48;
        let bar_y = top + 18;
        // Segmented Reader mode switcher (Documents | Manga)
        self.draw_button(canvas, Rect::new(pad, bar_y, 220, 74), "Documents", false, BtnAction::ReaderOpenFiles);
        self.draw_button(canvas, Rect::new(pad + 232, bar_y, 180, 74), "Manga", true, BtnAction::MangaRefresh);
        self.draw_button(canvas, Rect::new(pad + 438, bar_y, 210, 74), "Search", false, BtnAction::MangaSearchBtn);
        let sort_btn_lbl = if self.manga_sort_recent { "Sort: Recent" } else { "Sort: A-Z" };
        self.draw_button(canvas, Rect::new(pad + 660, bar_y, 250, 74), sort_btn_lbl, false, BtnAction::MangaToggleSort);

        let per_page = 6usize;
        let total_pages = self.manga_series.len().max(1).div_ceil(per_page);
        let cur_page = self.manga_shelf_page.min(total_pages.saturating_sub(1));
        self.manga_shelf_page = cur_page;

        self.draw_button(canvas, Rect::new(w - pad - 470, bar_y, 160, 74), "< Prev", false, BtnAction::MangaShelfPrev);
        self.fonts.draw_centered(
            canvas,
            w - pad - 235,
            bar_y + 37,
            &format!("{}/{}", cur_page + 1, total_pages),
            28.0,
            true,
            BLACK,
            Some(140),
        );
        self.draw_button(canvas, Rect::new(w - pad - 160, bar_y, 160, 74), "Next >", false, BtnAction::MangaShelfNext);

        let shelf_y = bar_y + 104;
        if self.manga_series.is_empty() {
            self.fonts.draw_centered(
                canvas,
                w / 2,
                shelf_y + 240,
                "No manga series loaded yet. Tap Refresh to scan ~/manga/library.",
                34.0,
                false,
                DARK_GRAY,
                Some(w - 140),
            );
            return;
        }

        // 3x2 Visual Cover-Art Series Shelf
        let cols = 3;
        let gap_x = 44;
        let gap_y = 40;
        let card_w = (w - pad * 2 - gap_x * (cols - 1)) / cols;
        let card_h = ((h - shelf_y - 44 - gap_y) / 2).min(1040);
        let start = cur_page * per_page;
        let visible: Vec<MangaSeriesSummary> = self.manga_series.iter().skip(start).take(per_page).cloned().collect();

        for (i, s) in visible.into_iter().enumerate() {
            let r_i = (i / 3) as i32;
            let c_i = (i % 3) as i32;
            let cx = pad + c_i * (card_w + gap_x);
            let cy = shelf_y + r_i * (card_h + gap_y);
            let card = Rect::new(cx, cy, card_w, card_h);
            canvas.fill_rounded_rect(card, 24, WHITE, Some((4, BLACK)));

            // Cover art frame (upper ~70% of card)
            let cov_pad = 18;
            let cov_w = card_w - cov_pad * 2;
            let cov_h = card_h - 270;
            let cov_r = Rect::new(cx + cov_pad, cy + cov_pad, cov_w, cov_h);
            if let Some(cov_img) = self.manga_cover_cache.get(&s.id) {
                canvas.blit_fit_gray(cov_img, cov_r, true);
                canvas.stroke_rect(cov_r, 3, BLACK);
            } else {
                canvas.fill_rounded_rect(cov_r, 14, LIGHT_BG, Some((3, BLACK)));
                let lines = self.fonts.wrap_lines(&s.title, 38.0, true, cov_w - 40);
                let mut ty = cov_r.y + cov_r.h / 2 - (lines.len() as i32 * 24);
                for ln in lines.iter().take(4) {
                    self.fonts.draw_centered(canvas, cov_r.x + cov_w / 2, ty, ln, 38.0, true, BLACK, Some(cov_w - 32));
                    ty += 48;
                }
            }

            // Chapter count pill overlaid top-right of cover
            let ch_pill = Rect::new(cov_r.x + cov_r.w - 152, cov_r.y + 14, 138, 46);
            canvas.fill_rounded_rect(ch_pill, 12, BLACK, None);
            self.fonts.draw_centered(
                canvas,
                ch_pill.x + ch_pill.w / 2,
                ch_pill.y + 23,
                &format!("{} ch", s.chapter_count),
                23.0,
                true,
                WHITE,
                Some(128),
            );

            // Tap cover -> open series chapters
            self.buttons.push(HitButton {
                rect: Rect::new(cx, cy, card_w, card_h - 92),
                action: BtnAction::MangaOpenSeries(s.id.clone()),
            });

            // Title & progress
            let info_y = cov_r.y + cov_r.h + 18;
            let title_lines = self.fonts.wrap_lines(&s.title, 30.0, true, card_w - 36);
            self.fonts.draw_text(
                canvas,
                cx + 18,
                info_y,
                title_lines.first().map(|x| x.as_str()).unwrap_or(&s.title),
                30.0,
                true,
                BLACK,
                Some(card_w - 36),
            );
            let sub_meta = if s.read_count > 0 {
                format!("{}/{} read  ·  {}", s.read_count, s.chapter_count, s.last_chapter_label)
            } else if !s.last_chapter_label.is_empty() {
                format!("{} chapters  ·  Starts {}", s.chapter_count, s.last_chapter_label)
            } else {
                format!("{} chapters", s.chapter_count)
            };
            self.fonts.draw_text(canvas, cx + 18, info_y + 42, &sub_meta, 22.0, false, DARK_GRAY, Some(card_w - 36));

            // Bottom quick action button: Continue / Read
            let btn_y = cy + card_h - 82;
            let quick_lbl = if s.started {
                format!("Continue {}", s.last_chapter_label)
            } else {
                "Open Chapters".to_string()
            };
            if s.started && !s.last_chapter_id.is_empty() {
                self.draw_button(
                    canvas,
                    Rect::new(cx + 18, btn_y, card_w - 36, 64),
                    &quick_lbl,
                    true,
                    BtnAction::MangaContinueSeries(s.id.clone(), s.last_chapter_id.clone(), s.last_page.max(1)),
                );
            } else {
                self.draw_button(
                    canvas,
                    Rect::new(cx + 18, btn_y, card_w - 36, 64),
                    &quick_lbl,
                    false,
                    BtnAction::MangaOpenSeries(s.id.clone()),
                );
            }
        }
    }

    fn draw_manga_chapters(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let s = self.manga_active_series.clone().unwrap_or_default();
        let title = if s.title.is_empty() { "Manga Series".to_string() } else { s.title.clone() };
        let sub = format!(
            "{} chapters  ·  {} read  ·  Page {}/{}",
            s.chapter_count, s.read_count, self.manga_chapters_page, self.manga_chapters_total_pages
        );
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Series", BtnAction::MangaBackToSeries)),
            &title,
            &sub,
            Some(("Jump Ch", BtnAction::MangaJumpBtn)),
        );

        let pad = 48;
        let hero_y = top + 24;
        let hero_h = 330;
        let hero = Rect::new(pad, hero_y, w - pad * 2, hero_h);
        canvas.fill_rounded_rect(hero, 26, LIGHT_BG, Some((4, BLACK)));

        // Left cover thumbnail
        let cov_r = Rect::new(hero.x + 24, hero.y + 20, 204, 290);
        if let Some(cov_img) = self.manga_cover_cache.get(&s.id) {
            canvas.blit_fit_gray(cov_img, cov_r, true);
            canvas.stroke_rect(cov_r, 3, BLACK);
        } else {
            canvas.fill_rounded_rect(cov_r, 12, WHITE, Some((3, BLACK)));
            self.fonts.draw_centered(canvas, cov_r.x + 102, cov_r.y + 145, "MANGA", 28.0, true, DARK_GRAY, Some(180));
        }

        let tx = cov_r.x + cov_r.w + 36;
        let tw = hero.x + hero.w - tx - 28;
        self.fonts.draw_text(canvas, tx, hero.y + 28, &title, 44.0, true, BLACK, Some(tw));
        let prog = format!("{} total chapters  ·  {} completed", s.chapter_count, s.read_count);
        self.fonts.draw_text(canvas, tx, hero.y + 94, &prog, 28.0, false, DARK_GRAY, Some(tw));

        // Hero action buttons: Continue / Start + Jump to Chapter
        let action_y = hero.y + 196;
        if !s.last_chapter_id.is_empty() {
            let lbl = if s.started {
                format!("Continue {} (p.{})", s.last_chapter_label, s.last_page.max(1))
            } else {
                format!("Start {}", s.last_chapter_label)
            };
            self.draw_button(
                canvas,
                Rect::new(tx, action_y, 560, 88),
                &lbl,
                true,
                BtnAction::MangaOpenChapter(s.last_chapter_id.clone(), s.last_page.max(1)),
            );
        }
        self.draw_button(
            canvas,
            Rect::new(tx + 584, action_y, 280, 88),
            "Jump to Ch…",
            false,
            BtnAction::MangaJumpBtn,
        );

        // Chapter pagination bar
        let nav_y = hero_y + hero_h + 24;
        self.fonts.draw_text(canvas, pad, nav_y + 18, "CHAPTERS (Sorted Numerically)", 28.0, true, BLACK, Some(620));
        self.draw_button(canvas, Rect::new(w - pad - 500, nav_y, 170, 70), "< Prev", false, BtnAction::MangaChaptersPrev);
        self.fonts.draw_centered(
            canvas,
            w - pad - 250,
            nav_y + 35,
            &format!("{}/{}", self.manga_chapters_page, self.manga_chapters_total_pages),
            28.0,
            true,
            BLACK,
            Some(150),
        );
        self.draw_button(canvas, Rect::new(w - pad - 170, nav_y, 170, 70), "Next >", false, BtnAction::MangaChaptersNext);

        // 2-column chapter grid (up to 24 chapters per page)
        let list_y = nav_y + 92;
        let chapters = self.manga_chapters.clone();
        let cols = 2;
        let gap_x = 28;
        let gap_y = 18;
        let cell_w = (w - pad * 2 - gap_x) / cols;
        let avail_h = (h - list_y - 36).max(600);
        let rows = 12;
        let cell_h = ((avail_h - gap_y * (rows - 1)) / rows).clamp(96, 128);

        for (i, ch) in chapters.into_iter().take(24).enumerate() {
            let r_i = (i / 2) as i32;
            let c_i = (i % 2) as i32;
            let cx = pad + c_i * (cell_w + gap_x);
            let cy = list_y + r_i * (cell_h + gap_y);
            let rect = Rect::new(cx, cy, cell_w, cell_h);
            let is_resume = ch.id == s.last_chapter_id && s.started;
            let bg = if is_resume { LIGHT_BG } else { WHITE };
            canvas.fill_rounded_rect(rect, 18, bg, Some((if is_resume { 5 } else { 3 }, BLACK)));

            let badge_txt = if ch.completed {
                "✓".to_string()
            } else if ch.page_count > 0 && ch.last_page > 1 {
                format!("p.{}/{}", ch.last_page, ch.page_count)
            } else {
                ch.kind.to_uppercase()
            };
            self.fonts.draw_text(canvas, cx + 26, cy + cell_h / 2 - 18, &ch.label, 31.0, true, BLACK, Some(cell_w - 220));
            let bw = 148;
            let pill = Rect::new(cx + cell_w - bw - 20, cy + (cell_h - 52) / 2, bw, 52);
            canvas.fill_rounded_rect(pill, 12, if ch.completed { BLACK } else { LIGHT_BG }, Some((2, BLACK)));
            self.fonts.draw_centered(
                canvas,
                pill.x + bw / 2,
                pill.y + 26,
                &badge_txt,
                22.0,
                true,
                if ch.completed { WHITE } else { DARK_GRAY },
                Some(bw - 12),
            );
            self.buttons.push(HitButton {
                rect,
                action: BtnAction::MangaOpenChapter(ch.id, if ch.completed { 1 } else { ch.last_page.max(1) }),
            });
        }
    }

    fn draw_manga_page(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        canvas.clear(WHITE);

        let top_h = if self.manga_hud_open { 128 } else { 0 };
        let bot_h = if self.manga_hud_open { 116 } else { 0 };
        let crect = Rect::new(0, top_h, w, h - top_h - bot_h);
        self.canvas_rect = crect;

        if let Some(ref img) = self.manga_page_image {
            let v = self.manga_view;
            let zoomed = (v.zoom - 1.0).abs() > 0.03 || v.pan_x.abs() > 4.0 || v.pan_y.abs() > 4.0;
            if zoomed {
                canvas.blit_viewport_gray(img, crect, v.zoom, v.pan_x, v.pan_y);
            } else {
                canvas.blit_fit_gray(img, crect, true);
            }
        } else {
            self.fonts.draw_centered(
                canvas,
                w / 2,
                h / 2,
                "Loading manga page…",
                38.0,
                true,
                DARK_GRAY,
                Some(w - 160),
            );
        }

        if self.manga_hud_open {
            let dir_lbl = if self.manga_rtl { "RTL (Manga)" } else { "LTR" };
            let title = if self.manga_series_title.is_empty() {
                "Manga Reader".to_string()
            } else {
                format!("{}  ·  {}", self.manga_series_title, self.manga_chapter_label)
            };
            let sub = format!(
                "Page {} of {}  ·  {}  ·  Tap Left={}, Center=Hide HUD",
                self.manga_page_num,
                self.manga_page_count,
                dir_lbl,
                if self.manga_rtl { "Next" } else { "Prev" }
            );
            let _ = self.draw_header(
                canvas,
                w,
                Some(("< Chapters", BtnAction::MangaBackToChapters)),
                &title,
                &sub,
                Some(("Hide HUD", BtnAction::MangaToggleHud)),
            );

            // Bottom HUD controls bar
            let by = h - bot_h;
            canvas.fill_rect(Rect::new(0, by, w, 4), BLACK);
            canvas.fill_rect(Rect::new(0, by + 4, w, bot_h - 4), WHITE);
            let pad = 20;
            let gap = 14;
            let specs: [(&str, bool, BtnAction); 7] = [
                ("<< Prev Ch", false, BtnAction::MangaPrevChapter),
                ("< Prev Pg", false, BtnAction::MangaPagePrev),
                ("Next Pg >", true, BtnAction::MangaPageNext),
                ("Next Ch >>", false, BtnAction::MangaNextChapter),
                (if self.manga_rtl { "Dir: RTL" } else { "Dir: LTR" }, false, BtnAction::MangaToggleRtl),
                ("Flash", false, BtnAction::MangaFlashRefresh),
                ("Zoom +", false, BtnAction::ViewZoomIn),
            ];
            let bw = (w - pad * 2 - gap * 6) / 7;
            for (i, (lbl, prim, act)) in specs.into_iter().enumerate() {
                let r = Rect::new(pad + i as i32 * (bw + gap), by + 18, bw, 80);
                self.draw_button(canvas, r, lbl, prim, act);
            }
        } else {
            // Ultra-subtle corner page counter when reading full-bleed
            let pill = Rect::new(w - 178, h - 58, 156, 42);
            canvas.fill_rounded_rect(pill, 10, WHITE, Some((2, DARK_GRAY)));
            self.fonts.draw_centered(
                canvas,
                pill.x + pill.w / 2,
                pill.y + 21,
                &format!("{}/{}", self.manga_page_num, self.manga_page_count),
                20.0,
                true,
                BLACK,
                Some(144),
            );
        }
    }

    fn draw_sheets(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let wb_title = self
            .workbook
            .as_ref()
            .filter(|wb| !wb.title.is_empty())
            .map(|wb| wb.title.clone())
            .unwrap_or_else(|| "Hermes Sheets".to_string());
        let host = self.cfg.active_host_label();
        let tab_count = self.workbook.as_ref().map(|wb| wb.sheets.len()).unwrap_or(0);
        let sub = format!("Excel & Citations · {tab_count} tab(s) · {host}");
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            &wb_title,
            &sub,
            Some(("Save .xlsx", BtnAction::SheetExportXlsx)),
        );

        let bar_h = 104;
        let bar_y = top + 6;
        let specs: [(&str, bool, BtnAction); 6] = [
            ("Open .xlsx", false, BtnAction::SheetOpenFiles),
            ("Edit Cell", false, BtnAction::SheetEditCell),
            ("Cite", false, BtnAction::SheetEditCitation),
            ("Clear Ink", false, BtnAction::SheetClearInk),
            ("Ask AI", false, BtnAction::SheetPrompt),
            ("Send Ink", true, BtnAction::SheetSendInk),
        ];
        let pad_x = 18;
        let gap = 12;
        let btn_w = (w - pad_x * 2 - gap * 5) / 6;
        for (i, (lbl, prim, act)) in specs.into_iter().enumerate() {
            let r = Rect::new(pad_x + i as i32 * (btn_w + gap), bar_y, btn_w, bar_h - 14);
            self.draw_button(canvas, r, lbl, prim, act);
        }

        // Multi-Sheet Tab Strip (1-tap switching across tabs in real Excel workbooks!)
        let tabs_y = bar_y + bar_h - 2;
        let tabs_h = 66;
        canvas.fill_rect(Rect::new(0, tabs_y, w, tabs_h), WHITE);
        canvas.fill_rect(Rect::new(0, tabs_y, w, 2), BLACK);
        if let Some(ref wb) = self.workbook.clone() {
            let max_tabs = wb.sheets.len().min(6);
            if max_tabs > 0 {
                let tw = ((w - 36 - (max_tabs as i32 - 1) * 10) / max_tabs as i32).min(300);
                for (ti, sh) in wb.sheets.iter().take(max_tabs).enumerate() {
                    let is_act = ti == wb.active_sheet;
                    let tr = Rect::new(18 + ti as i32 * (tw + 10), tabs_y + 8, tw, tabs_h - 16);
                    let (fill, fg) = if is_act { (BLACK, WHITE) } else { (LIGHT_BG, BLACK) };
                    canvas.fill_rounded_rect(tr, 8, fill, Some((2, BLACK)));
                    self.fonts.draw_centered(canvas, tr.x + tr.w / 2, tr.y + tr.h / 2, &sh.name, 24.0, is_act, fg, Some(tr.w - 16));
                    self.buttons.push(HitButton { rect: tr, action: BtnAction::SheetSelectTab(ti) });
                }
            }
        }

        // Sticky Formula + Citation Inspector strip for selected cell
        let insp_y = tabs_y + tabs_h;
        let insp_h = 116;
        canvas.fill_rect(Rect::new(0, insp_y, w, insp_h), LIGHT_BG);
        canvas.fill_rect(Rect::new(0, insp_y, w, 3), BLACK);
        canvas.fill_rect(Rect::new(0, insp_y + insp_h - 3, w, 3), BLACK);

        let sel_ref = self.sheet_selected_cell.clone();
        let (raw_txt, val_txt, cite_txt) = if let Some(ref wb) = self.workbook {
            if let Some(sh) = wb.sheets.get(wb.active_sheet).or_else(|| wb.sheets.first()) {
                if let Some(cell) = sh.cells.get(&sel_ref) {
                    let cite = cell
                        .citation
                        .as_ref()
                        .filter(|c| !c.source.is_empty())
                        .map(|c| {
                            if c.note.is_empty() {
                                format!("Citation: {}", c.source)
                            } else {
                                format!("Citation: {} — {}", c.source, c.note)
                            }
                        })
                        .unwrap_or_else(|| "Citation: none (tap Cite or Ask AI to attach source)".to_string());
                    (cell.raw.clone(), cell.value.clone(), cite)
                } else {
                    (String::new(), String::new(), "Citation: none (tap Cite or Ask AI to attach source)".to_string())
                }
            } else {
                (String::new(), String::new(), "No sheet loaded".to_string())
            }
        } else {
            (String::new(), String::new(), "Connecting to Sheets store…".to_string())
        };

        let fx_line = if raw_txt.starts_with('=') {
            let (fmt_v, _) = format_accounting_cell(&val_txt);
            format!("{sel_ref}   fx: {raw_txt}   =   {fmt_v}")
        } else if raw_txt.is_empty() {
            format!("{sel_ref}   (empty — tap Edit Cell for Accounting Numpad)")
        } else {
            let (fmt_v, _) = format_accounting_cell(&raw_txt);
            format!("{sel_ref}   value: {fmt_v}")
        };
        self.fonts.draw_text(canvas, 28, insp_y + 14, &fx_line, 29.0, true, BLACK, Some(w - 56));
        self.fonts.draw_text(canvas, 28, insp_y + 64, &cite_txt, 24.0, false, DARK_GRAY, Some(w - 56));

        // Interactive Spreadsheet Grid with FREEZE PANES (Row 1 + Col A pinned!) + 4-way scroll
        let grid_y = insp_y + insp_h;
        let footer_h = 104;
        let grid_h = h - grid_y - footer_h;
        let crect = Rect::new(0, grid_y, w, grid_h);
        self.canvas_rect = crect;
        canvas.fill_rect(crect, WHITE);

        let row_num_w = 88;
        let frozen_col_a_w = 430;
        let scroll_cols = 4usize; // 4 scrollable data columns beside frozen Col A
        let data_col_w = (w - row_num_w - frozen_col_a_w - 16) / scroll_cols as i32;
        let hdr_h = 62;
        let row_h = 98;
        let visible_rows = ((grid_h - hdr_h) / row_h).max(2) as usize;

        // Visible column indices: always Col 0 (A, frozen!) + 4 scrollable columns starting at (1 + sheet_col_offset)
        let mut vis_cols: Vec<(usize, i32, i32)> = Vec::with_capacity(1 + scroll_cols);
        vis_cols.push((0, row_num_w, frozen_col_a_w));
        for sc in 0..scroll_cols {
            let ci = 1 + self.sheet_col_offset + sc;
            let cx = row_num_w + frozen_col_a_w + sc as i32 * data_col_w;
            vis_cols.push((ci, cx, data_col_w));
        }

        // Column headers bar
        canvas.fill_rect(Rect::new(0, grid_y, w, hdr_h), LIGHT_BG);
        canvas.fill_rect(Rect::new(0, grid_y + hdr_h - 3, w, 3), BLACK);
        self.fonts.draw_centered(canvas, row_num_w / 2, grid_y + hdr_h / 2, "#", 24.0, true, DARK_GRAY, Some(row_num_w - 8));
        for &(ci, cx, cw) in &vis_cols {
            let col_lbl = col_index_to_letters(ci);
            let rule_w = if ci == 1 + self.sheet_col_offset { 4 } else { 2 };
            let rule_col = if ci == 1 + self.sheet_col_offset { BLACK } else { RULE_GRAY };
            canvas.fill_rect(Rect::new(cx, grid_y, rule_w, grid_h), rule_col);
            self.fonts.draw_centered(canvas, cx + cw / 2, grid_y + hdr_h / 2, &col_lbl, 27.0, true, BLACK, Some(cw - 12));
        }

        let wb_clone = self.workbook.clone();
        for vr in 0..visible_rows {
            // Freeze Row 1 at the top! Rows 2+ scroll with sheet_row_offset.
            let r_num = if vr == 0 { 1 } else { 1 + self.sheet_row_offset + vr };
            let ry = grid_y + hdr_h + vr as i32 * row_h;
            let is_frozen_hdr = r_num == 1;
            if is_frozen_hdr {
                canvas.fill_rect(Rect::new(0, ry, w, row_h), LIGHT_BG);
            } else if vr % 2 == 0 {
                canvas.fill_rect(Rect::new(row_num_w, ry, w - row_num_w, row_h), 0xF7);
            }
            let row_rule_h = if is_frozen_hdr { 4 } else { 2 };
            let row_rule_col = if is_frozen_hdr { BLACK } else { RULE_GRAY };
            canvas.fill_rect(Rect::new(0, ry + row_h - row_rule_h, w, row_rule_h), row_rule_col);
            self.fonts.draw_centered(canvas, row_num_w / 2, ry + row_h / 2, &r_num.to_string(), 24.0, true, DARK_GRAY, Some(row_num_w - 8));

            for &(ci, cx, cw) in &vis_cols {
                let cell_ref = format!("{}{}", col_index_to_letters(ci), r_num);
                let cell_rect = Rect::new(cx + 3, ry + 2, cw - 6, row_h - 6);
                let is_sel = cell_ref == sel_ref;
                if is_sel {
                    canvas.fill_rounded_rect(cell_rect, 6, WHITE, Some((5, BLACK)));
                }
                if let Some(ref wb) = wb_clone {
                    if let Some(sh) = wb.sheets.get(wb.active_sheet).or_else(|| wb.sheets.first()) {
                        if let Some(cell) = sh.cells.get(&cell_ref) {
                            let raw_disp = if !cell.value.is_empty() { &cell.value } else { &cell.raw };
                            let (disp, is_num) = format_accounting_cell(raw_disp);
                            let is_total = sh.cells.get(&format!("A{r_num}"))
                                .map(|c| c.value.to_ascii_lowercase().contains("total") || c.value.to_ascii_lowercase().contains("net"))
                                .unwrap_or(false);
                            let bold = is_frozen_hdr || is_total || cell.raw.starts_with('=');
                            let fsz = if is_frozen_hdr { 26.0 } else { 25.0 };
                            let has_cite = cell.citation.as_ref().map(|ct| !ct.source.is_empty()).unwrap_or(false);
                            let max_text_w = cw - if has_cite { 56 } else { 26 };
                            if is_num && !is_frozen_hdr {
                                let tw = self.fonts.measure_width(&disp, fsz, bold).min(max_text_w);
                                let tx = (cx + cw - 16 - tw).max(cx + 10);
                                self.fonts.draw_text(canvas, tx, ry + 32, &disp, fsz, bold, BLACK, Some(max_text_w));
                            } else {
                                self.fonts.draw_text(canvas, cx + 14, ry + 32, &disp, fsz, bold, BLACK, Some(max_text_w));
                            }
                            if has_cite {
                                let bx = if is_num && !is_frozen_hdr { cx + 8 } else { cx + cw - 42 };
                                let badge = Rect::new(bx, ry + 8, 34, 28);
                                canvas.fill_rounded_rect(badge, 6, BLACK, None);
                                self.fonts.draw_centered(canvas, badge.x + badge.w / 2, badge.y + badge.h / 2, "c", 19.0, true, WHITE, Some(28));
                            }
                        }
                    }
                }
                self.buttons.push(HitButton {
                    rect: cell_rect,
                    action: BtnAction::SheetSelectCell(cell_ref),
                });
            }
        }
        // Re-stroke the vertical freeze divider between Col A and scrollable columns
        canvas.fill_rect(Rect::new(row_num_w + frozen_col_a_w, grid_y, 4, grid_h), BLACK);

        // Render pen markups drawn directly over the spreadsheet
        for s in &self.sheet_strokes {
            draw_stroke_on(canvas, crect, s, None);
        }
        if let Some(ref s) = self.active_sheet_stroke {
            draw_stroke_on(canvas, crect, s, None);
        }

        // Bottom 4-way navigation & hint bar
        let fy = h - footer_h;
        canvas.fill_rect(Rect::new(0, fy, w, 3), BLACK);
        canvas.fill_rect(Rect::new(0, fy + 3, w, footer_h - 3), WHITE);
        self.fonts.draw_text(
            canvas,
            28,
            fy + 34,
            "Row 1 & Col A frozen · Swipe or tap arrows · Circle cells -> Send Ink",
            23.0,
            false,
            DARK_GRAY,
            Some(w - 720),
        );
        self.draw_button(canvas, Rect::new(w - 676, fy + 16, 152, 70), "< Cols", false, BtnAction::SheetScrollLeft);
        self.draw_button(canvas, Rect::new(w - 512, fy + 16, 152, 70), "Cols >", false, BtnAction::SheetScrollRight);
        self.draw_button(canvas, Rect::new(w - 348, fy + 16, 156, 70), "Rows ^", false, BtnAction::SheetScrollUp);
        self.draw_button(canvas, Rect::new(w - 180, fy + 16, 156, 70), "Rows v", false, BtnAction::SheetScrollDown);

        if self.sheet_numpad_open {
            self.draw_sheet_numpad(canvas, w, h);
        }
    }


    fn draw_sheet_numpad(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        self.buttons.clear();
        let pad_h = 840;
        let py = h - pad_h;
        canvas.fill_rect(Rect::new(0, py, w, pad_h), WHITE);
        canvas.fill_rect(Rect::new(0, py, w, 6), BLACK);

        // Formula & Value Preview Box
        let disp_r = Rect::new(36, py + 24, w - 72, 92);
        canvas.fill_rounded_rect(disp_r, 12, LIGHT_BG, Some((3, BLACK)));
        let label = format!("Cell {}:   {}_", self.sheet_selected_cell, self.sheet_numpad_buf);
        self.fonts.draw_text(canvas, disp_r.x + 24, disp_r.y + 26, &label, 34.0, true, BLACK, Some(disp_r.w - 48));

        let rows: [[(&str, &str); 5]; 4] = [
            [("7", "7"), ("8", "8"), ("9", "9"), ("/", "/"), ("SUM(", "SUM(")],
            [("4", "4"), ("5", "5"), ("6", "6"), ("*", "*"), ("AVG(", "AVG(")],
            [("1", "1"), ("2", "2"), ("3", "3"), ("-", "-"), (":", ":")],
            [("0", "0"), (".", "."), ("(", "("), (")", ")"), ("+", "+")],
        ];
        let gx = 36;
        let gap = 16;
        let kw = (w - gx * 2 - gap * 4) / 5;
        let kh = 118;
        let mut ky = py + 140;
        for row in rows {
            for (ci, (lbl, val)) in row.into_iter().enumerate() {
                let kr = Rect::new(gx + ci as i32 * (kw + gap), ky, kw, kh);
                self.draw_button(canvas, kr, lbl, false, BtnAction::SheetNumpadKey(val.to_string()));
            }
            ky += kh + 14;
        }
        // Bottom action row: = | Del | Clear | ABC (KB) | Cancel | Save
        let bw = (w - gx * 2 - gap * 5) / 6;
        let acts: [(&str, bool, BtnAction); 6] = [
            ("=", false, BtnAction::SheetNumpadKey("=".to_string())),
            ("Del", false, BtnAction::SheetNumpadBackspace),
            ("Clear", false, BtnAction::SheetNumpadClear),
            ("ABC (KB)", false, BtnAction::SheetNumpadQwerty),
            ("Cancel", false, BtnAction::SheetNumpadCancel),
            ("Save", true, BtnAction::SheetNumpadSave),
        ];
        for (i, (lbl, prim, act)) in acts.into_iter().enumerate() {
            let br = Rect::new(gx + i as i32 * (bw + gap), ky + 4, bw, 122);
            self.draw_button(canvas, br, lbl, prim, act);
        }
    }


    fn draw_sheet_files(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let host = self.cfg.active_host_label();
        let sub = if self.sheet_file_query.is_empty() {
            format!("Local .xlsx / .csv files on {host} (Desktop, Documents, Downloads)")
        } else {
            format!("Filter: '{}' · {} file(s) found on {host}", self.sheet_file_query, self.sheet_files.len())
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Sheet", BtnAction::SheetBackToGrid)),
            "Open Excel Workbook",
            &sub,
            Some(("+ New Book", BtnAction::SheetNew)),
        );

        let bar_y = top + 12;
        self.draw_button(canvas, Rect::new(36, bar_y, 260, 82), "Search Files", false, BtnAction::SheetSearchFiles);
        self.draw_button(canvas, Rect::new(316, bar_y, 220, 82), "Refresh", false, BtnAction::SheetOpenFiles);

        let mut y = bar_y + 106;
        let files = self.sheet_files.clone();
        if files.is_empty() {
            self.fonts.draw_centered(
                canvas,
                w / 2,
                h / 2,
                "No .xlsx or .csv workbooks found in watched folders. Tap + New Book to start one.",
                30.0,
                false,
                DARK_GRAY,
                Some(w - 160),
            );
            return;
        }
        let row_h = 114;
        for f in files.into_iter().take(15) {
            if y + row_h > h - 40 {
                break;
            }
            let r = Rect::new(36, y, w - 72, row_h - 14);
            canvas.fill_rounded_rect(r, 14, WHITE, Some((3, BLACK)));
            let kb = (f.size as f32 / 1024.0).max(0.1);
            let ext_tag = f.ext.to_ascii_uppercase();
            let badge = Rect::new(r.x + 18, r.y + 22, 108, 54);
            canvas.fill_rounded_rect(badge, 8, BLACK, None);
            self.fonts.draw_centered(canvas, badge.x + badge.w / 2, badge.y + badge.h / 2, &ext_tag, 22.0, true, WHITE, Some(96));
            self.fonts.draw_text(canvas, r.x + 146, r.y + 18, &f.name, 30.0, true, BLACK, Some(r.w - 370));
            let meta = format!("Folder: {}  ·  {kb:.1} KB", f.folder);
            self.fonts.draw_text(canvas, r.x + 146, r.y + 56, &meta, 23.0, false, DARK_GRAY, Some(r.w - 370));
            let open_r = Rect::new(r.x + r.w - 196, r.y + 14, 174, 72);
            self.draw_button(canvas, open_r, "Open", true, BtnAction::SheetOpenFilePath(f.path.clone()));
            y += row_h;
        }
    }


    fn draw_builder_code(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let title = if !self.live_title.is_empty() {
            format!("HTML Source · {}", self.live_title)
        } else {
            "HTML Source".to_string()
        };
        let line_count = self.live_html_source.lines().count();
        let sub = if self.live_html_source.trim().is_empty() {
            "No HTML generated yet".to_string()
        } else {
            format!("{line_count} lines  ·  {} bytes  ·  Swipe or use Up/Down", self.live_html_source.len())
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Page", BtnAction::BuilderBackToCanvas)),
            &title,
            &sub,
            Some(("Prompt Edit", BtnAction::BuilderPrompt)),
        );

        let footer_h = 156;
        let code_box = Rect::new(36, top + 20, w - 72, h - top - footer_h - 36);
        canvas.fill_rounded_rect(code_box, 14, LIGHT_BG, Some((3, BLACK)));

        if self.live_html_source.trim().is_empty() {
            self.fonts.draw_centered(
                canvas,
                code_box.x + code_box.w / 2,
                code_box.y + code_box.h / 2,
                "Blank canvas — sketch or prompt Hermes to generate HTML source.",
                32.0,
                false,
                DARK_GRAY,
                Some(code_box.w - 80),
            );
        } else {
            // Wrap long HTML lines while keeping explicit line numbers
            let mut display_lines: Vec<String> = Vec::new();
            let text_w = code_box.w - 64;
            for (idx, line) in self.live_html_source.lines().enumerate() {
                let expanded = line.replace('\t', "  ");
                let wrapped = self.fonts.wrap_lines(&expanded, 25.0, false, text_w - 92);
                if wrapped.is_empty() {
                    display_lines.push(format!("{:03} |", idx + 1));
                } else {
                    for (sub_i, seg) in wrapped.into_iter().enumerate() {
                        if sub_i == 0 {
                            display_lines.push(format!("{:03} | {seg}", idx + 1));
                        } else {
                            display_lines.push(format!("    | {seg}"));
                        }
                    }
                }
            }
            let line_h = 38;
            let visible = ((code_box.h - 40) / line_h).max(1) as usize;
            if self.code_scroll > display_lines.len().saturating_sub(visible) {
                self.code_scroll = display_lines.len().saturating_sub(visible);
            }
            for (i, line) in display_lines.iter().skip(self.code_scroll).take(visible).enumerate() {
                self.fonts.draw_text(
                    canvas,
                    code_box.x + 28,
                    code_box.y + 20 + i as i32 * line_h,
                    line,
                    25.0,
                    false,
                    BLACK,
                    Some(text_w),
                );
            }
        }

        let fy = h - footer_h + 16;
        canvas.fill_rect(Rect::new(0, h - footer_h, w, 3), BLACK);
        let pad = 28;
        let gap = 16;
        let specs: [(&str, bool, BtnAction); 4] = [
            ("Back to Builder", true, BtnAction::BuilderBackToCanvas),
            ("Prompt Edit", false, BtnAction::BuilderPrompt),
            ("Up", false, BtnAction::CodeScrollUp),
            ("Down", false, BtnAction::CodeScrollDown),
        ];
        let bw = (w - pad * 2 - gap * 3) / 4;
        for (i, (lbl, prim, act)) in specs.into_iter().enumerate() {
            self.draw_button(canvas, Rect::new(pad + i as i32 * (bw + gap), fy, bw, 112), lbl, prim, act);
        }
    }


    fn draw_chat_list(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            "Chat History",
            "Tap any conversation to read or continue",
            Some(("New Paper", BtnAction::OpenNewPaper)),
        );
        let pad = 44;
        let row_h = 138;
        let mut y = top + 30;
        if self.sessions.is_empty() {
            self.fonts.draw_centered(canvas, w / 2, h / 2, "No conversations yet.", 36.0, false, DARK_GRAY, Some(w - 120));
            return;
        }
        let max_rows = ((h - y - 40) / (row_h + 18)).max(1) as usize;
        let items: Vec<SessionSummary> = self.sessions.iter().take(max_rows).cloned().collect();
        for sess in items {
            let r = Rect::new(pad, y, w - pad * 2, row_h);
            canvas.fill_rounded_rect(r, 14, WHITE, Some((3, BLACK)));
            let title = if sess.title.is_empty() { sess.id.clone() } else { sess.title.clone() };
            self.fonts.draw_text(canvas, r.x + 32, r.y + 28, &title, 34.0, true, BLACK, Some(r.w - 220));
            let cnt = format!("{} msgs", sess.count);
            self.fonts.draw_text(canvas, r.x + r.w - 180, r.y + 44, &cnt, 26.0, false, DARK_GRAY, Some(150));
            self.buttons.push(HitButton { rect: r, action: BtnAction::SelectSession(sess.id) });
            y += row_h + 18;
        }
    }


    fn load_feed(&mut self) {
        if self.feed_loaded {
            return;
        }
        // Prefer the bridge feed (live file on the LAN host); fall back to the
        // on-device copy in air-gap mode or when the bridge is unreachable.
        if !self.cfg.air_gap {
            if let Ok(resp) = self.bridge.xfeed_state(&self.cfg) {
                if !resp.posts.is_empty() {
                    self.feed_posts = resp
                        .posts
                        .into_iter()
                        .map(|p| FeedPost { handle: p.handle, text: p.text })
                        .collect();
                    self.feed_auth = resp.auth.clone();
                    self.feed_loaded = true;
                    return;
                }
            }
        }
        let raw = self.store.load_xfeed();
        self.feed_posts = parse_feed(&raw);
        self.feed_auth = "local".to_string();
        self.feed_loaded = true;
    }

    fn draw_xfeed(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        self.load_feed();
        let auth_label = match self.feed_auth.as_str() {
            "logged-in" => "Logged in \u{00b7} your timeline".to_string(),
            "public" => "Public profile \u{00b7} not logged in".to_string(),
            "local" => "Local feed \u{00b7} offline".to_string(),
            _ => "Local posts \u{00b7} swipe or Up/Down to scroll".to_string(),
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            "X.com Feed",
            &auth_label,
            Some(("Refresh", BtnAction::FeedRefresh)),
        );

        let footer_h = 150;
        let area_top = top + 12;
        let area_bottom = h - footer_h - 8;
        canvas.fill_rect(Rect::new(0, area_top, w, area_bottom - area_top), WHITE);

        let pad = 44;
        let text_w = w - pad * 2 - 48;

        // Compute layout
        struct PostLayout {
            post_idx: usize,
            y: i32,
            card_h: i32,
            lines: Vec<String>,
        }
        let mut layouts: Vec<PostLayout> = Vec::new();
        let mut y = 0;
        for (i, post) in self.feed_posts.iter().enumerate() {
            let handle_h = 48;
            let lines = self.fonts.wrap_lines(&post.text, 30.0, false, text_w);
            let text_h = lines.len() as i32 * 40;
            let card_h = handle_h + text_h + 40;
            layouts.push(PostLayout { post_idx: i, y, card_h, lines });
            y += card_h + 20;
        }
        let total = y;
        let max_scroll = (total - (area_bottom - area_top)).max(0);
        if self.feed_scroll > max_scroll {
            self.feed_scroll = max_scroll;
        }
        if self.feed_scroll < 0 {
            self.feed_scroll = 0;
        }

        if self.feed_posts.is_empty() {
            let path = self.store.xfeed_path();
            self.fonts.draw_centered(
                canvas,
                w / 2,
                area_top + (area_bottom - area_top) / 2 - 60,
                "No X.com posts yet",
                44.0,
                true,
                BLACK,
                Some(w - 160),
            );
            self.fonts.draw_centered(
                canvas,
                w / 2,
                area_top + (area_bottom - area_top) / 2 + 20,
                "Drop an xfeed.txt file into the Hermes drafts folder",
                28.0,
                false,
                DARK_GRAY,
                Some(w - 160),
            );
            self.fonts.draw_centered(
                canvas,
                w / 2,
                area_top + (area_bottom - area_top) / 2 + 78,
                &format!("{path:?}  \u{00b7}  separate posts with ---"),
                24.0,
                false,
                MID_GRAY,
                Some(w - 160),
            );
        } else {
            for lay in &layouts {
                let screen_y = area_top + lay.y - self.feed_scroll;
                if screen_y + lay.card_h < area_top || screen_y > area_bottom {
                    continue;
                }
                let card = Rect::new(pad, screen_y, w - pad * 2, lay.card_h);
                canvas.fill_rounded_rect(card, 16, WHITE, Some((3, BLACK)));
                let post = &self.feed_posts[lay.post_idx];
                let handle_y = screen_y + 16;
                if handle_y >= area_top - 4 {
                    self.fonts.draw_text(canvas, card.x + 24, handle_y, &post.handle, 26.0, true, DARK_GRAY, Some(card.w - 48));
                }
                let mut ly = screen_y + 48 + 8;
                for line in &lay.lines {
                    if ly >= area_top && ly < area_bottom {
                        self.fonts.draw_text(canvas, card.x + 24, ly, line, 30.0, false, BLACK, Some(card.w - 48));
                    }
                    ly += 40;
                }
            }
        }

        // Footer Up / Down buttons
        let fy = h - footer_h + 16;
        let gap = 16;
        let pad_b = 28;
        let bw = (w - pad_b * 2 - gap) / 2;
        self.draw_button(canvas, Rect::new(pad_b, fy, bw, 112), "Up", false, BtnAction::FeedScrollUp);
        self.draw_button(canvas, Rect::new(pad_b + bw + gap, fy, bw, 112), "Down", false, BtnAction::FeedScrollDown);
    }

    fn draw_text_viewer(&mut self, canvas: &mut Canvas, w: i32, h: i32, is_reply: bool) {
        let title = self.viewer_title.clone();
        let sub = if is_reply && self.reply_page_updated {
            "Hermes updated your HTML page!"
        } else {
            "Scroll with Up/Down or swipe"
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Back", if is_reply { BtnAction::ReplyBackToPage } else { BtnAction::OpenChatHistory })),
            &title,
            sub,
            None,
        );

        let footer_h = 156;
        let text_area = Rect::new(56, top + 28, w - 112, h - top - footer_h - 48);
        let lines = self.fonts.wrap_lines(&self.viewer_text, 34.0, false, text_area.w);
        let line_h = 50;
        let visible = (text_area.h / line_h).max(1) as usize;
        if self.viewer_scroll > lines.len().saturating_sub(visible) {
            self.viewer_scroll = lines.len().saturating_sub(visible);
        }
        for (i, line) in lines.iter().skip(self.viewer_scroll).take(visible).enumerate() {
            self.fonts.draw_text(canvas, text_area.x, text_area.y + i as i32 * line_h, line, 34.0, false, BLACK, Some(text_area.w));
        }

        let fy = h - footer_h + 16;
        canvas.fill_rect(Rect::new(0, h - footer_h, w, 3), BLACK);
        let pad = 28;
        let gap = 16;
        if is_reply {
            let back_lbl = if self.reply_page_updated { "View Updated Page" } else { "Back to Paper" };
            let specs: [(&str, bool, BtnAction); 5] = [
                (back_lbl, true, BtnAction::ReplyBackToPage),
                ("Reply (Type)", false, BtnAction::ReplyTypeFollowup),
                ("Full Chat", false, BtnAction::ReplyViewFullChat),
                ("Up", false, BtnAction::ScrollUp),
                ("Down", false, BtnAction::ScrollDown),
            ];
            let bw = (w - pad * 2 - gap * 4) / 5;
            for (i, (lbl, prim, act)) in specs.into_iter().enumerate() {
                self.draw_button(canvas, Rect::new(pad + i as i32 * (bw + gap), fy, bw, 112), lbl, prim, act);
            }
        } else {
            let specs: [(&str, bool, BtnAction); 4] = [
                ("Use This Chat", true, BtnAction::ChatUseActive),
                ("Reply (Type)", false, BtnAction::ChatReplyType),
                ("Up", false, BtnAction::ScrollUp),
                ("Down", false, BtnAction::ScrollDown),
            ];
            let bw = (w - pad * 2 - gap * 3) / 4;
            for (i, (lbl, prim, act)) in specs.into_iter().enumerate() {
                self.draw_button(canvas, Rect::new(pad + i as i32 * (bw + gap), fy, bw, 112), lbl, prim, act);
            }
        }
    }


    fn draw_outbox(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let count = self.outbox_items.len();
        let sub = if self.cfg.air_gap {
            format!("{count} queued locally  ·  Air-Gap Mode is ON")
        } else {
            format!("{count} waiting  ·  They go out by themselves once there is a connection")
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            "Offline Outbox",
            &sub,
            Some(("Sync All", BtnAction::SyncOutbox)),
        );
        let pad = 44;
        let row_h = 138;
        let mut y = top + 30;
        if self.outbox_items.is_empty() {
            self.fonts.draw_centered(
                canvas,
                w / 2,
                h / 2,
                "Outbox is empty — all notes and artwork are synced.",
                34.0,
                false,
                DARK_GRAY,
                Some(w - 120),
            );
            return;
        }
        let max_rows = ((h - y - 40) / (row_h + 18)).max(1) as usize;
        let items: Vec<OutboxItem> = self.outbox_items.iter().take(max_rows).cloned().collect();
        for item in items {
            let r = Rect::new(pad, y, w - pad * 2, row_h);
            canvas.fill_rounded_rect(r, 14, WHITE, Some((3, BLACK)));
            self.fonts.draw_text(canvas, r.x + 32, r.y + 30, &item.label, 33.0, true, BLACK, Some(r.w - 280));
            let kind_str = match item.payload {
                OutboxKind::Paper { .. } => "Paper / HTML Note",
                OutboxKind::Art { .. } => "Art Studio Request",
            };
            self.fonts.draw_text(canvas, r.x + 32, r.y + 78, kind_str, 24.0, false, DARK_GRAY, Some(r.w - 280));
            let del_r = Rect::new(r.x + r.w - 220, r.y + 24, 192, 90);
            self.draw_button(canvas, del_r, "Discard", false, BtnAction::DeleteOutbox(item.id));
            y += row_h + 18;
        }
    }


    fn draw_settings(&mut self, canvas: &mut Canvas, w: i32, _h: i32) {
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            "Settings",
            "Air-gap, radio, frontlight, bridge connection, and power",
            None,
        );
        let pad = 56;
        let row_w = w - pad * 2;
        let row_h = 112;
        let row_gap = 16;
        let mut y = top + 24;

        // 0. Active Hermes Host (Primary <-> Fleet)
        {
            let r = Rect::new(pad, y, row_w, row_h);
            canvas.fill_rounded_rect(r, 14, LIGHT_BG, Some((4, BLACK)));
            let label = format!(
                "Active Hermes Host:  {}  ({})",
                self.cfg.active_host_label(),
                self.bridge_status
            );
            self.fonts.draw_text(canvas, r.x + 32, r.y + 40, &label, 30.0, true, BLACK, Some(r.w - 360));
            let br = Rect::new(r.x + r.w - 310, r.y + 16, 284, 86);
            let drop_lbl = format!("{} v", self.cfg.active_host_label());
            self.draw_button(canvas, br, &drop_lbl, true, BtnAction::OpenHostDropdown);
            y += row_h + row_gap;
        }

        // 1. Air-Gap Mode
        {
            let r = Rect::new(pad, y, row_w, row_h);
            let fill = if self.cfg.air_gap { LIGHT_BG } else { WHITE };
            canvas.fill_rounded_rect(r, 14, fill, Some((if self.cfg.air_gap { 5 } else { 3 }, BLACK)));
            let label = if self.cfg.air_gap {
                "Air-Gap Mode:  ON  (blocks bridge & remote server)"
            } else {
                "Air-Gap Mode:  OFF  (online with Hermes)"
            };
            self.fonts.draw_text(canvas, r.x + 32, r.y + 40, label, 30.0, self.cfg.air_gap, BLACK, Some(r.w - 320));
            let br = Rect::new(r.x + r.w - 260, r.y + 16, 234, 86);
            self.draw_button(
                canvas,
                br,
                if self.cfg.air_gap { "Turn Off" } else { "Air-Gap" },
                self.cfg.air_gap,
                BtnAction::ToggleAirGap,
            );
            y += row_h + row_gap;
        }

        // 2. Wi-Fi Radio (hardware wirelessEnable)
        {
            let r = Rect::new(pad, y, row_w, row_h);
            canvas.fill_rounded_rect(r, 14, WHITE, Some((3, BLACK)));
            let wifi_state = match read_wifi_radio() {
                Some(true) => "ON",
                Some(false) => "OFF",
                None => "Unknown",
            };
            let label = format!("Wi-Fi Radio:  {wifi_state}");
            self.fonts.draw_text(canvas, r.x + 32, r.y + 40, &label, 30.0, false, BLACK, Some(r.w - 440));
            let off_r = Rect::new(r.x + r.w - 416, r.y + 16, 184, 86);
            let on_r = Rect::new(r.x + r.w - 212, r.y + 16, 184, 86);
            self.draw_button(canvas, off_r, "Radio Off", false, BtnAction::WifiOff);
            self.draw_button(canvas, on_r, "Radio On", false, BtnAction::WifiOn);
            y += row_h + row_gap;
        }

        // 3. Hardware Frontlight
        {
            let r = Rect::new(pad, y, row_w, row_h);
            canvas.fill_rounded_rect(r, 14, WHITE, Some((3, BLACK)));
            let pct = frontlight_percent();
            let label = format!("Frontlight Brightness:  {pct}%");
            self.fonts.draw_text(canvas, r.x + 32, r.y + 40, &label, 30.0, false, BLACK, Some(r.w - 500));
            let off_r = Rect::new(r.x + r.w - 472, r.y + 16, 144, 86);
            let dn_r = Rect::new(r.x + r.w - 312, r.y + 16, 136, 86);
            let up_r = Rect::new(r.x + r.w - 160, r.y + 16, 136, 86);
            self.draw_button(canvas, off_r, "Off", false, BtnAction::LightOff);
            self.draw_button(canvas, dn_r, "-", false, BtnAction::LightDown);
            self.draw_button(canvas, up_r, "+", false, BtnAction::LightUp);
            y += row_h + row_gap;
        }

        // 4. Offline Outbox
        {
            let r = Rect::new(pad, y, row_w, row_h);
            canvas.fill_rounded_rect(r, 14, WHITE, Some((3, BLACK)));
            let label = format!("Offline Outbox:  {} queued", self.outbox_items.len());
            self.fonts.draw_text(canvas, r.x + 32, r.y + 40, &label, 30.0, false, BLACK, Some(r.w - 440));
            let view_r = Rect::new(r.x + r.w - 416, r.y + 16, 184, 86);
            let sync_r = Rect::new(r.x + r.w - 212, r.y + 16, 184, 86);
            self.draw_button(canvas, view_r, "View", false, BtnAction::OpenOutbox);
            self.draw_button(canvas, sync_r, "Sync", !self.outbox_items.is_empty() && !self.cfg.air_gap, BtnAction::SyncOutbox);
            y += row_h + row_gap;
        }

        let key_masked = if self.cfg.remote_key.is_empty() {
            "(not set)".to_string()
        } else {
            format!("•••••• ({} chars)", self.cfg.remote_key.len())
        };
        let mask_endpoint = |raw: &str| -> String {
            let s = raw.trim();
            if s.is_empty() {
                "(not set)".to_string()
            } else {
                "Configured (private)".to_string()
            }
        };

        let rows: [(String, &str, BtnAction); 7] = [
            (format!("Primary Bridge:  {}", mask_endpoint(&self.cfg.bridge_url)), "Edit", BtnAction::EditBridgeUrl),
            (format!("Secondary Bridge:  {}", mask_endpoint(&self.cfg.onyx_bridge_url)), "Edit", BtnAction::EditOnyxUrl),
            (format!("Fallback LAN Bridge:  {}", mask_endpoint(&self.cfg.lan_url)), "Edit", BtnAction::EditLanUrl),
            (format!("Remote Key:  {key_masked}"), "Edit", BtnAction::EditRemoteKey),
            (format!("Paper Style:  {}", if self.cfg.ruled_paper { "Ruled Lines" } else { "Blank White" }), "Toggle", BtnAction::ToggleRuled),
            (format!("Follow the agent:  {}", if self.cfg.follow_agent { "ON  (new pages open by themselves on Home)" } else { "OFF  (new pages wait under To Review)" }), "Toggle", BtnAction::ToggleFollowAgent),
            (format!("Bridge Status ({}):  {}", self.cfg.active_host_label(), self.bridge_status), "Test Now", BtnAction::TestBridge),
        ];

        for (desc, btn_lbl, act) in rows {
            let r = Rect::new(pad, y, row_w, row_h);
            canvas.fill_rounded_rect(r, 14, WHITE, Some((3, BLACK)));
            self.fonts.draw_text(canvas, r.x + 32, r.y + 40, &desc, 29.0, false, BLACK, Some(r.w - 310));
            let br = Rect::new(r.x + r.w - 250, r.y + 16, 224, 86);
            self.draw_button(canvas, br, btn_lbl, false, act);
            y += row_h + row_gap;
        }

        // Executive Wake PIN Lock
        {
            let r = Rect::new(pad, y, row_w, row_h);
            let locked = !self.cfg.pin_code.trim().is_empty();
            canvas.fill_rounded_rect(r, 14, WHITE, Some((3, BLACK)));
            let label = if locked {
                format!("Wake PIN Lock:  ON  ({} digits)", self.cfg.pin_code.trim().len())
            } else {
                "Wake PIN Lock:  OFF  (no PIN on wake)".to_string()
            };
            self.fonts.draw_text(canvas, r.x + 32, r.y + 38, &label, 29.0, false, BLACK, Some(r.w - 440));
            if locked {
                let clr_r = Rect::new(r.x + r.w - 416, r.y + 14, 184, 84);
                self.draw_button(canvas, clr_r, "Clear PIN", false, BtnAction::ClearPinCode);
            }
            let set_r = Rect::new(r.x + r.w - 212, r.y + 14, 184, 84);
            self.draw_button(canvas, set_r, "Set PIN", false, BtnAction::EditPinCode);
            y += row_h + row_gap;
        }

        // Device Power (Sleep / Exit to Kindle / Reboot)
        {
            let r = Rect::new(pad, y, row_w, row_h);
            canvas.fill_rounded_rect(r, 14, WHITE, Some((3, BLACK)));
            self.fonts.draw_text(canvas, r.x + 32, r.y + 38, "Device Power", 30.0, true, BLACK, Some(r.w - 760));
            let slp_r = Rect::new(r.x + r.w - 716, r.y + 14, 196, 84);
            let ext_r = Rect::new(r.x + r.w - 504, r.y + 14, 256, 84);
            let rbt_r = Rect::new(r.x + r.w - 232, r.y + 14, 206, 84);
            self.draw_button(canvas, slp_r, "Sleep", false, BtnAction::EnterSleep);
            self.draw_button(canvas, ext_r, "Kindle Home", false, BtnAction::ExitToKindle);
            self.draw_button(canvas, rbt_r, "Reboot", false, BtnAction::RebootKindle);
        }
    }


    fn draw_pin_lock(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        canvas.fill_rounded_rect(Rect::new(64, 64, w - 128, h - 128), 24, WHITE, Some((4, BLACK)));
        let lock_title = self.cfg.os_name().to_uppercase();
        self.fonts.draw_centered(canvas, w / 2, 270, &lock_title, 78.0, true, BLACK, Some(w - 200));
        self.fonts.draw_centered(
            canvas,
            w / 2,
            356,
            "Enter PIN to unlock your executive workspace",
            30.0,
            false,
            DARK_GRAY,
            Some(w - 200),
        );

        let expected_len = self.cfg.pin_code.trim().len().max(4);
        let entered_len = self.pin_entry.len();
        let dot_gap = 64;
        let total_w = (expected_len as i32 - 1) * dot_gap;
        let start_x = w / 2 - total_w / 2;
        for i in 0..expected_len {
            let cx = start_x + i as i32 * dot_gap;
            if i < entered_len {
                canvas.fill_circle(cx, 480, 18, BLACK);
            } else {
                canvas.fill_circle(cx, 480, 18, RULE_GRAY);
                canvas.fill_circle(cx, 480, 13, WHITE);
            }
        }

        let keys: [[(&str, BtnAction); 3]; 4] = [
            [("1", BtnAction::PinDigit('1')), ("2", BtnAction::PinDigit('2')), ("3", BtnAction::PinDigit('3'))],
            [("4", BtnAction::PinDigit('4')), ("5", BtnAction::PinDigit('5')), ("6", BtnAction::PinDigit('6'))],
            [("7", BtnAction::PinDigit('7')), ("8", BtnAction::PinDigit('8')), ("9", BtnAction::PinDigit('9'))],
            [("Clear", BtnAction::PinClear), ("0", BtnAction::PinDigit('0')), ("Del", BtnAction::PinBackspace)],
        ];
        let bw = 270;
        let bh = 160;
        let gap = 36;
        let grid_w = bw * 3 + gap * 2;
        let gx0 = (w - grid_w) / 2;
        let gy0 = 620;
        for (r, row) in keys.into_iter().enumerate() {
            for (c, (lbl, act)) in row.into_iter().enumerate() {
                let rect = Rect::new(gx0 + c as i32 * (bw + gap), gy0 + r as i32 * (bh + gap), bw, bh);
                self.draw_button(canvas, rect, lbl, false, act);
            }
        }
    }


    // ---- Input Handling ---------------------------------------------------

    pub fn handle_event(&mut self, ev: InputEvent, display: &mut Display) {
        // Debounce PowerButton & ignore wake-button echoes right after Linux suspend/resume
        if matches!(ev, InputEvent::PowerButton) {
            if let Some(until) = self.ignore_power_until {
                if Instant::now() < until {
                    return;
                }
            }
            if let Some(prev) = self.last_power_at {
                if prev.elapsed().as_millis() < 1200 {
                    return;
                }
            }
        }

        // While on the Hermes sleep cover, ANY PowerButton, FingerTap, FingerSwipe, or PenDown wakes cleanly!
        // (Prevents ever getting stuck/frozen after USB plug-in, magnetic cover wake, or powerd desync.)
        if self.sleeping {
            if matches!(
                ev,
                InputEvent::PowerButton
                    | InputEvent::FingerTap { .. }
                    | InputEvent::FingerSwipe { .. }
                    | InputEvent::PenDown { .. }
            ) {
                self.wake_from_sleep(display);
            }
            return;
        }

        // Keyboard captures all finger/pen taps when open
        if let Some((mut kb, target)) = self.keyboard.take() {
            if matches!(ev, InputEvent::PowerButton) {
                self.enter_sleep(display);
                return;
            }
            let pos = match ev {
                InputEvent::FingerTap { x, y } | InputEvent::PenDown { x, y, .. } => Some((x, y)),
                _ => None,
            };
            if let Some((x, y)) = pos {
                match kb.handle_tap(x, y) {
                    KeyboardAction::None => {
                        self.keyboard = Some((kb, target));
                    }
                    KeyboardAction::Changed => {
                        self.keyboard = Some((kb, target));
                        self.render(display, Waveform::Du);
                    }
                    KeyboardAction::Cancel => {
                        self.render(display, Waveform::Gl16);
                    }
                    KeyboardAction::Submit(text) => {
                        self.on_keyboard_submit(target, text, display);
                    }
                }
            } else {
                self.keyboard = Some((kb, target));
            }
            return;
        }

        match ev {
            InputEvent::FingerTap { x, y } => {
                self.handle_tap(x, y, display);
            }
            InputEvent::FingerSwipe { dx, dy, start_x: _, start_y } => {
                // Pull-down Quick Settings shade from top bezel/header (never on PinLock!)
                if self.screen != Screen::PinLock
                    && !self.quick_shade_open
                    && !self.host_dropdown_open
                    && start_y <= 240
                    && dy >= 90
                    && dy.abs() > dx.abs()
                {
                    self.quick_shade_open = true;
                    self.render(display, Waveform::Gl16);
                    return;
                }
                if self.quick_shade_open {
                    if dy <= -70 {
                        self.quick_shade_open = false;
                        self.render(display, Waveform::Gl16);
                    }
                    return;
                }
                match self.screen {
                    Screen::Paper => {
                        if let Some(ref mut job) = self.pending_paper_job {
                            job.user_panned = true;
                        }
                        self.paper_view.pan_by_screen(dx, dy);
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Reader => {
                        self.reader_view.pan_by_screen(dx, dy);
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::MangaPage => {
                        if self.manga_view.zoom > 1.05 {
                            self.manga_view.pan_by_screen(dx, dy);
                            self.render(display, Waveform::Gl16);
                        } else if dx.abs() >= 60 {
                            // In RTL (Manga): swipe right (dx > 0) = Next Page, swipe left (dx < 0) = Prev Page
                            let go_next = if self.manga_rtl { dx > 0 } else { dx < 0 };
                            self.turn_manga_page(go_next, display);
                        }
                    }
                    Screen::MangaSeries => {
                        if dx < -70 {
                            let max_p = self.manga_series.len().max(1).div_ceil(6).saturating_sub(1);
                            if self.manga_shelf_page < max_p {
                                self.manga_shelf_page += 1;
                                self.ensure_visible_manga_covers(display);
                                self.render(display, Waveform::Gl16);
                            }
                        } else if dx > 70 && self.manga_shelf_page > 0 {
                            self.manga_shelf_page -= 1;
                            self.ensure_visible_manga_covers(display);
                            self.render(display, Waveform::Gl16);
                        }
                    }
                    Screen::PaperPages if dx.abs() > 70 => self.pages_key(PagesKey::Turn(if dx < 0 { 1 } else { -1 }), display),
                    Screen::MangaChapters => {
                        if dx < -70 && self.manga_chapters_page < self.manga_chapters_total_pages {
                            let next = self.manga_chapters_page + 1;
                            self.load_manga_chapters_page(next, display);
                        } else if dx > 70 && self.manga_chapters_page > 1 {
                            let prev = self.manga_chapters_page - 1;
                            self.load_manga_chapters_page(prev, display);
                        }
                    }
                    Screen::Story => self.story_swipe(dx, display),
                    Screen::GamePlay => {
                        let cmd = self.games.handle_swipe(dx, dy);
                        self.apply_game_command(cmd, display);
                    }
                    Screen::Newspaper => {
                        self.news_view.pan_by_screen(dx, dy);
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Builder => {
                        self.builder_view.pan_by_screen(dx, dy);
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Sheets => {
                        if !self.sheet_numpad_open {
                            if dy.abs() >= dx.abs() {
                                if dy < -60 {
                                    self.sheet_row_offset += 4;
                                    self.render(display, Waveform::Gl16);
                                } else if dy > 60 {
                                    self.sheet_row_offset = self.sheet_row_offset.saturating_sub(4);
                                    self.render(display, Waveform::Gl16);
                                }
                            } else if dx < -60 {
                                self.sheet_col_offset = (self.sheet_col_offset + 2).min(20);
                                self.render(display, Waveform::Gl16);
                            } else if dx > 60 {
                                self.sheet_col_offset = self.sheet_col_offset.saturating_sub(2);
                                self.render(display, Waveform::Gl16);
                            }
                        }
                    }
                    Screen::Reply | Screen::ChatView => {
                        if dy < -60 {
                            self.viewer_scroll += 10;
                            self.render(display, Waveform::Gl16);
                        } else if dy > 60 {
                            self.viewer_scroll = self.viewer_scroll.saturating_sub(10);
                            self.render(display, Waveform::Gl16);
                        }
                    }
                    Screen::BuilderCode => {
                        if dy < -60 {
                            self.code_scroll += 16;
                            self.render(display, Waveform::Gl16);
                        } else if dy > 60 {
                            self.code_scroll = self.code_scroll.saturating_sub(16);
                            self.render(display, Waveform::Gl16);
                        }
                    }
                    Screen::XFeed => {
                        if dy < -60 {
                            self.feed_scroll += 340;
                            self.render(display, Waveform::Gl16);
                        } else if dy > 60 {
                            self.feed_scroll = (self.feed_scroll - 340).max(0);
                            self.render(display, Waveform::Gl16);
                        }
                    }
                    _ => {}
                }
            }
            InputEvent::PenDown { x, y, pressure, tool } => {
                if self.host_dropdown_open || self.quick_shade_open {
                    self.handle_tap(x, y, display);
                    return;
                }
                if matches!(self.screen, Screen::GamesHub | Screen::GamePlay) {
                    let swipes = self.screen == Screen::GamePlay && self.games.active == crate::games::GameKind::Game2048;
                    self.game_pen = (swipes && !self.games.hits.iter().any(|b| b.rect.contains(x, y))).then_some(((x, y), (x, y)));
                    if self.screen == Screen::GamePlay && self.games.active == crate::games::GameKind::WordSearch && self.games.search.grid.contains(x, y) {
                        self.game_line = vec![(x, y)];
                        return;
                    }
                    self.handle_game_tap(x, y, Some(tool), display);
                    return;
                }
                if self.screen == Screen::Builder && self.builder_prompt_pad_open {
                    if self.buttons.iter().any(|b| b.rect.contains(x, y)) {
                        self.handle_tap(x, y, display);
                        return;
                    }
                    if self.builder_prompt_rect.contains(x, y) {
                        self.on_prompt_pad_pen_down(x, y, pressure, tool, display);
                    }
                    return;
                }
                // On Sheets, allow pen to draw markups directly on the grid (unless Accounting Numpad is open!)
                let on_button = if matches!(self.screen, Screen::Sheets) && !self.sheet_numpad_open {
                    !self.canvas_rect.contains(x, y)
                } else {
                    self.buttons.iter().any(|b| b.rect.contains(x, y))
                };
                if on_button
                    || !matches!(
                        self.screen,
                        Screen::Paper | Screen::Reader | Screen::Newspaper | Screen::Builder | Screen::Sheets | Screen::Art | Screen::Story | Screen::Guess
                    )
                    || !self.canvas_rect.contains(x, y)
                {
                    self.handle_tap(x, y, display);
                    return;
                }
                if self.screen == Screen::Art {
                    self.art_pen_down(x, y, pressure, tool, display);
                    return;
                }
                if self.screen == Screen::Story {
                    self.story_pen_down(x, y, pressure, tool, display);
                    return;
                }
                if self.screen == Screen::Guess {
                    self.guess_pen_down(x, y, pressure, tool, display);
                    return;
                }
                self.on_pen_down(x, y, pressure, tool, display);
            }
            InputEvent::PenMove { x, y, pressure, tool } => {
                if let Some((_, now)) = self.game_pen.as_mut() {
                    *now = (x, y);
                    return;
                }
                if let Some(&(x0, y0)) = self.game_line.last() {
                    if (x - x0).abs() + (y - y0).abs() >= 4 {
                        self.game_line.push((x, y));
                        display.canvas.draw_thick_line(x0, y0, x, y, 8, BLACK);
                        let area = Rect::new(x.min(x0) - 8, y.min(y0) - 8, (x - x0).abs() + 16, (y - y0).abs() + 16);
                        self.pending_pen_dirty = Some(crate::ink::join(self.pending_pen_dirty, area));
                    }
                    return;
                }
                if self.screen == Screen::Builder && self.builder_prompt_pad_open {
                    if self.builder_prompt_rect.contains(x, y) {
                        self.on_prompt_pad_pen_move(x, y, pressure, tool, display);
                    }
                    return;
                }
                if !self.host_dropdown_open
                    && matches!(
                        self.screen,
                        Screen::Paper | Screen::Reader | Screen::Newspaper | Screen::Builder | Screen::Sheets | Screen::Art | Screen::Story | Screen::Guess
                    )
                    && self.canvas_rect.contains(x, y)
                {
                    if self.screen == Screen::Art {
                        self.art_pen_move(x, y, pressure, tool, display);
                        return;
                    }
                    if self.screen == Screen::Story {
                        self.story_pen_move(x, y, pressure, display);
                        return;
                    }
                    if self.screen == Screen::Guess {
                        self.guess_pen_move(x, y, pressure, display);
                        return;
                    }
                    self.on_pen_move(x, y, pressure, tool, display);
                }
            }
            InputEvent::PenUp => {
                if !self.game_line.is_empty() {
                    self.flush_pending_pen(display);
                    let line = std::mem::take(&mut self.game_line);
                    if self.screen == Screen::GamePlay && self.games.active == crate::games::GameKind::WordSearch {
                        let cmd = crate::games::letter_games::search_stroke(&mut self.games, &line);
                        self.apply_game_command(cmd, display);
                    }
                    return;
                }
                if let Some((from, to)) = self.game_pen.take() {
                    if self.screen == Screen::GamePlay {
                        let cmd = self.games.handle_swipe(to.0 - from.0, to.1 - from.1);
                        self.apply_game_command(cmd, display);
                    }
                    return;
                }
                if self.screen == Screen::Builder && self.builder_prompt_pad_open {
                    self.flush_pending_pen(display);
                    if let Some(s) = self.active_builder_prompt_stroke.take() {
                        self.builder_prompt_strokes.push(s);
                    }
                    return;
                }
                if self.screen == Screen::Art {
                    self.art_pen_up(display);
                    return;
                }
                if self.screen == Screen::Story {
                    self.story_pen_up(display);
                    return;
                }
                if self.screen == Screen::Guess {
                    self.guess_pen_up(display);
                    return;
                }
                self.on_pen_up(display);
            }
            InputEvent::PowerButton => {
                self.enter_sleep(display);
            }
        }
    }


    fn on_prompt_pad_pen_down(&mut self, sx: i32, sy: i32, pressure: f32, tool: PenTool, display: &mut Display) {
        let pr = self.builder_prompt_rect;
        let cx = sx - pr.x;
        let cy = sy - pr.y;
        if matches!(tool, PenTool::Eraser) {
            let r2 = 34 * 34;
            let before = self.builder_prompt_strokes.len();
            self.builder_prompt_strokes.retain(|s| {
                !s.points.iter().any(|&(px, py, _)| (px - cx).pow(2) + (py - cy).pow(2) <= r2)
            });
            if self.builder_prompt_strokes.len() != before {
                self.render(display, Waveform::Gl16);
            }
            return;
        }
        let st = (5.0 + 6.5 * pressure).round() as i32;
        let was_empty = self.builder_prompt_strokes.is_empty();
        self.active_builder_prompt_stroke = Some(Stroke {
            points: vec![(cx, cy, st.max(4))],
            color: BLACK,
        });
        if was_empty {
            let hint_strip = Rect::new(pr.x + 80, pr.y + 18, pr.w - 160, 68);
            display.canvas.fill_rect(hint_strip, WHITE);
            display.flush(hint_strip, Waveform::Du);
        }
        display.canvas.fill_circle(sx, sy, (st / 2).max(2), BLACK);
        let pad = st + 6;
        display.flush(Rect::new(sx - pad, sy - pad, pad * 2, pad * 2), Waveform::A2);
    }

    fn on_prompt_pad_pen_move(&mut self, sx: i32, sy: i32, pressure: f32, tool: PenTool, display: &mut Display) {
        if matches!(tool, PenTool::Eraser) {
            self.on_prompt_pad_pen_down(sx, sy, pressure, tool, display);
            return;
        }
        let pr = self.builder_prompt_rect;
        let cx = sx - pr.x;
        let cy = sy - pr.y;
        let Some(ref mut stroke) = self.active_builder_prompt_stroke else { return };
        let Some(&(lx, ly, _)) = stroke.points.last() else { return };
        let x0 = pr.x + lx;
        let y0 = pr.y + ly;
        if (sx - x0).abs() < 2 && (sy - y0).abs() < 2 {
            return;
        }
        let st = (5.0 + 6.5 * pressure).round() as i32;
        stroke.points.push((cx, cy, st.max(4)));
        display.canvas.draw_thick_line(x0, y0, sx, sy, st.max(4), BLACK);
        let pad = st + 6;
        let dirty = Rect::new(
            x0.min(sx) - pad,
            y0.min(sy) - pad,
            (x0.max(sx) - x0.min(sx)) + pad * 2,
            (y0.max(sy) - y0.min(sy)) + pad * 2,
        );
        self.pending_pen_dirty = Some(match self.pending_pen_dirty {
            Some(prev) => {
                let x1 = prev.x.min(dirty.x);
                let y1 = prev.y.min(dirty.y);
                let x2 = (prev.x + prev.w).max(dirty.x + dirty.w);
                let y2 = (prev.y + prev.h).max(dirty.y + dirty.h);
                Rect::new(x1, y1, x2 - x1, y2 - y1)
            }
            None => dirty,
        });
    }

    fn active_canvas_view(&self) -> CanvasView {
        match self.screen {
            Screen::Paper => self.paper_view,
            Screen::Reader => self.reader_view,
            Screen::Newspaper => self.news_view,
            Screen::Builder => self.builder_view,
            _ => CanvasView::default(),
        }
    }


    fn on_pen_down(&mut self, sx: i32, sy: i32, pressure: f32, tool: PenTool, display: &mut Display) {
        let crect = self.canvas_rect;
        let view = self.active_canvas_view();
        let (cx, cy) = view.screen_to_world(crect, sx, sy);

        if matches!(tool, PenTool::Eraser)
            || (self.screen == Screen::Builder && self.builder_tool == BuilderTool::Erase)
        {
            self.erase_at(cx, cy, display);
            return;
        }

        if self.screen == Screen::Builder {
            match self.builder_tool {
                BuilderTool::Label => {
                    self.builder_label_pos = Some((cx, cy));
                    self.keyboard = Some((
                        OnScreenKeyboard::new(
                            "Place Wireframe Label",
                            "e.g. HEADER, WEATHER, STOCKS, TASKS, FOOTER…",
                            "Place Label",
                            "",
                        ),
                        KeyboardTarget::BuilderLabel,
                    ));
                    self.render(display, Waveform::Du);
                    return;
                }
                BuilderTool::Box | BuilderTool::Split2 | BuilderTool::Line | BuilderTool::Circle => {
                    self.builder_shape_anchor = Some((cx, cy));
                    self.builder_shape_end = Some((cx, cy));
                    // Draw a crisp '+' anchor crosshair at the starting corner (instant A2 feedback)
                    display.canvas.draw_thick_line_clipped(sx - 16, sy, sx + 16, sy, 4, BLACK, crect);
                    display.canvas.draw_thick_line_clipped(sx, sy - 16, sx, sy + 16, 4, BLACK, crect);
                    display.flush(Rect::new(sx - 22, sy - 22, 44, 44), Waveform::A2);
                    return;
                }
                BuilderTool::Pen | BuilderTool::Erase => {}
            }
        }

        // Richer, slightly thicker rollerball ink (5..12px at 1.0x on 300 PPI Scribe)
        let screen_thickness = ((5.0 + 6.5 * pressure).round() as i32).max(4);
        let world_thickness = ((screen_thickness as f32 / view.zoom).round() as i32).max(4);
        let color = BLACK;

        let stroke = Stroke { points: vec![(cx, cy, world_thickness)], color };
        let was_empty = match self.screen {
            Screen::Paper => {
                self.paper_strokes.is_empty()
                    && self.paper_replies.is_empty()
                    && self.paper_attachments.is_empty()
            }
            Screen::Builder => self.builder_strokes.is_empty() && self.live_image.is_none(),
            _ => false,
        };

        match self.screen {
            Screen::Paper => self.active_paper_stroke = Some(stroke),
            Screen::Reader => self.active_reader_stroke = Some(stroke),
            Screen::Newspaper => self.active_news_stroke = Some(stroke),
            Screen::Builder => self.active_builder_stroke = Some(stroke),
            Screen::Sheets => self.active_sheet_stroke = Some(stroke),
            _ => return,
        }

        if was_empty {
            // Clear only the quiet hint banner strip on first pen touch (faster than full-screen render!)
            let hint_strip = Rect::new(crect.x + 120, crect.y + 20, crect.w - 240, 128);
            display.canvas.fill_rect(hint_strip, WHITE);
            if matches!(self.screen, Screen::Paper) && self.cfg.ruled_paper {
                let (_, ry) = view.world_to_screen(crect, 0, 110);
                if ry >= crect.y + 4 && ry < crect.y + crect.h - 4 {
                    display.canvas.fill_rect(Rect::new(48, ry, crect.w - 96, 2), RULE_GRAY);
                }
            }
            display.canvas.fill_circle(sx, sy, (screen_thickness / 2).max(2), color);
            display.flush(hint_strip, Waveform::Du);
            let pad = screen_thickness + 6;
            display.flush(Rect::new(sx - pad, sy - pad, pad * 2, pad * 2), Waveform::A2);
        } else {
            display.canvas.fill_circle(sx, sy, (screen_thickness / 2).max(2), color);
            let pad = screen_thickness + 6;
            display.flush(Rect::new(sx - pad, sy - pad, pad * 2, pad * 2), Waveform::A2);
        }
    }


    fn on_pen_move(&mut self, sx: i32, sy: i32, pressure: f32, tool: PenTool, display: &mut Display) {
        let crect = self.canvas_rect;
        let view = self.active_canvas_view();
        let (cx, cy) = view.screen_to_world(crect, sx, sy);

        if matches!(tool, PenTool::Eraser)
            || (self.screen == Screen::Builder && self.builder_tool == BuilderTool::Erase)
        {
            self.erase_at(cx, cy, display);
            return;
        }
        if self.screen == Screen::Builder && self.builder_shape_anchor.is_some() {
            self.builder_shape_end = Some((cx, cy));
            return;
        }

        let active = match self.screen {
            Screen::Paper => self.active_paper_stroke.as_mut(),
            Screen::Reader => self.active_reader_stroke.as_mut(),
            Screen::Newspaper => self.active_news_stroke.as_mut(),
            Screen::Builder => self.active_builder_stroke.as_mut(),
            Screen::Sheets => self.active_sheet_stroke.as_mut(),
            _ => None,
        };
        let Some(stroke) = active else { return };
        let Some(&(lx, ly, _)) = stroke.points.last() else { return };
        let (x0, y0) = view.world_to_screen(crect, lx, ly);
        if (sx - x0).abs() < 2 && (sy - y0).abs() < 2 {
            return;
        }

        let screen_thickness = ((5.0 + 6.5 * pressure).round() as i32).max(4);
        let world_thickness = ((screen_thickness as f32 / view.zoom).round() as i32).max(4);

        stroke.points.push((cx, cy, world_thickness));
        display.canvas.draw_thick_line(x0, y0, sx, sy, screen_thickness, stroke.color);

        let pad = screen_thickness + 6;
        let rx = x0.min(sx) - pad;
        let ry = y0.min(sy) - pad;
        let rw = (x0.max(sx) - x0.min(sx)) + pad * 2;
        let rh = (y0.max(sy) - y0.min(sy)) + pad * 2;
        let dirty = Rect::new(rx, ry, rw, rh);
        self.pending_pen_dirty = Some(match self.pending_pen_dirty {
            Some(prev) => {
                let x1 = prev.x.min(dirty.x);
                let y1 = prev.y.min(dirty.y);
                let x2 = (prev.x + prev.w).max(dirty.x + dirty.w);
                let y2 = (prev.y + prev.h).max(dirty.y + dirty.h);
                Rect::new(x1, y1, x2 - x1, y2 - y1)
            }
            None => dirty,
        });
    }

    /// Flush all coalesced stylus segments from the current input batch in a single fast A2 ioctl.
    pub fn flush_pending_pen(&mut self, display: &mut Display) {
        if let Some(dirty) = self.pending_pen_dirty.take() {
            display.flush(dirty, Waveform::A2);
        }
    }


    /// Persist dirty stroke drafts only after 1.2s of pen idle (zero flash I/O stutter while writing!).
    pub fn flush_idle_drafts(&mut self) {
        if let Some(ts) = self.drafts_dirty_at {
            if ts.elapsed().as_millis() >= 1200 {
                self.flush_all_drafts();
            }
        }
    }


    pub fn flush_all_drafts(&mut self) {
        self.art_store(true);
        if self.drafts_dirty_at.take().is_some() {
            self.sync_current_paper_page();
            self.store.save_paper_pages(&mut self.paper_pages);
            self.store.save_paper_replies(&self.paper_replies);
            self.store.save_strokes("paper", &self.paper_strokes);
            self.store.save_strokes("builder", &self.builder_strokes);
        }
    }


    fn on_pen_up(&mut self, display: &mut Display) {
        self.flush_pending_pen(display);
        if self.screen == Screen::Builder {
            if let Some((x0, y0)) = self.builder_shape_anchor.take() {
                let (x1, y1) = self.builder_shape_end.take().unwrap_or((x0, y0));
                if let Some(shape) = build_shape_stroke(self.builder_tool, x0, y0, x1, y1) {
                    self.builder_strokes.push(shape);
                    self.drafts_dirty_at = Some(Instant::now());
                }
                self.render(display, Waveform::Du);
                return;
            }
        }
        let committed = match self.screen {
            Screen::Paper => self.active_paper_stroke.take().map(|s| {
                self.paper_strokes.push(s);
            }),
            Screen::Reader => self.active_reader_stroke.take().map(|s| {
                self.reader_strokes.push(s);
            }),
            Screen::Newspaper => self.active_news_stroke.take().map(|s| {
                self.news_strokes.push(s);
            }),
            Screen::Builder => self.active_builder_stroke.take().map(|s| {
                self.builder_strokes.push(s);
            }),
            Screen::Sheets => self.active_sheet_stroke.take().map(|s| {
                self.sheet_strokes.push(s);
            }),
            _ => None,
        };
        if committed.is_some() {
            self.drafts_dirty_at = Some(Instant::now());
            self.refresh_canvas_header_only(display);
        }
    }


    /// Rewrites the title on the grey strip after a pen stroke, so its ink count stays true.
    /// Draws exactly what a full render would, without touching the keys beside it.
    fn refresh_canvas_header_only(&self, display: &mut Display) {
        let w = display.width();
        let on_desk = self.screen == Screen::Builder && self.desk_item.is_some() && !self.desk_more;
        let (left, right) = match self.screen {
            // Paper carries a second key beside the right one.
            Screen::Paper => (STRIP_TEXT_LEFT, w - 518),
            Screen::Builder if on_desk => self.review_strip_span(w),
            Screen::Builder => (STRIP_TEXT_LEFT, w - 280),
            // The other pen screens do not count ink in their title: nothing to rewrite.
            _ => return,
        };
        let patch = Rect::new(left - 8, 8, right - left + 16, 114);
        display.canvas.fill_rect(patch, PANEL);
        if on_desk {
            self.draw_review_strip_text(&mut display.canvas, w);
        } else {
            let (title, sub) = match self.screen {
                Screen::Paper => self.paper_strip_text(),
                _ => self.builder_strip_text(),
            };
            self.draw_strip_text(&mut display.canvas, left, right, &title, &sub);
        }
        // Du is black and white only and would bleach the grey strip.
        display.flush(patch, Waveform::Gl16);
    }

    fn erase_at(&mut self, cx: i32, cy: i32, display: &mut Display) {
        let r2 = 36 * 36;
        let (changed, kind) = match self.screen {
            Screen::Paper => {
                let before = self.paper_strokes.len();
                self.paper_strokes.retain(|s| !stroke_hits_point(s, cx, cy, r2));
                (self.paper_strokes.len() != before, "paper")
            }
            Screen::Reader => {
                let before = self.reader_strokes.len();
                self.reader_strokes.retain(|s| !stroke_hits_point(s, cx, cy, r2));
                (self.reader_strokes.len() != before, "reader")
            }
            Screen::Builder => {
                let before_s = self.builder_strokes.len();
                let before_l = self.builder_labels.len();
                self.builder_strokes.retain(|s| !stroke_hits_point(s, cx, cy, r2));
                self.builder_labels.retain(|l| {
                    let dx = cx - l.x;
                    let dy = cy - l.y;
                    !(dx >= -24 && dx <= 280 && dy.abs() <= 42)
                });
                (self.builder_strokes.len() != before_s || self.builder_labels.len() != before_l, "builder")
            }
            _ => return,
        };
        if changed {
            match kind {
                "paper" => {
                    self.paper_sent_count = self.paper_sent_count.min(self.paper_strokes.len());
                    self.sync_current_paper_page();
                    self.store.save_paper_pages(&mut self.paper_pages);
                }
                "reader" => {}
                _ => self.store.save_strokes("builder", &self.builder_strokes),
            }
            self.render(display, Waveform::Gl16);
        }
    }


    fn handle_tap(&mut self, x: i32, y: i32, display: &mut Display) {
        if !self.quick_shade_open && !self.host_dropdown_open && matches!(self.screen, Screen::GamesHub | Screen::GamePlay) {
            self.handle_game_tap(x, y, None, display);
            return;
        }
        // 320ms hardware tap debounce prevents accidental double-fires & duplicate sends!
        if let Some(prev) = self.last_tap_at {
            if prev.elapsed().as_millis() < 320 {
                return;
            }
        }
        self.last_tap_at = Some(Instant::now());

        // Tapping directly on the black bottom toast box dismisses it immediately
        if self.toast.is_some() && self.keyboard.is_none() && !self.host_dropdown_open {
            let tr = Self::toast_box_rect(display.width(), display.height());
            if tr.contains(x, y) {
                self.toast = None;
                self.render(display, Waveform::Du);
                return;
            }
        }

        let hit = self.buttons.iter().find(|b| b.rect.contains(x, y)).map(|b| b.action.clone());
        let Some(action) = hit else {
            if self.screen == Screen::Story && self.keyboard.is_none() && !self.quick_shade_open && !self.host_dropdown_open {
                self.story_tap(x, y, display);
                return;
            }
            if self.quick_shade_open {
                self.quick_shade_open = false;
                self.render(display, Waveform::Gl16);
                return;
            }
            // On full-bleed Manga Reader: left/right 30% tap zones turn pages, center 40% toggles HUD!
            if self.screen == Screen::MangaPage {
                let w = display.width();
                if x < (w * 30) / 100 {
                    self.turn_manga_page(self.manga_rtl, display);
                } else if x > (w * 70) / 100 {
                    self.turn_manga_page(!self.manga_rtl, display);
                } else {
                    self.manga_hud_open = !self.manga_hud_open;
                    self.render(display, Waveform::Gl16);
                }
                return;
            }
            // In Remote Desktop, tapping anywhere inside the rendered PC screen clicks at that exact position!
            if self.screen == Screen::RemoteDesktop && self.desktop_fit_rect.contains(x, y) {
                let fit = self.desktop_fit_rect;
                let rx = ((x - fit.x) as f32 / fit.w.max(1) as f32).clamp(0.0, 1.0);
                let ry = ((y - fit.y) as f32 / fit.h.max(1) as f32).clamp(0.0, 1.0);
                let (nx, ny) = match self.desktop_rotation {
                    DesktopRotation::Portrait => (rx, ry),
                    DesktopRotation::LandscapeCw => (ry, (1.0 - rx).clamp(0.0, 1.0)),
                    DesktopRotation::LandscapeCcw => ((1.0 - ry).clamp(0.0, 1.0), rx),
                };
                let act = self.desktop_click_mode.api_action();
                self.send_desktop_input(act, Some(nx), Some(ny), None, None, display);
                return;
            }
            // In Builder with +Label tool active, finger tapping anywhere on canvas places a printed label!
            if self.screen == Screen::Builder
                && self.builder_tool == BuilderTool::Label
                && !self.builder_prompt_pad_open
                && self.canvas_rect.contains(x, y)
            {
                let (wx, wy) = self.builder_view.screen_to_world(self.canvas_rect, x, y);
                self.builder_label_pos = Some((wx, wy));
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Place Wireframe Label",
                        "e.g. HEADER, WEATHER, STOCKS, TASKS, FOOTER…",
                        "Place Label",
                        "",
                    ),
                    KeyboardTarget::BuilderLabel,
                ));
                self.render(display, Waveform::Du);
            }
            return;
        };

        match action {
            BtnAction::GoHome => {
                self.quick_shade_open = false;
                self.screen = Screen::Home;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::OpenNewPaper => {
                self.screen = Screen::Paper;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::OpenReader => self.open_reader(display),
            BtnAction::OpenManga => self.open_manga(display),
            BtnAction::OpenNewspaper => self.open_newspaper(display),
            BtnAction::OpenFleetOps => self.open_fleet_ops(display),
            BtnAction::Discuss(item, list) => self.discuss(item, list, display),
            BtnAction::OpenReview(id) => self.open_review(&id, display),
            BtnAction::OpenDesk => self.open_desk(display),
            BtnAction::DeskRefresh => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap ON · The desk shows the last saved list.");
                } else {
                    self.kick_desk_refresh(true);
                    self.set_toast("Checking the desk…");
                }
                self.render(display, Waveform::Du);
            }
            BtnAction::DeskDismiss(id) => self.desk_dismiss(&id, display),
            BtnAction::DeskApprove => self.desk_approve(display),
            BtnAction::DeskVersion(n) => {
                if let Some(id) = self.desk_item.as_ref().map(|i| i.id.clone()) {
                    self.open_review_version(&id, Some(n), display);
                }
            }
            BtnAction::DeskNext => self.desk_next(display),
            BtnAction::DeskToggleMore => {
                self.desk_more = !self.desk_more;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::ToggleFollowAgent => {
                self.cfg.follow_agent = !self.cfg.follow_agent;
                self.save_cfg();
                self.render(display, Waveform::Du);
            }
            BtnAction::RefreshToday => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap ON · Today shows the last saved page.");
                } else {
                    self.force_today_refresh();
                    self.set_toast("Checking for a newer Today page…");
                }
                self.render(display, Waveform::Du);
            }
            BtnAction::OpenGames => {
                self.screen = Screen::GamesHub;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::OpenCurrentPage => {
                self.screen = Screen::Builder;
                self.render(display, Waveform::Gl16);
                if !self.cfg.air_gap {
                    self.refresh_builder_page(display);
                } else if self.live_image.is_some() {
                    self.set_toast("Air-Gapped · Showing cached Builder page");
                    self.render(display, Waveform::Du);
                }
            }
            BtnAction::OpenSheets => self.open_sheets(display),
            BtnAction::OpenArtStudio => self.show_art(display),
            BtnAction::OpenChatHistory => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap Mode is active (chat history is on bridge).");
                    self.render(display, Waveform::Du);
                    return;
                }
                self.draw_busy_banner(display, "Loading chat history…");
                match self.bridge.list_sessions(&self.cfg) {
                    Ok(list) => self.sessions = list,
                    Err(e) => self.set_toast(e),
                }
                self.screen = Screen::ChatList;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::OpenXFeed => {
                self.screen = Screen::XFeed;
                self.load_feed();
                self.render(display, Waveform::Gl16);
            }
            BtnAction::OpenRemoteDesktop => {
                self.open_remote_desktop(display);
            }
            BtnAction::DesktopRefresh => {
                self.refresh_remote_desktop(display, false);
            }
            BtnAction::DesktopRotate => {
                self.desktop_rotation = self.desktop_rotation.next();
                self.set_toast(format!("Desktop: {}", self.desktop_rotation.label()));
                self.refresh_remote_desktop(display, false);
            }
            BtnAction::ArtSetHome => self.art_set_home(display),
            BtnAction::CloseQuickShade => {
                self.quick_shade_open = false;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::QuickShadeLightDelta(delta) => {
                adjust_frontlight(delta);
                self.render(display, Waveform::Du);
            }
            BtnAction::QuickShadeLightMax => {
                write_frontlight(2047, 2047);
                self.render(display, Waveform::Du);
            }
            BtnAction::QuickShadeToggleWifi => {
                let currently_on = read_wifi_radio().unwrap_or(true);
                set_wifi_radio(!currently_on);
                self.render(display, Waveform::Du);
            }
            BtnAction::QuickShadeToggleAirGap => {
                self.cfg.air_gap = !self.cfg.air_gap;
                self.outbox.hurry(std::time::Duration::ZERO);
                self.pages.hurry();
                if self.cfg.air_gap {
                    set_wifi_radio(false);
                    self.bridge_status = "Air-Gapped".to_string();
                } else {
                    set_wifi_radio(true);
                    self.bridge_status = "Online".to_string();
                }
                self.save_cfg();
                self.render(display, Waveform::Du);
            }
            BtnAction::DesktopNextHost => {
                if self.desktop_hosts.len() > 1 {
                    self.desktop_host_idx = (self.desktop_host_idx + 1) % self.desktop_hosts.len();
                    let lbl = self.active_desktop_host_label();
                    self.set_toast(format!("Switching PC -> {lbl}"));
                    self.refresh_remote_desktop(display, false);
                } else {
                    self.open_remote_desktop(display);
                }
            }
            BtnAction::DesktopCycleClickMode => {
                self.desktop_click_mode = self.desktop_click_mode.next();
                self.set_toast(format!("Tap mode: {}", self.desktop_click_mode.label()));
                self.render(display, Waveform::Du);
            }
            BtnAction::DesktopScrollUp => {
                self.send_desktop_input("scroll_up", None, None, None, None, display);
            }
            BtnAction::DesktopScrollDown => {
                self.send_desktop_input("scroll_down", None, None, None, None, display);
            }
            BtnAction::DesktopOpenKeyboard => {
                let lbl = self.active_desktop_host_label();
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        &format!("Type on {lbl}"),
                        "Enter text to type on the remote PC…",
                        "Type",
                        "",
                    ),
                    KeyboardTarget::DesktopType,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::DesktopToggleKeys => {
                self.desktop_keys_open = !self.desktop_keys_open;
                self.render(display, Waveform::Du);
            }
            BtnAction::DesktopToggleAuto => {
                self.desktop_live_auto = !self.desktop_live_auto;
                self.desktop_last_refresh = Instant::now();
                self.set_toast(if self.desktop_live_auto {
                    "Auto-refresh ON (2.5s)"
                } else {
                    "Auto-refresh OFF (tap Refresh or click)"
                });
                self.render(display, Waveform::Du);
            }
            BtnAction::DesktopKey(k) => {
                self.send_desktop_input("key", None, None, None, Some(&k), display);
            }
            BtnAction::FeedRefresh => {
                self.feed_loaded = false;
                self.feed_scroll = 0;
                if self.cfg.air_gap {
                    self.load_feed();
                    self.set_toast("Air-Gap ON · showing local feed");
                } else {
                    self.draw_busy_banner(display, "Refreshing X feed…");
                    match self.bridge.xfeed_refresh(&self.cfg) {
                        Ok(resp) => {
                            if !resp.posts.is_empty() {
                                self.feed_posts = resp
                                    .posts
                                    .into_iter()
                                    .map(|p| FeedPost { handle: p.handle, text: p.text })
                                    .collect();
                                self.feed_auth = resp.auth.clone();
                                self.feed_loaded = true;
                                self.set_toast(format!("X Feed refreshed · {} posts", self.feed_posts.len()));
                            } else {
                                self.load_feed();
                                self.set_toast("X Feed is empty");
                            }
                        }
                        Err(e) => {
                            self.load_feed();
                            self.set_toast(format!("Refresh failed: {e}"));
                        }
                    }
                }
                self.render(display, Waveform::Gl16);
            }
            BtnAction::FeedScrollUp => {
                self.feed_scroll = (self.feed_scroll - 340).max(0);
                self.render(display, Waveform::Gl16);
            }
            BtnAction::FeedScrollDown => {
                self.feed_scroll += 340;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::OpenSettings => {
                self.quick_shade_open = false;
                self.screen = Screen::Settings;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::OpenMorningBrief => {
                self.screen = Screen::Newspaper;
                self.news_view.reset();
                self.render(display, Waveform::Gl16);
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap ON · Showing cached Executive Daily Agenda.");
                    self.render(display, Waveform::Du);
                } else {
                    self.draw_busy_banner(
                        display,
                        &format!("Compiling Executive Daily Agenda via {}…", self.cfg.active_host_label()),
                    );
                    match self.bridge.newspaper_morning_brief(&self.cfg) {
                        Ok(st) => {
                            self.news_topics = st.topics;
                            self.news_edition = st.edition;
                            self.news_strokes.clear();
                            self.draw_busy_banner(display, "Rendering Executive Daily Agenda…");
                            let crect = self.canvas_rect;
                            if let Ok(png) = self.bridge.newspaper_render_png(&self.cfg, crect.w, crect.h) {
                                if let Ok(img) = Canvas::decode_image(&png) {
                                    let title = self
                                        .news_edition
                                        .as_ref()
                                        .map(|e| e.title.as_str())
                                        .unwrap_or("Executive Daily Agenda");
                                    self.store.save_cached_newspaper(title, Some(&png));
                                    self.news_image = Some(img);
                                }
                            }
                            self.status_log.clear();
                            self.set_toast("Executive Daily Agenda ready · Check off tasks with pen.");
                        }
                        Err(e) => {
                            self.status_log.clear();
                            self.set_toast(format!("Daily Agenda failed: {e}"));
                        }
                    }
                    self.render(display, Waveform::Gc16Full);
                }
            }
            // Fleet Host Dropdown
            BtnAction::OpenHostDropdown => {
                self.quick_shade_open = false;
                if !self.cfg.air_gap {
                    if let Ok(mut hosts) = self.bridge.fetch_fleet_hosts(&self.cfg) {
                        if !hosts.is_empty() {
                            if !self.cfg.onyx_bridge_url.trim().is_empty()
                                && !hosts.iter().any(|h| h.id.eq_ignore_ascii_case("modesty"))
                            {
                                hosts.insert(
                                    hosts.len().min(1),
                                    FleetHostMeta {
                                        id: "modesty".into(),
                                        label: "Modesty".into(),
                                        machine: "Modesty · Barbatos".into(),
                                        is_local: false,
                                        reachable: None,
                                    },
                                );
                            }
                            self.fleet_hosts = hosts;
                        }
                    }
                }
                self.host_dropdown_open = true;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::CloseHostDropdown => {
                self.host_dropdown_open = false;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SelectHost(id, label) => {
                self.host_dropdown_open = false;
                self.cfg.active_host = id;
                self.cfg.active_host_label = label;
                self.bridge.reset();
                self.save_cfg();
                self.draw_busy_banner(
                    display,
                    &format!("Switching to {}…", self.cfg.active_host_label()),
                );
                self.probe_bridge_status();
                self.set_toast(format!(
                    "Active Hermes host: {} ({})",
                    self.cfg.active_host_label(),
                    self.bridge_status
                ));
                self.render(display, Waveform::Gl16);
            }
            // Paper actions (multi-page: each page owns its own Hermes conversation session!)
            BtnAction::PaperNew => {
                if let Some(job) = self.pending_paper_job.take() {
                    job.cancel.store(true, Ordering::Relaxed);
                    self.status_log.clear();
                }
                self.start_new_paper(display);
            }
            BtnAction::PaperPrevPage => self.paper_prev_page(display),
            BtnAction::PaperNextPage => self.paper_next_page(display),
            BtnAction::PaperUndo => {
                if self.paper_strokes.pop().is_some() {
                    self.paper_sent_count = self.paper_sent_count.min(self.paper_strokes.len());
                    self.sync_current_paper_page();
                    self.store.save_paper_pages(&mut self.paper_pages);
                    self.render(display, Waveform::Gl16);
                }
            }
            BtnAction::PaperClear => {
                if let Some(job) = self.pending_paper_job.take() {
                    job.cancel.store(true, Ordering::Relaxed);
                    self.status_log.clear();
                }
                self.paper_strokes.clear();
                self.paper_sent_count = 0;
                self.paper_replies.clear();
                self.paper_attachments.clear();
                self.sync_current_paper_page();
                self.store.save_paper_pages(&mut self.paper_pages);
                self.render(display, Waveform::Gl16);
            }
            BtnAction::PaperOpenFiles => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap Mode is ON — host files unavailable.");
                    self.render(display, Waveform::Du);
                    return;
                }
                self.draw_busy_banner(
                    display,
                    &format!("Listing PDFs, images & docs on {}…", self.cfg.active_host_label()),
                );
                match self.bridge.paper_list_files(&self.cfg, &self.paper_file_query) {
                    Ok(files) => {
                        self.paper_files = files;
                        self.screen = Screen::PaperFiles;
                    }
                    Err(e) => self.set_toast(format!("Could not list host files: {e}")),
                }
                self.render(display, Waveform::Gl16);
            }
            BtnAction::PaperSearchFiles => {
                let cur = self.paper_file_query.clone();
                self.keyboard = Some((
                    OnScreenKeyboard::new("Filter Host Files", "Type part of a filename (blank = all)…", "Search", &cur),
                    KeyboardTarget::PaperFileSearch,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::PaperAttachFilePath(path) => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap Mode is ON — cannot attach remote file.");
                    self.render(display, Waveform::Du);
                    return;
                }
                self.draw_busy_banner(display, "Rendering document preview for Paper…");
                match self.bridge.paper_attach_file(&self.cfg, &path) {
                    Ok(meta) => {
                        match self.bridge.paper_attachment_render_png(&self.cfg, &meta.id, meta.page.max(1), 1400) {
                            Ok(png_bytes) => {
                                let crect = self.canvas_rect;
                                let desired_y = self.paper_content_bottom_world_y(crect) + 84;
                                let host_label = self.cfg.active_host_label();
                                if let Some(att) = self.build_paper_attachment_from_png(
                                    &meta,
                                    &png_bytes,
                                    desired_y,
                                    &host_label,
                                    crect,
                                ) {
                                    let att_top = att.start_y;
                                    let att_bot = att.start_y + att.world_h;
                                    let title = att.title.clone();
                                    self.paper_attachments.push(att);
                                    self.sync_current_paper_page();
                                    self.store.save_paper_pages(&mut self.paper_pages);
                                    let vis_h_world = crect.h as f32 / self.paper_view.zoom;
                                    let vis_bottom = self.paper_view.pan_y + vis_h_world - 130.0;
                                    if att_bot as f32 > vis_bottom {
                                        self.paper_view.pan_y = (att_top as f32 - 60.0).clamp(0.0, 9000.0);
                                    }
                                    self.screen = Screen::Paper;
                                    self.set_toast(format!("Dropped {title} onto Paper — write on top & tap Send."));
                                } else {
                                    self.set_toast("Failed to decode preview PNG.");
                                }
                            }
                            Err(e) => self.set_toast(format!("Preview download failed: {e}")),
                        }
                    }
                    Err(e) => self.set_toast(format!("Attach failed: {e}")),
                }
                self.render(display, Waveform::Gl16);
            }
            BtnAction::PaperBackFromFiles => {
                self.screen = Screen::Paper;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::PaperAttachmentPrevPage(idx) => {
                self.flip_paper_attachment_page(idx, -1, display);
            }
            BtnAction::PaperAttachmentNextPage(idx) => {
                self.flip_paper_attachment_page(idx, 1, display);
            }
            BtnAction::PaperAttachmentRemove(idx) => {
                if idx < self.paper_attachments.len() {
                    let removed = self.paper_attachments.remove(idx);
                    self.sync_current_paper_page();
                    self.store.save_paper_pages(&mut self.paper_pages);
                    self.set_toast(format!("Removed {}", removed.title));
                    self.render(display, Waveform::Gl16);
                }
            }
            BtnAction::PaperChat => {
                let id = self.active_paper_session_id();
                if id.is_empty() {
                    self.handle_action_open_chat_list(display);
                } else {
                    self.open_session(&id, display);
                }
            }
            BtnAction::PaperType => {
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Message Hermes",
                        "Write a note or ask Hermes a question…",
                        "Send to Hermes",
                        "",
                    ),
                    KeyboardTarget::PaperType,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::PaperActions => self.send_paper_ink(Some("meeting-actions"), display),
            BtnAction::PaperSend => self.send_paper_ink(None, display),
            BtnAction::PaperCancel => {
                if let Some(job) = self.pending_paper_job.take() {
                    job.cancel.store(true, Ordering::Relaxed);
                    self.status_log.clear();
                    let same_page = self.paper_page_idx == job.page_idx;
                    let mut kept_partial = false;
                    if same_page {
                        // Commit any buffered partial tail so the user doesn't lose the final words
                        if job.stream_raw.len() > job.committed_len {
                            if let Some(r) = self.paper_replies.get_mut(job.reply_idx) {
                                r.text.push_str(&job.stream_raw[job.committed_len..]);
                            }
                        }
                        if let Some(r) = self.paper_replies.get_mut(job.reply_idx) {
                            if r.text.trim().is_empty() {
                                self.paper_replies.remove(job.reply_idx);
                            } else {
                                r.elapsed_ms = job.started.elapsed().as_millis().min(u32::MAX as u128) as u32;
                                kept_partial = true;
                                if job.from_ink {
                                    self.paper_sent_count = self.paper_sent_count.max(job.stroke_watermark);
                                }
                            }
                        }
                        self.sync_current_paper_page();
                        self.drafts_dirty_at = Some(Instant::now());
                    }
                    self.set_toast(if kept_partial {
                        "Stopped · Partial reply kept on Paper."
                    } else {
                        "Cancelled."
                    });
                    self.render(display, Waveform::Gl16);
                }
            }
            BtnAction::PaperJumpBottom => {
                let crect = self.canvas_rect;
                let bottom_wy = self.paper_content_bottom_world_y(crect);
                let vis_h_world = (crect.h as f32 / self.paper_view.zoom).max(200.0);
                let write_margin = 300.0 / self.paper_view.zoom;
                let target_pan = (bottom_wy as f32 - (vis_h_world - write_margin)).clamp(0.0, 40000.0);
                self.paper_view.pan_y = target_pan;
                if let Some(ref mut job) = self.pending_paper_job {
                    job.user_panned = false;
                }
                self.render(display, Waveform::Gl16);
            }
            BtnAction::PaperReplyExpand => {
                if !self.paper_replies.is_empty() {
                    let stitched = self
                        .paper_replies
                        .iter()
                        .map(|r| r.text.clone())
                        .collect::<Vec<_>>()
                        .join("\n\n────────────────────────\n\n");
                    self.viewer_title = format!("Hermes ({})", self.cfg.active_host_label());
                    self.viewer_text = stitched;
                    self.viewer_scroll = 0;
                    self.viewer_session_id = self.cfg.active_notebook_session().to_string();
                    self.reply_page_updated = false;
                    self.screen = Screen::Reply;
                    self.render(display, Waveform::Gl16);
                }
            }
            // Curated Newspaper actions
            BtnAction::NewsRefresh => self.refresh_newspaper(display),
            BtnAction::NewsTopics => {
                let cur = self.news_topics.join(", ");
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Curated Newspaper Beats",
                        "Comma-separated topics (e.g. AI, CPA Tax, Markets)…",
                        "Save Topics",
                        &cur,
                    ),
                    KeyboardTarget::NewspaperTopics,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::NewsUndo => {
                if self.news_strokes.pop().is_some() {
                    self.render(display, Waveform::Gl16);
                }
            }
            BtnAction::NewsClear => {
                self.news_strokes.clear();
                self.render(display, Waveform::Gl16);
            }
            BtnAction::NewsPrompt => {
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Edit Newspaper with Hermes",
                        "e.g. 'Expand the top AI story' or 'Add a tax section'…",
                        "Update Paper",
                        "",
                    ),
                    KeyboardTarget::NewspaperPrompt,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::NewsApply => self.submit_newspaper_edit("", display),
            // Dedicated Multi-Format Builder actions (Build & Deployed Artifacts)
            BtnAction::BuilderNewPage => {
                self.desk_item = None;
                self.desk_more = false;
                self.new_builder_page(display)
            }
            BtnAction::BuilderSelectTool(tool) => {
                self.builder_tool = tool;
                self.builder_shape_anchor = None;
                self.builder_shape_end = None;
                let tip = match tool {
                    BuilderTool::Pen => "Pen · Freehand draw or write",
                    BuilderTool::Box => "Box · Drag corner-to-corner for crisp rectangles",
                    BuilderTool::Split2 => "2-Col · Drag to draw a 2-column card layout",
                    BuilderTool::Line => "Line · Drag for straight dividers (auto-snaps H/V)",
                    BuilderTool::Circle => "Circle · Drag for crisp badges, charts & icons",
                    BuilderTool::Label => "+ Label · Tap anywhere on canvas to drop printed text",
                    BuilderTool::Erase => "Erase · Drag pen over any shape or label to delete",
                };
                self.set_toast(tip);
                self.render(display, Waveform::Du);
            }
            BtnAction::BuilderUndo => {
                if self.builder_strokes.pop().is_some() {
                    self.store.save_strokes("builder", &self.builder_strokes);
                    self.render(display, Waveform::Gl16);
                } else if self.builder_labels.pop().is_some() {
                    self.render(display, Waveform::Gl16);
                }
            }
            BtnAction::BuilderClear => {
                self.builder_strokes.clear();
                self.builder_labels.clear();
                self.store.save_strokes("builder", &self.builder_strokes);
                self.render(display, Waveform::Gl16);
            }
            BtnAction::BuilderOpenCode => self.open_builder_code(display),
            BtnAction::BuilderDeployCurrent => self.deploy_builder_current(display),
            BtnAction::BuilderPrompt => {
                // Pen-first: open the slide-up Handwritten Prompt Pad (with 1-tap Type (KB) fallback inside!)
                self.builder_prompt_pad_open = true;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::BuilderPromptKeyboard => {
                self.builder_prompt_pad_open = false;
                let (title, placeholder, submit) = if self.live_image.is_some() {
                    (
                        "Edit Artifact with Hermes",
                        "Describe layout, style, or content changes…",
                        "Apply Edits",
                    )
                } else {
                    (
                        "Build HTML / Document Artifact",
                        "Describe the HTML app, brief, or page Hermes should build…",
                        "Build Now",
                    )
                };
                self.keyboard = Some((
                    OnScreenKeyboard::new(title, placeholder, submit, ""),
                    KeyboardTarget::BuilderPrompt,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::BuilderPromptUndo => {
                if self.builder_prompt_strokes.pop().is_some() {
                    self.render(display, Waveform::Gl16);
                }
            }
            BtnAction::BuilderPromptClear => {
                self.builder_prompt_strokes.clear();
                self.render(display, Waveform::Gl16);
            }
            BtnAction::BuilderPromptCancel => {
                self.builder_prompt_pad_open = false;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::BuilderPromptSend => {
                if self.builder_prompt_strokes.is_empty() {
                    self.set_toast("Write a prompt with your pen first, or tap Type (KB).");
                    self.render(display, Waveform::Du);
                    return;
                }
                match export_cropped_strokes_png(&self.builder_prompt_strokes) {
                    Ok(bytes) => {
                        self.builder_prompt_pad_open = false;
                        self.builder_prompt_strokes.clear();
                        self.render(display, Waveform::Gl16);
                        self.submit_builder_request(
                            Some("Read my handwritten prompt instructions in the attached image and build or update the Builder HTML page with high-craft editorial e-ink design and live looked-up data."),
                            Some(&bytes),
                            false,
                            display,
                        );
                    }
                    Err(e) => {
                        self.set_toast(format!("Prompt export failed: {e}"));
                        self.render(display, Waveform::Du);
                    }
                }
            }
            BtnAction::BuilderApply => self.send_builder_ink(display),
            BtnAction::BuilderOpenPages => self.open_builder_pages(display),
            BtnAction::BuilderTabBuild => {
                self.builder_show_deployed = false;
                self.render(display, Waveform::Du);
            }
            BtnAction::BuilderTabDeployed => {
                self.builder_show_deployed = true;
                self.render(display, Waveform::Du);
            }
            BtnAction::BuilderSaveCurrent => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap Mode ON · Artifact is cached locally.");
                    self.render(display, Waveform::Du);
                    return;
                }
                let default_name = self.live_title.clone();
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Save Build Artifact As",
                        "Artifact name (e.g. Client Tax Dashboard)…",
                        "Save Artifact",
                        &default_name,
                    ),
                    KeyboardTarget::BuilderSaveName,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::BuilderSelectPage(id) => {
                self.desk_item = None;
                self.desk_more = false;
                self.select_builder_page(&id, display)
            }
            BtnAction::BuilderDeletePage(id) => self.delete_builder_page(&id, display),
            BtnAction::BuilderForkDeployed(slug) => self.fork_deployed_artifact(&slug, display),
            BtnAction::BuilderUnpublishDeployed(slug) => self.unpublish_deployed_artifact(&slug, display),
            BtnAction::BuilderBackToCanvas => {
                self.screen = Screen::Builder;
                self.render(display, Waveform::Gc16Full);
            }
            BtnAction::CodeScrollUp => {
                self.code_scroll = self.code_scroll.saturating_sub(20);
                self.render(display, Waveform::Gl16);
            }
            BtnAction::CodeScrollDown => {
                self.code_scroll += 20;
                self.render(display, Waveform::Gl16);
            }
            // Dedicated Excel / Sheets actions
            BtnAction::SheetNew => {
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "New Excel Workbook",
                        "Workbook title (e.g. Q4 Tax Model)…",
                        "Create Book",
                        "",
                    ),
                    KeyboardTarget::SheetNewTitle,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::SheetOpenFiles => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap ON · Connect to browse Excel files.");
                    self.render(display, Waveform::Du);
                    return;
                }
                self.sheet_numpad_open = false;
                self.draw_busy_banner(display, "Scanning workstation for .xlsx / .csv files…");
                match self.bridge.sheets_list_files(&self.cfg, &self.sheet_file_query) {
                    Ok(files) => {
                        self.sheet_files = files;
                        self.screen = Screen::SheetFiles;
                    }
                    Err(e) => self.set_toast(format!("File scan failed: {e}")),
                }
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SheetSearchFiles => {
                let cur = self.sheet_file_query.clone();
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Search Excel Files",
                        "Filename or folder keyword (empty = show all)…",
                        "Search",
                        &cur,
                    ),
                    KeyboardTarget::SheetFileSearch,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::SheetOpenFilePath(file_path) => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap ON · Connect to open workbook.");
                    self.render(display, Waveform::Du);
                    return;
                }
                self.draw_busy_banner(display, "Loading Excel workbook & citations…");
                match self.bridge.sheets_open_file(&self.cfg, &file_path) {
                    Ok(resp) => {
                        if let Some(wb) = resp.workbook {
                            let title = wb.title.clone();
                            let tabs = wb.sheets.len();
                            self.workbook = Some(wb);
                            self.set_toast(format!("Opened {title} ({tabs} tab(s))"));
                        }
                        self.sheets_list = resp.workbooks;
                        self.sheet_selected_cell = "A1".to_string();
                        self.sheet_row_offset = 0;
                        self.sheet_col_offset = 0;
                        self.sheet_strokes.clear();
                        self.sheet_numpad_open = false;
                        self.screen = Screen::Sheets;
                    }
                    Err(e) => self.set_toast(format!("Open failed: {e}")),
                }
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SheetBackToGrid => {
                self.screen = Screen::Sheets;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SheetSelectTab(tab_idx) => {
                if let Some(ref mut wb) = self.workbook {
                    wb.active_sheet = tab_idx.min(wb.sheets.len().saturating_sub(1));
                }
                let id = self.workbook.as_ref().map(|w| w.id.clone()).unwrap_or_default();
                if !self.cfg.air_gap && !id.is_empty() {
                    if let Ok(resp) = self.bridge.sheets_select_sheet(&self.cfg, &id, tab_idx) {
                        if let Some(wb) = resp.workbook {
                            self.workbook = Some(wb);
                        }
                    }
                }
                self.sheet_row_offset = 0;
                self.sheet_col_offset = 0;
                self.sheet_selected_cell = "A1".to_string();
                self.sheet_strokes.clear();
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SheetSelectCell(cell_ref) => {
                self.sheet_selected_cell = cell_ref;
                self.render(display, Waveform::Du);
            }
            BtnAction::SheetEditCell => {
                self.sheet_numpad_buf = self.current_sheet_cell_raw();
                self.sheet_numpad_open = true;
                self.render(display, Waveform::Du);
            }
            BtnAction::SheetNumpadKey(k) => {
                self.sheet_numpad_buf.push_str(&k);
                self.render(display, Waveform::Du);
            }
            BtnAction::SheetNumpadBackspace => {
                self.sheet_numpad_buf.pop();
                self.render(display, Waveform::Du);
            }
            BtnAction::SheetNumpadClear => {
                self.sheet_numpad_buf.clear();
                self.render(display, Waveform::Du);
            }
            BtnAction::SheetNumpadQwerty => {
                self.sheet_numpad_open = false;
                let cur = self.sheet_numpad_buf.clone();
                let title = format!("Edit Cell {} (Text / Formula)", self.sheet_selected_cell);
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        &title,
                        "Enter label, value, or formula (e.g. =SUM(B2:B10))…",
                        "Save Cell",
                        &cur,
                    ),
                    KeyboardTarget::SheetEditCell,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::SheetNumpadCancel => {
                self.sheet_numpad_open = false;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SheetNumpadSave => {
                self.sheet_numpad_open = false;
                let id = self.workbook.as_ref().map(|w| w.id.clone()).unwrap_or_default();
                let active_sh = self.workbook.as_ref().map(|w| w.active_sheet).unwrap_or(0);
                let cell = self.sheet_selected_cell.clone();
                let val = self.sheet_numpad_buf.trim().to_string();
                if !self.cfg.air_gap && !id.is_empty() {
                    self.draw_busy_banner(display, &format!("Saving {cell}…"));
                    match self.bridge.sheets_update_cell(&self.cfg, &id, active_sh, &cell, Some(&val), None) {
                        Ok(resp) => {
                            if let Some(wb) = resp.workbook {
                                self.workbook = Some(wb);
                            }
                            self.sheets_list = resp.workbooks;
                        }
                        Err(e) => self.set_toast(format!("Cell update failed: {e}")),
                    }
                }
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SheetEditCitation => {
                let cur = self.current_sheet_cell_citation();
                let title = format!("Citation for Cell {}", self.sheet_selected_cell);
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        &title,
                        "Source & note (e.g. IRS Rev Proc 2026-12 | Q4 rate)…",
                        "Save Citation",
                        &cur,
                    ),
                    KeyboardTarget::SheetEditCitation,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::SheetExportXlsx => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap ON · Connect to save .xlsx.");
                    self.render(display, Waveform::Du);
                    return;
                }
                let id = self.workbook.as_ref().map(|w| w.id.clone()).unwrap_or_default();
                self.draw_busy_banner(display, "Saving .xlsx with formulas & Excel citation comments…");
                match self.bridge.sheets_export_xlsx(&self.cfg, &id) {
                    Ok(p) => self.set_toast(format!("Saved .xlsx -> {p}")),
                    Err(e) => self.set_toast(format!("Save failed: {e}")),
                }
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SheetPrompt => {
                let title = format!("Ask Hermes about Sheet (Cell {})", self.sheet_selected_cell);
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        &title,
                        "e.g. 'Add Q4 forecast formula with IRS citation'…",
                        "Apply with AI",
                        "",
                    ),
                    KeyboardTarget::SheetPrompt,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::SheetSendInk => self.submit_sheets_ai("", display),
            BtnAction::SheetClearInk => {
                self.sheet_strokes.clear();
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SheetScrollUp => {
                self.sheet_row_offset = self.sheet_row_offset.saturating_sub(5);
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SheetScrollDown => {
                self.sheet_row_offset += 5;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SheetScrollLeft => {
                self.sheet_col_offset = self.sheet_col_offset.saturating_sub(2);
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SheetScrollRight => {
                self.sheet_col_offset = (self.sheet_col_offset + 2).min(20);
                self.render(display, Waveform::Gl16);
            }
            // Art actions
            BtnAction::Art(key) => self.art_key_pressed(key, display),
            BtnAction::Pages(key) => self.pages_key(key, display),
            BtnAction::Story(key) => self.story_key(key, display),
            BtnAction::Guess(key) => self.guess_key(key, display),
            // Reader (PDF / EPUB / MD / arXiv + Margin AI)
            BtnAction::ReaderOpenFiles => {
                self.screen = Screen::ReaderFiles;
                if !self.cfg.air_gap {
                    self.draw_busy_banner(display, "Scanning Reader library…");
                    match self.bridge.reader_list_files(&self.cfg, &self.reader_file_query) {
                        Ok(list) => self.reader_files = list,
                        Err(e) => self.set_toast(format!("Library scan failed: {e}")),
                    }
                }
                self.render(display, Waveform::Gl16);
            }
            BtnAction::ReaderSearchFiles => {
                let q = self.reader_file_query.clone();
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Search Reader Library",
                        "Filter PDFs, EPUBs, Markdown, DOCX by name…",
                        "Search",
                        &q,
                    ),
                    KeyboardTarget::ReaderSearch,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::ReaderFetchArxiv => {
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Fetch arXiv Paper",
                        "Enter arXiv ID (e.g. 2305.14314) or arxiv.org URL…",
                        "Fetch PDF",
                        "",
                    ),
                    KeyboardTarget::ReaderArxiv,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::ReaderOpenFilePath(path) => {
                self.open_reader_path(&path, display);
            }
            BtnAction::ReaderBackToPage => {
                self.screen = Screen::Reader;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::ReaderPrevPage => {
                if self.reader_page > 1 {
                    let target = self.reader_page - 1;
                    self.load_reader_page(target, display);
                }
            }
            BtnAction::ReaderNextPage => {
                let total = self.reader_doc.as_ref().map(|d| d.page_count.max(1)).unwrap_or(1);
                if self.reader_page < total {
                    let target = self.reader_page + 1;
                    self.load_reader_page(target, display);
                }
            }
            BtnAction::ReaderUndo => {
                self.reader_strokes.pop();
                self.render(display, Waveform::Gl16);
            }
            BtnAction::ReaderClear => {
                self.reader_strokes.clear();
                self.render(display, Waveform::Gl16);
            }
            BtnAction::ReaderAskInk => {
                self.submit_reader_ask("", display);
            }
            BtnAction::ReaderAskType => {
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Ask Margin AI",
                        "e.g. Explain this proof, summarize page, quiz me…",
                        "Ask Hermes",
                        "",
                    ),
                    KeyboardTarget::ReaderAsk,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::ReaderToggleDrawer => {
                self.reader_drawer_open = !self.reader_drawer_open;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::ReaderDrawerScrollUp => {
                self.reader_drawer_scroll = self.reader_drawer_scroll.saturating_sub(6);
                self.render(display, Waveform::Du);
            }
            BtnAction::ReaderDrawerScrollDown => {
                self.reader_drawer_scroll += 6;
                self.render(display, Waveform::Du);
            }
            // Fleet Ops Mission Control
            BtnAction::FleetRefresh => {
                self.refresh_fleet_ops(display);
            }
            BtnAction::FleetSelectNode(id, label) => {
                self.cfg.active_host = id;
                self.cfg.active_host_label = label.clone();
                self.bridge.reset();
                self.save_cfg();
                self.set_toast(format!("Switched active Hermes host to {label}."));
                self.render(display, Waveform::Gl16);
            }
            BtnAction::FleetDispatchNode(id) => {
                self.fleet_dispatch_target = id.clone();
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        &format!("Send Directive to {id}"),
                        "e.g. Check GPU status, summarize active jobs, run tests…",
                        "Dispatch",
                        "",
                    ),
                    KeyboardTarget::FleetDispatch,
                ));
                self.render(display, Waveform::Du);
            }
            // Manga Reader
            BtnAction::MangaRefresh => {
                self.refresh_manga_series(display);
            }
            BtnAction::MangaSearchBtn => {
                let q = self.manga_query.clone();
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Search Manga Series",
                        "e.g. Berserk, Vagabond, Hunter, Trigun…",
                        "Search",
                        &q,
                    ),
                    KeyboardTarget::MangaSearch,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::MangaToggleSort => {
                self.manga_sort_recent = !self.manga_sort_recent;
                self.manga_shelf_page = 0;
                self.refresh_manga_series(display);
            }
            BtnAction::MangaShelfPrev => {
                if self.manga_shelf_page > 0 {
                    self.manga_shelf_page -= 1;
                    self.ensure_visible_manga_covers(display);
                    self.render(display, Waveform::Gl16);
                }
            }
            BtnAction::MangaShelfNext => {
                let max_p = self.manga_series.len().max(1).div_ceil(6).saturating_sub(1);
                if self.manga_shelf_page < max_p {
                    self.manga_shelf_page += 1;
                    self.ensure_visible_manga_covers(display);
                    self.render(display, Waveform::Gl16);
                }
            }
            BtnAction::MangaOpenSeries(series_id) => {
                self.open_manga_series(&series_id, 1, display);
            }
            BtnAction::MangaContinueSeries(series_id, chapter_id, page) => {
                if let Some(s) = self.manga_series.iter().find(|x| x.id == series_id).cloned() {
                    self.manga_active_series = Some(s);
                }
                self.open_manga_chapter(&chapter_id, page, display);
            }
            BtnAction::MangaBackToSeries => {
                self.screen = Screen::MangaSeries;
                self.refresh_manga_series(display);
            }
            BtnAction::MangaBackToChapters => {
                if let Some(sid) = self.manga_active_series.as_ref().map(|s| s.id.clone()) {
                    let cur_p = self.manga_chapters_page.max(1);
                    self.open_manga_series(&sid, cur_p, display);
                } else {
                    self.screen = Screen::MangaSeries;
                    self.render(display, Waveform::Gl16);
                }
            }
            BtnAction::MangaChaptersPrev => {
                if self.manga_chapters_page > 1 {
                    let prev = self.manga_chapters_page - 1;
                    self.load_manga_chapters_page(prev, display);
                }
            }
            BtnAction::MangaChaptersNext => {
                if self.manga_chapters_page < self.manga_chapters_total_pages {
                    let next = self.manga_chapters_page + 1;
                    self.load_manga_chapters_page(next, display);
                }
            }
            BtnAction::MangaJumpBtn => {
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Jump to Chapter Number",
                        "Enter chapter number (e.g. 42, 150, 216)…",
                        "Jump",
                        "",
                    ),
                    KeyboardTarget::MangaJumpChapter,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::MangaOpenChapter(chapter_id, page) => {
                self.open_manga_chapter(&chapter_id, page, display);
            }
            BtnAction::MangaPagePrev => {
                self.turn_manga_page(false, display);
            }
            BtnAction::MangaPageNext => {
                self.turn_manga_page(true, display);
            }
            BtnAction::MangaPrevChapter => {
                let prev_id = self.manga_prev_chapter_id.clone();
                if !prev_id.is_empty() {
                    self.open_manga_chapter(&prev_id, 1, display);
                } else {
                    self.set_toast("Already at the first chapter of this series.");
                    self.render(display, Waveform::Du);
                }
            }
            BtnAction::MangaNextChapter => {
                let next_id = self.manga_next_chapter_id.clone();
                if !next_id.is_empty() {
                    self.open_manga_chapter(&next_id, 1, display);
                } else {
                    self.set_toast("Reached the latest chapter in this series!");
                    self.render(display, Waveform::Du);
                }
            }
            BtnAction::MangaToggleRtl => {
                self.manga_rtl = !self.manga_rtl;
                self.set_toast(if self.manga_rtl {
                    "Manga RTL Mode ON · Tap Left = Next Page"
                } else {
                    "LTR Mode ON · Tap Right = Next Page"
                });
                self.render(display, Waveform::Gl16);
            }
            BtnAction::MangaToggleHud => {
                self.manga_hud_open = !self.manga_hud_open;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::MangaFlashRefresh => {
                self.manga_view.reset();
                self.render(display, Waveform::Gc16Full);
            }
            // Lists / Viewer
            BtnAction::SelectSession(id) => self.open_session(&id, display),
            BtnAction::SelectArtwork(id) => self.art_pick(id, display),
            BtnAction::ReplyBackToPage => {
                self.screen = if self.reply_page_updated { Screen::Builder } else { Screen::Paper };
                self.render(display, Waveform::Gc16Full);
            }
            BtnAction::ReplyTypeFollowup | BtnAction::ChatReplyType => {
                if !self.viewer_session_id.is_empty() {
                    self.cfg.notebook_session_id = self.viewer_session_id.clone();
                    self.save_cfg();
                }
                self.screen = Screen::Paper;
                self.keyboard = Some((
                    OnScreenKeyboard::new("Reply to Hermes", "Type your reply…", "Send", ""),
                    KeyboardTarget::PaperType,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::ReplyViewFullChat => {
                let id = self.cfg.notebook_session_id.clone();
                if !id.is_empty() {
                    self.open_session(&id, display);
                }
            }
            BtnAction::ChatUseActive => {
                if !self.viewer_session_id.is_empty() {
                    self.cfg.notebook_session_id = self.viewer_session_id.clone();
                    self.save_cfg();
                }
                self.screen = Screen::Paper;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::ScrollUp => {
                self.viewer_scroll = self.viewer_scroll.saturating_sub(14);
                self.render(display, Waveform::Gl16);
            }
            BtnAction::ScrollDown => {
                self.viewer_scroll += 14;
                self.render(display, Waveform::Gl16);
            }
            // Outbox
            BtnAction::OpenOutbox => {
                self.outbox_items = self.store.list_outbox();
                self.screen = Screen::Outbox;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::SyncOutbox => {
                self.sync_outbox(display);
            }
            BtnAction::DeleteOutbox(id) => {
                self.discard_outbox_item(&id);
                self.set_toast("Discarded queued item.");
                self.render(display, Waveform::Gl16);
            }
            // Canvas Viewport Zoom & Pan
            BtnAction::ViewZoomOut => {
                let crect = self.canvas_rect;
                match self.screen {
                    Screen::Paper => {
                        self.paper_view.zoom_by(crect, 0.8);
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Reader => {
                        self.reader_view.zoom_by(crect, 0.8);
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::MangaPage => {
                        self.manga_view.zoom_by(crect, 0.8);
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Newspaper => {
                        self.news_view.zoom_by(crect, 0.8);
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Builder => {
                        self.builder_view.zoom_by(crect, 0.8);
                        self.render(display, Waveform::Gl16);
                    }
                    _ => {}
                }
            }
            BtnAction::ViewZoomReset => {
                match self.screen {
                    Screen::Paper => {
                        self.paper_view.reset();
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Reader => {
                        self.reader_view.reset();
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::MangaPage => {
                        self.manga_view.reset();
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Newspaper => {
                        self.news_view.reset();
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Builder => {
                        self.builder_view.reset();
                        self.render(display, Waveform::Gl16);
                    }
                    _ => {}
                }
            }
            BtnAction::ViewZoomIn => {
                let crect = self.canvas_rect;
                match self.screen {
                    Screen::Paper => {
                        self.paper_view.zoom_by(crect, 1.25);
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Reader => {
                        self.reader_view.zoom_by(crect, 1.25);
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::MangaPage => {
                        if self.manga_view.zoom >= 2.2 {
                            self.manga_view.reset();
                        } else {
                            self.manga_view.zoom_by(crect, 1.35);
                        }
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Newspaper => {
                        self.news_view.zoom_by(crect, 1.25);
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Builder => {
                        self.builder_view.zoom_by(crect, 1.25);
                        self.render(display, Waveform::Gl16);
                    }
                    _ => {}
                }
            }
            // Executive Wake PIN Lock
            BtnAction::PinDigit(ch) => {
                if self.pin_entry.len() < 8 {
                    self.pin_entry.push(ch);
                }
                let expected = self.cfg.pin_code.trim();
                if !expected.is_empty() && self.pin_entry == expected {
                    self.pin_entry.clear();
                    self.screen = self.pin_return_screen;
                    self.set_toast("Unlocked.");
                    self.render(display, Waveform::Gl16);
                } else if !expected.is_empty() && self.pin_entry.len() >= expected.len() {
                    self.pin_entry.clear();
                    self.set_toast("Incorrect PIN — try again.");
                    self.render(display, Waveform::Du);
                } else {
                    self.render(display, Waveform::Du);
                }
            }
            BtnAction::PinBackspace => {
                self.pin_entry.pop();
                self.render(display, Waveform::Du);
            }
            BtnAction::PinClear => {
                self.pin_entry.clear();
                self.render(display, Waveform::Du);
            }
            BtnAction::EditPinCode => {
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Set Executive Wake PIN",
                        "Enter 4 to 8 digits (e.g. 1234)…",
                        "Save PIN",
                        "",
                    ),
                    KeyboardTarget::SettingPinCode,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::ClearPinCode => {
                self.cfg.pin_code.clear();
                self.pin_entry.clear();
                self.save_cfg();
                self.set_toast("Wake PIN Lock disabled.");
                self.render(display, Waveform::Gl16);
            }
            // Settings & Hardware
            BtnAction::ToggleAirGap => {
                self.cfg.air_gap = !self.cfg.air_gap;
                self.outbox.hurry(std::time::Duration::ZERO);
                self.pages.hurry();
                self.bridge.reset();
                self.save_cfg();
                if self.cfg.air_gap {
                    self.bridge_status = "Air-Gapped".to_string();
                    self.set_toast("Air-Gap ON · All bridge & remote traffic blocked.");
                } else {
                    self.probe_bridge_status();
                    self.set_toast(format!("Air-Gap OFF · Bridge: {}", self.bridge_status));
                }
                self.render(display, Waveform::Gl16);
            }
            BtnAction::WifiOff => {
                set_wifi_radio(false);
                self.set_toast("Wi-Fi radio turned OFF.");
                self.render(display, Waveform::Gl16);
            }
            BtnAction::WifiOn => {
                set_wifi_radio(true);
                self.set_toast("Wi-Fi radio turned ON.");
                self.render(display, Waveform::Gl16);
            }
            BtnAction::LightOff => {
                write_frontlight(0, 0);
                self.set_toast("Frontlight turned OFF.");
                self.render(display, Waveform::Du);
            }
            BtnAction::LightDown => {
                adjust_frontlight(-12);
                self.render(display, Waveform::Du);
            }
            BtnAction::LightUp => {
                adjust_frontlight(12);
                self.render(display, Waveform::Du);
            }
            BtnAction::ToggleRuled => {
                self.cfg.ruled_paper = !self.cfg.ruled_paper;
                self.save_cfg();
                self.render(display, Waveform::Du);
            }
            BtnAction::EditBridgeUrl => {
                let cur = self.cfg.bridge_url.clone();
                self.keyboard = Some((
                    OnScreenKeyboard::new("Primary Bridge URL", "http://100.x.y.z:8791", "Save", &cur),
                    KeyboardTarget::SettingBridgeUrl,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::EditOnyxUrl => {
                let cur = self.cfg.onyx_bridge_url.clone();
                self.keyboard = Some((
                    OnScreenKeyboard::new("Secondary Bridge URL", "http://100.x.y.z:8792", "Save", &cur),
                    KeyboardTarget::SettingOnyxUrl,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::EditLanUrl => {
                let cur = self.cfg.lan_url.clone();
                self.keyboard = Some((
                    OnScreenKeyboard::new("Fallback LAN URL", "http://192.168.1.x:8791", "Save", &cur),
                    KeyboardTarget::SettingLanUrl,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::EditRemoteKey => {
                let cur = self.cfg.remote_key.clone();
                self.keyboard = Some((
                    OnScreenKeyboard::new("Bridge Remote Key", "x-diary-remote-key", "Save", &cur),
                    KeyboardTarget::SettingRemoteKey,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::TestBridge => {
                if self.cfg.air_gap {
                    self.bridge_status = "Air-Gapped".to_string();
                    self.set_toast("Air-Gap Mode is ON — network test blocked.");
                    self.render(display, Waveform::Du);
                    return;
                }
                self.draw_busy_banner(display, "Testing Hermes connection…");
                self.probe_bridge_status();
                self.set_toast(format!("Bridge: {}", self.bridge_status));
                self.render(display, Waveform::Gl16);
            }
            BtnAction::EnterSleep => self.enter_sleep(display),
            BtnAction::ExitToKindle => self.exit_action = ExitAction::ExitToKindle,
            BtnAction::RebootKindle => self.exit_action = ExitAction::Reboot,
        }
    }


    fn handle_action_open_chat_list(&mut self, display: &mut Display) {
        self.draw_busy_banner(display, "Loading chat history…");
        if let Ok(list) = self.bridge.list_sessions(&self.cfg) {
            self.sessions = list;
        }
        self.screen = Screen::ChatList;
        self.render(display, Waveform::Gl16);
    }

    fn on_keyboard_submit(&mut self, target: KeyboardTarget, text: String, display: &mut Display) {
        match target {
            KeyboardTarget::PaperType => {
                let clean = text.trim();
                if clean.is_empty() {
                    self.render(display, Waveform::Gl16);
                    return;
                }
                // Stamp the user's typed turn directly onto Paper so typed & handwritten turns form one thread
                let crect = self.canvas_rect;
                let user_y = self.paper_content_bottom_world_y(crect) + 40;
                self.paper_replies.push(PaperReply {
                    text: clean.to_string(),
                    start_y: user_y,
                    host: "You".to_string(),
                    elapsed_ms: 0,
                    ..Default::default()
                });
                self.sync_current_paper_page();
                self.drafts_dirty_at = Some(Instant::now());
                self.send_paper_payload(Some(clean), None, false, None, display);
            }
            KeyboardTarget::PaperPageSearch => self.search_pages(&text, display),
            KeyboardTarget::PaperFileSearch => {
                self.paper_file_query = text.trim().to_string();
                if !self.cfg.air_gap {
                    if let Ok(files) = self.bridge.paper_list_files(&self.cfg, &self.paper_file_query) {
                        self.paper_files = files;
                    }
                }
                self.screen = Screen::PaperFiles;
                self.render(display, Waveform::Gl16);
            }
            KeyboardTarget::BuilderPrompt => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    self.render(display, Waveform::Gl16);
                    return;
                }
                if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
                    && !trimmed.contains(char::is_whitespace)
                {
                    self.open_builder_url(trimmed, display);
                } else {
                    self.send_builder_prompt(trimmed, display);
                }
            }
            KeyboardTarget::DesktopType => {
                if text.is_empty() {
                    self.render(display, Waveform::Gl16);
                    return;
                }
                self.send_desktop_input("type", None, None, Some(&text), None, display);
            }
            KeyboardTarget::BuilderLabel => {
                let clean = text.trim();
                if !clean.is_empty() {
                    if let Some((lx, ly)) = self.builder_label_pos.take() {
                        self.builder_labels.push(BuilderLabel {
                            x: lx,
                            y: ly,
                            text: clean.to_string(),
                        });
                    }
                } else {
                    self.builder_label_pos = None;
                }
                self.render(display, Waveform::Gl16);
            }
            KeyboardTarget::BuilderSaveName => {
                self.save_builder_page(text.trim(), display);
            }
            KeyboardTarget::NewspaperTopics => {
                if !self.cfg.air_gap && !text.trim().is_empty() {
                    self.draw_busy_banner(display, "Saving newspaper topics…");
                    if let Ok(resp) = self.bridge.newspaper_set_topics(&self.cfg, text.trim()) {
                        self.news_topics = resp.topics;
                        self.set_toast("Updated beats · Tap Refresh for a fresh edition.");
                    }
                }
                self.render(display, Waveform::Gl16);
            }
            KeyboardTarget::NewspaperPrompt => {
                if text.trim().is_empty() {
                    self.render(display, Waveform::Gl16);
                    return;
                }
                self.submit_newspaper_edit(text.trim(), display);
            }
            KeyboardTarget::SheetEditCell => {
                let id = self.workbook.as_ref().map(|w| w.id.clone()).unwrap_or_default();
                let active_sh = self.workbook.as_ref().map(|w| w.active_sheet).unwrap_or(0);
                let cell = self.sheet_selected_cell.clone();
                if !self.cfg.air_gap {
                    self.draw_busy_banner(display, &format!("Updating cell {cell}…"));
                    match self.bridge.sheets_update_cell(&self.cfg, &id, active_sh, &cell, Some(text.trim()), None) {
                        Ok(resp) => {
                            if let Some(wb) = resp.workbook {
                                self.workbook = Some(wb);
                            }
                            self.sheets_list = resp.workbooks;
                        }
                        Err(e) => self.set_toast(format!("Cell update failed: {e}")),
                    }
                }
                self.render(display, Waveform::Gl16);
            }
            KeyboardTarget::SheetEditCitation => {
                let id = self.workbook.as_ref().map(|w| w.id.clone()).unwrap_or_default();
                let active_sh = self.workbook.as_ref().map(|w| w.active_sheet).unwrap_or(0);
                let cell = self.sheet_selected_cell.clone();
                let mut parts = text.trim().splitn(2, '|');
                let src = parts.next().unwrap_or("").trim();
                let note = parts.next().unwrap_or("").trim();
                if !self.cfg.air_gap {
                    self.draw_busy_banner(display, &format!("Saving citation on {cell}…"));
                    match self.bridge.sheets_update_cell(&self.cfg, &id, active_sh, &cell, None, Some((src, note))) {
                        Ok(resp) => {
                            if let Some(wb) = resp.workbook {
                                self.workbook = Some(wb);
                            }
                            self.sheets_list = resp.workbooks;
                            self.set_toast(format!("Saved citation on {cell}."));
                        }
                        Err(e) => self.set_toast(format!("Citation failed: {e}")),
                    }
                }
                self.render(display, Waveform::Gl16);
            }
            KeyboardTarget::SheetPrompt => {
                if text.trim().is_empty() {
                    self.render(display, Waveform::Gl16);
                    return;
                }
                self.submit_sheets_ai(text.trim(), display);
            }
            KeyboardTarget::SheetNewTitle => {
                if !self.cfg.air_gap {
                    self.draw_busy_banner(display, "Creating new workbook…");
                    if let Ok(resp) = self.bridge.sheets_new(&self.cfg, text.trim()) {
                        self.workbook = resp.workbook;
                        self.sheets_list = resp.workbooks;
                        self.sheet_selected_cell = "A1".to_string();
                        self.sheet_row_offset = 0;
                        self.sheet_col_offset = 0;
                        self.sheet_strokes.clear();
                        self.screen = Screen::Sheets;
                    }
                }
                self.render(display, Waveform::Gl16);
            }
            KeyboardTarget::SheetFileSearch => {
                self.sheet_file_query = text.trim().to_string();
                if !self.cfg.air_gap {
                    if let Ok(files) = self.bridge.sheets_list_files(&self.cfg, &self.sheet_file_query) {
                        self.sheet_files = files;
                    }
                }
                self.screen = Screen::SheetFiles;
                self.render(display, Waveform::Gl16);
            }
            KeyboardTarget::ArtSay => self.art_said(&text, display),
            KeyboardTarget::StoryHero => self.story_hero(&text, display),
            KeyboardTarget::StoryWords => self.story_words(&text, display),
            KeyboardTarget::GuessWord => self.guess_word(&text, display),
            KeyboardTarget::GamesOwnTopic => self.games_own_topic(text.trim(), display),
            KeyboardTarget::ArtWish => self.art_wished(&text, display),
            KeyboardTarget::ReaderSearch => {
                self.reader_file_query = text.trim().to_string();
                if !self.cfg.air_gap {
                    if let Ok(list) = self.bridge.reader_list_files(&self.cfg, &self.reader_file_query) {
                        self.reader_files = list;
                    }
                }
                self.screen = Screen::ReaderFiles;
                self.render(display, Waveform::Gl16);
            }
            KeyboardTarget::ReaderArxiv => {
                let q = text.trim();
                if !q.is_empty() {
                    self.fetch_reader_arxiv(q, display);
                } else {
                    self.render(display, Waveform::Gl16);
                }
            }
            KeyboardTarget::ReaderAsk => {
                let q = text.trim();
                if !q.is_empty() {
                    self.submit_reader_ask(q, display);
                } else {
                    self.render(display, Waveform::Gl16);
                }
            }
            KeyboardTarget::MangaSearch => {
                self.manga_query = text.trim().to_string();
                self.manga_shelf_page = 0;
                self.refresh_manga_series(display);
            }
            KeyboardTarget::MangaJumpChapter => {
                let q = text.trim();
                if !q.is_empty() {
                    self.jump_manga_chapter(q, display);
                } else {
                    self.render(display, Waveform::Gl16);
                }
            }
            KeyboardTarget::FleetDispatch => {
                let q = text.trim();
                if !q.is_empty() {
                    self.submit_fleet_dispatch(q, display);
                } else {
                    self.render(display, Waveform::Gl16);
                }
            }
            KeyboardTarget::GamesAiConnectionsTheme => {
                self.generate_ai_connections(text.trim(), display);
            }
            KeyboardTarget::GamesAiCrosswordTheme => {
                self.generate_ai_crossword(text.trim(), display);
            }
            KeyboardTarget::SettingBridgeUrl => {
                self.cfg.bridge_url = text.trim().trim_end_matches('/').to_string();
                self.bridge.reset();
                self.save_cfg();
                self.probe_bridge_status();
                self.render(display, Waveform::Gl16);
            }
            KeyboardTarget::SettingOnyxUrl => {
                self.cfg.onyx_bridge_url = text.trim().trim_end_matches('/').to_string();
                self.bridge.reset();
                self.save_cfg();
                self.probe_bridge_status();
                self.render(display, Waveform::Gl16);
            }
            KeyboardTarget::SettingLanUrl => {
                self.cfg.lan_url = text.trim().trim_end_matches('/').to_string();
                self.bridge.reset();
                self.save_cfg();
                self.probe_bridge_status();
                self.render(display, Waveform::Gl16);
            }
            KeyboardTarget::SettingRemoteKey => {
                self.cfg.remote_key = text.trim().to_string();
                self.bridge.reset();
                self.save_cfg();
                self.probe_bridge_status();
                self.render(display, Waveform::Gl16);
            }
            KeyboardTarget::SettingPinCode => {
                let pin = text.trim();
                if pin.len() >= 4 && pin.len() <= 8 && pin.chars().all(|c| c.is_ascii_digit()) {
                    self.cfg.pin_code = pin.to_string();
                    self.save_cfg();
                    self.set_toast("Wake PIN Lock enabled.");
                } else {
                    self.set_toast("PIN must be 4 to 8 digits.");
                }
                self.render(display, Waveform::Gl16);
            }
        }
    }


    // ---- Bridge & Offline Outbox Flows ------------------------------------

    fn should_queue_offline(&self, err: &str) -> bool {
        if self.cfg.air_gap {
            return true;
        }
        outbox::is_connection_error(err)
    }

    fn sync_current_paper_page(&mut self) {
        if self.paper_pages.is_empty() {
            self.paper_pages.push(PaperPage::blank(self.store.next_paper_page_number(&[])));
            self.paper_page_idx = 0;
        }
        let Some(pg) = self.paper_pages.get_mut(self.paper_page_idx) else { return };
        if pg.strokes != self.paper_strokes
            || pg.replies != self.paper_replies
            || pg.attachments != self.paper_attachments
            || pg.sent_count != self.paper_sent_count
        {
            pg.strokes = self.paper_strokes.clone();
            pg.replies = self.paper_replies.clone();
            pg.attachments = self.paper_attachments.clone();
            pg.sent_count = self.paper_sent_count;
            pg.touch();
        }
    }


    fn load_paper_page(&mut self, idx: usize) {
        if idx >= self.paper_pages.len() {
            return;
        }
        self.paper_page_idx = idx;
        let pg = &self.paper_pages[idx];
        self.paper_strokes = pg.strokes.clone();
        self.paper_replies = pg.replies.clone();
        self.paper_attachments = pg.attachments.clone();
        self.paper_sent_count = pg.sent_count;
        self.paper_view.reset();
        let files: Vec<String> = self
            .paper_attachments
            .iter()
            .map(|a| a.cache_file.clone())
            .filter(|f| !f.is_empty())
            .collect();
        for f in files {
            self.ensure_paper_attachment_canvas(&f);
        }
    }


    fn flip_paper_attachment_page(&mut self, idx: usize, delta: i32, display: &mut Display) {
        let Some(att) = self.paper_attachments.get(idx).cloned() else {
            return;
        };
        if att.page_count <= 1 {
            return;
        }
        let target_page = (att.page as i32 + delta).clamp(1, att.page_count as i32) as usize;
        if target_page == att.page {
            return;
        }
        let cache_key = format!("{}-p{target_page}", att.id);
        let safe_name = format!(
            "{}.png",
            cache_key
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                .collect::<String>()
        );
        // Check local cache first so re-visiting PDF pages is instant even offline!
        if self.ensure_paper_attachment_canvas(&safe_name) {
            if let Some(slot) = self.paper_attachments.get_mut(idx) {
                slot.page = target_page;
                slot.cache_file = safe_name;
            }
            self.sync_current_paper_page();
            self.store.save_paper_pages(&mut self.paper_pages);
            self.render(display, Waveform::Gl16);
            return;
        }
        if self.cfg.air_gap {
            self.set_toast("Air-Gap Mode is ON — uncached PDF page unavailable.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, &format!("Loading page {target_page}/{}…", att.page_count));
        match self.bridge.paper_attachment_render_png(&self.cfg, &att.id, target_page, 1400) {
            Ok(png_bytes) => {
                if let Ok(decoded) = Canvas::decode_image(&png_bytes) {
                    if let Some(cache_file) = self.store.save_paper_media_png(&cache_key, &png_bytes) {
                        self.paper_media_cache.insert(cache_file.clone(), decoded);
                        if let Some(slot) = self.paper_attachments.get_mut(idx) {
                            slot.page = target_page;
                            slot.cache_file = cache_file;
                        }
                        self.sync_current_paper_page();
                        self.store.save_paper_pages(&mut self.paper_pages);
                    }
                } else {
                    self.set_toast("Could not decode PDF page preview.");
                }
            }
            Err(e) => self.set_toast(format!("Page flip failed: {e}")),
        }
        self.render(display, Waveform::Gl16);
    }

    fn active_paper_session_id(&self) -> String {
        self.paper_pages
            .get(self.paper_page_idx)
            .map(|p| p.session_id.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.cfg.active_notebook_session().to_string())
    }

    fn set_active_paper_session_id(&mut self, id: String) {
        if let Some(pg) = self.paper_pages.get_mut(self.paper_page_idx).filter(|pg| pg.session_id != id) {
            pg.session_id = id.clone();
            pg.unsaved = true;
        }
        self.cfg.set_active_notebook_session(id);
        self.save_cfg();
        self.store.save_paper_pages(&mut self.paper_pages);
    }

    fn paper_prev_page(&mut self, display: &mut Display) {
        self.sync_current_paper_page();
        self.store.save_paper_pages(&mut self.paper_pages);
        if self.paper_page_idx > 0 {
            let next_i = self.paper_page_idx - 1;
            self.load_paper_page(next_i);
            self.render(display, Waveform::Gl16);
        } else {
            self.set_toast("Already on Page 1.");
            self.render(display, Waveform::Du);
        }
    }


    fn paper_next_page(&mut self, display: &mut Display) {
        self.sync_current_paper_page();
        self.store.save_paper_pages(&mut self.paper_pages);
        if self.paper_page_idx + 1 < self.paper_pages.len() {
            let next_i = self.paper_page_idx + 1;
            self.load_paper_page(next_i);
            self.render(display, Waveform::Gl16);
        } else {
            self.start_new_paper(display);
        }
    }


    fn start_new_paper(&mut self, display: &mut Display) {
        // Save the current page & its session first, then append a fresh page with its OWN conversation session!
        self.sync_current_paper_page();
        let new_page = PaperPage::blank(self.store.next_paper_page_number(&self.paper_pages));
        self.paper_pages.push(new_page);
        let new_idx = self.paper_pages.len() - 1;
        self.load_paper_page(new_idx);
        self.cfg.set_active_notebook_session(String::new());
        self.save_cfg();
        self.drafts_dirty_at = None;
        self.store.save_paper_pages(&mut self.paper_pages);
        self.screen = Screen::Paper;
        self.render(display, Waveform::Gl16);
    }

    fn send_paper_ink(&mut self, intent: Option<&str>, display: &mut Display) {
        if self.paper_strokes.is_empty() {
            let msg = if intent == Some("meeting-actions") {
                "Write meeting notes first, then tap Actions."
            } else {
                "Write on the paper first, then tap Send."
            };
            self.set_toast(msg);
            self.render(display, Waveform::Du);
            return;
        }
        // Only send new strokes written since the last Hermes reply (or all if user didn't add new ones)
        let start_idx = if self.paper_sent_count < self.paper_strokes.len() {
            self.paper_sent_count
        } else {
            0
        };
        let raw_slice = &self.paper_strokes[start_idx..];
        // Filter accidental stray single-dot palm taps when real handwriting strokes exist
        let filtered: Vec<Stroke> = raw_slice
            .iter()
            .filter(|s| !is_stray_micro_dot(s))
            .cloned()
            .collect();
        let slice = if !filtered.is_empty() {
            filtered
        } else {
            raw_slice.to_vec()
        };
        let crect = self.canvas_rect;

        // If the new strokes overlap or annotate an inline attachment (image/PDF/doc),
        // composite the attachment + user strokes together so Hermes sees both the document and markup!
        let mut overlapped: Option<(PaperAttachment, Rect)> = None;
        if !self.paper_attachments.is_empty() {
            let mut s_min_y = i32::MAX;
            let mut s_max_y = i32::MIN;
            for s in &slice {
                for &(_, y, _) in &s.points {
                    s_min_y = s_min_y.min(y);
                    s_max_y = s_max_y.max(y);
                }
            }
            if s_min_y <= s_max_y {
                for att in self.paper_attachments.iter().rev() {
                    let card = Self::paper_attachment_card_world_rect(att, crect);
                    if s_max_y >= card.y - 120 && s_min_y <= card.y + card.h + 120 {
                        overlapped = Some((att.clone(), card));
                        break;
                    }
                }
            }
        }

        let exported = if let Some((att, card)) = overlapped {
            if self.ensure_paper_attachment_canvas(&att.cache_file) {
                if let Some(img) = self.paper_media_cache.get(&att.cache_file) {
                    let note = format!(
                        "The user marked up or wrote notes over the attached {} ({}, page {}/{}). Read their handwriting/circles/arrows in context of the document image.",
                        att.format, att.title, att.page, att.page_count
                    );
                    export_paper_markup_composite_png(&slice, card, img).map(|b| (Some(note), b))
                } else {
                    export_cropped_strokes_png(&slice).map(|b| (None, b))
                }
            } else {
                export_cropped_strokes_png(&slice).map(|b| (None, b))
            }
        } else {
            export_cropped_strokes_png(&slice).map(|b| (None, b))
        };

        match exported {
            Ok((ctx_note, bytes)) => {
                self.send_paper_payload(ctx_note.as_deref(), Some(&bytes), true, intent, display)
            }
            Err(e) => {
                self.set_toast(format!("Ink export failed: {e}"));
                self.render(display, Waveform::Du);
            }
        }
    }


    fn send_paper_payload(
        &mut self,
        text: Option<&str>,
        png: Option<&[u8]>,
        from_ink: bool,
        intent: Option<&str>,
        display: &mut Display,
    ) {
        if self.cfg.air_gap {
            if from_ink {
                self.paper_sent_count = self.paper_strokes.len();
            }
            let crect = Self::paper_crect(display.width(), display.height());
            match self.keep_paper_note(self.paper_page_idx, None, NoteToKeep { text, png, intent, ..Default::default() }, crect) {
                Ok(()) => {
                    self.set_toast(format!(
                        "Air-Gapped · Saved to Outbox ({} pending)",
                        self.outbox_items.len()
                    ));
                }
                Err(e) => self.set_toast(format!("Outbox save failed: {e}")),
            }
            self.render(display, Waveform::Gl16);
            return;
        }

        if self.pending_paper_job.is_some() {
            self.set_toast("Already sending to Hermes — please wait a moment.");
            self.render(display, Waveform::Du);
            return;
        }

        let host_label = self.cfg.active_host_label();
        let initial_line = if intent == Some("meeting-actions") {
            format!("> Extracting meeting actions via {host_label}…")
        } else if let Some(bytes) = png {
            let kb = (bytes.len() as f32 / 1024.0).max(0.1);
            format!("> Sending handwritten note ({kb:.1} KB) to {host_label}…")
        } else {
            format!("> Sending message to {host_label}…")
        };
        let initial_phase = if png.is_some() {
            "Reading handwriting…".to_string()
        } else {
            format!("{host_label} thinking…")
        };
        self.toast = None;
        self.status_log.clear();
        self.status_log.push(initial_line.clone());
        self.status_log.push(format!("> [ ● ○ ○ ]  {initial_phase}  (0.0s)"));

        // Reserve the live streaming reply slot right below the user's latest ink/content
        let crect = self.canvas_rect;
        let stream_start_y = self.paper_content_bottom_world_y(crect) + 44;
        let reply_idx = self.paper_replies.len();
        let page_idx = self.paper_page_idx;
        let stroke_watermark = self.paper_strokes.len();
        self.paper_replies.push(PaperReply {
            text: String::new(),
            start_y: stream_start_y,
            host: host_label.clone(),
            elapsed_ms: 0,
            ..Default::default()
        });

        let cfg_clone = self.cfg.clone();
        let sess_id = self.active_paper_session_id();
        let text_owned = text.map(|s| s.to_string());
        let png_owned = png.map(|b| b.to_vec());
        let intent_owned = intent.map(|s| s.to_string());
        let fallback_text = text_owned.clone();
        let fallback_png = png_owned.clone();
        let fallback_intent = intent_owned.clone();
        let send_id = format!("note-{}-{}", crate::storage::now_ms(), self.paper_pages.get(page_idx).map_or("", |p| p.id.as_str()));
        let send_name = send_id.clone();

        let cached_base = self.bridge.cached_base();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut client = BridgeClient::with_cached_base(cached_base);
            let tx_ev = tx.clone();
            let res = client.send_note_stream(
                &cfg_clone,
                &sess_id,
                text_owned.as_deref(),
                png_owned.as_deref(),
                intent_owned.as_deref(),
                &send_name,
                &cancel_worker,
                |ev| match ev {
                    PaperStreamEvent::Status(msg) => {
                        let _ = tx_ev.send(PaperJobMsg::Status(msg));
                    }
                    PaperStreamEvent::Ocr { text, mode } => {
                        let _ = tx_ev.send(PaperJobMsg::Ocr { text, mode });
                    }
                    PaperStreamEvent::Delta(chunk) => {
                        let _ = tx_ev.send(PaperJobMsg::Delta(chunk));
                    }
                },
            );
            let outcome = res.map(|reply| {
                let mut downloaded = Vec::new();
                for meta in &reply.attachments {
                    if cancel_worker.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Ok(png) = client.paper_attachment_render_png(&cfg_clone, &meta.id, meta.page.max(1), 1400) {
                        downloaded.push((meta.clone(), png));
                    }
                }
                PaperSendOutcome {
                    reply,
                    downloaded_attachments: downloaded,
                }
            });
            let _ = tx.send(PaperJobMsg::Finished(outcome));
        });

        let now = Instant::now();
        self.pending_paper_job = Some(PendingPaperJob {
            rx,
            cancel,
            started: now,
            last_anim: now,
            last_stream_flush: now,
            anim_frame: 0,
            host_label,
            phase_label: initial_phase,
            ocr_preview: String::new(),
            page_idx,
            reply_idx,
            stream_raw: String::new(),
            committed_len: 0,
            word_count: 0,
            pending_chars: 0,
            saw_newline: false,
            first_flush_done: false,
            prev_reply_bot_sy: 0,
            user_panned: false,
            stroke_watermark,
            from_ink,
            intent: fallback_intent,
            fallback_text,
            fallback_png,
            send_id,
            initial_line,
        });

        // Fast DU update: if coming from typed keyboard, refresh canvas too so the YOU card paints immediately
        if self.screen == Screen::Paper {
            let w = display.width();
            let h = display.height();
            self.buttons.clear();
            self.draw_paper(&mut display.canvas, w, h);
            self.paint_terminal_status_strip(&mut display.canvas, w, h);
            let stop_rect = Self::paper_key_rect(w, PAPER_KEYS - 1);
            display.flush(stop_rect, Waveform::Du);
            if !from_ink {
                display.flush(crect, Waveform::Du);
            } else {
                display.flush(Self::terminal_strip_rect(w, h), Waveform::Du);
            }
        } else {
            let w = display.width();
            let h = display.height();
            self.paint_terminal_status_strip(&mut display.canvas, w, h);
            display.flush(Self::terminal_strip_rect(w, h), Waveform::Du);
        }
    }

    // ---- Dedicated HTML Builder Flows (Multi-Page, Stay-On-Page, Code) ----

    fn sync_builder_render_and_source(&mut self, display: &mut Display) {
        let Ok(meta) = self.bridge.fetch_live_page_meta(&self.cfg) else {
            return;
        };
        self.live_revision = meta.revision;
        self.live_title = meta.title.clone();
        self.live_origin = meta.origin.filter(|o| o.is_present());
        if meta.title.eq_ignore_ascii_case("Blank page") || meta.title.is_empty() {
            self.live_image = None;
            self.live_html_source.clear();
            self.store.save_cached_live(&self.live_title, &self.live_revision, None);
            self.store.save_cached_html("");
        } else {
            self.draw_busy_banner(display, "Rendering HTML page…");
            let crect = self.canvas_rect;
            if let Ok(png) = self.bridge.fetch_live_page_png(&self.cfg, crect.w, crect.h) {
                if let Ok(img) = Canvas::decode_image(&png) {
                    self.store.save_cached_live(&self.live_title, &self.live_revision, Some(&png));
                    self.live_image = Some(img);
                }
            }
            if let Ok(src) = self.bridge.fetch_live_page_source(&self.cfg) {
                self.live_html_source = src.html;
                self.store.save_cached_html(&self.live_html_source);
            }
        }
        if let Ok(resp) = self.bridge.builder_list_pages(&self.cfg) {
            self.builder_pages = resp.pages;
            self.builder_deployed = resp.deployed;
            self.builder_active_page_id = resp.active_id;
        }
    }


    fn deploy_builder_current(&mut self, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to deploy HTML artifact.");
            self.render(display, Waveform::Du);
            return;
        }
        if self.live_image.is_none() && self.live_html_source.trim().is_empty() {
            self.set_toast("Build an HTML page first, then tap Deploy.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, "Deploying interactive HTML artifact…");
        let active_id = self.builder_active_page_id.clone();
        match self.bridge.builder_deploy_page(&self.cfg, active_id.as_deref()) {
            Ok(resp) => {
                self.builder_pages = resp.pages;
                self.builder_deployed = resp.deployed;
                self.builder_active_page_id = resp.active_id;
                let url = if resp.deploy_url.is_empty() {
                    "Deployed live!".to_string()
                } else {
                    format!("LIVE -> {}", resp.deploy_url)
                };
                self.set_toast(url);
                self.builder_show_deployed = true;
                self.screen = Screen::BuilderPages;
                self.render(display, Waveform::Gl16);
            }
            Err(e) => {
                self.set_toast(format!("Deploy failed: {e}"));
                self.render(display, Waveform::Gl16);
            }
        }
    }


    fn fork_deployed_artifact(&mut self, slug: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap Mode is active.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, "Cloning deployed artifact into Build…");
        match self.bridge.builder_fork_deployed(&self.cfg, slug) {
            Ok((meta, resp)) => {
                self.live_revision = meta.revision;
                self.live_title = meta.title;
                self.live_origin = meta.origin.filter(|o| o.is_present());
                self.builder_pages = resp.pages;
                self.builder_deployed = resp.deployed;
                self.builder_active_page_id = resp.active_id;
                self.builder_show_deployed = false;
                self.sync_builder_render_and_source(display);
                self.set_toast("Cloned into Build Artifacts for editing.");
                self.screen = Screen::Builder;
                self.render(display, Waveform::Gc16Full);
            }
            Err(e) => {
                self.set_toast(format!("Fork failed: {e}"));
                self.render(display, Waveform::Gl16);
            }
        }
    }


    fn unpublish_deployed_artifact(&mut self, slug: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap Mode is active.");
            self.render(display, Waveform::Du);
            return;
        }
        match self.bridge.builder_unpublish_deployed(&self.cfg, slug) {
            Ok(resp) => {
                self.builder_pages = resp.pages;
                self.builder_deployed = resp.deployed;
                self.builder_active_page_id = resp.active_id;
                self.set_toast("Unpublished deployed artifact.");
            }
            Err(e) => self.set_toast(format!("Unpublish failed: {e}")),
        }
        self.render(display, Waveform::Gl16);
    }

    // ---- Curated Newspaper Flows (morning_paper.py + RSS + AI Edits) ------

    fn open_newspaper(&mut self, display: &mut Display) {
        self.screen = Screen::Newspaper;
        self.render(display, Waveform::Gl16);
        if self.cfg.air_gap {
            self.set_toast("Air-Gapped · Showing cached Newspaper.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, "Loading curated newspaper…");
        if let Ok(st) = self.bridge.newspaper_state(&self.cfg) {
            self.news_topics = st.topics;
            self.news_edition = st.edition;
        }
        let crect = self.canvas_rect;
        if let Ok(png) = self.bridge.newspaper_render_png(&self.cfg, crect.w, crect.h) {
            if let Ok(img) = Canvas::decode_image(&png) {
                let title = self
                    .news_edition
                    .as_ref()
                    .map(|e| e.title.as_str())
                    .unwrap_or("The Morning Hermes");
                self.store.save_cached_newspaper(title, Some(&png));
                self.news_image = Some(img);
            }
        }
        self.render(display, Waveform::Gc16Full);
    }

    fn refresh_newspaper(&mut self, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to refresh newspaper.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, "Compiling today's curated newspaper…");
        match self.bridge.newspaper_refresh(&self.cfg) {
            Ok(st) => {
                self.news_topics = st.topics;
                self.news_edition = st.edition;
                self.news_strokes.clear();
                self.draw_busy_banner(display, "Rendering e-ink broadsheet…");
                let crect = self.canvas_rect;
                if let Ok(png) = self.bridge.newspaper_render_png(&self.cfg, crect.w, crect.h) {
                    if let Ok(img) = Canvas::decode_image(&png) {
                        let title = self
                            .news_edition
                            .as_ref()
                            .map(|e| e.title.as_str())
                            .unwrap_or("The Morning Hermes");
                        self.store.save_cached_newspaper(title, Some(&png));
                        self.news_image = Some(img);
                    }
                }
                self.set_toast("Fresh curated edition ready.");
            }
            Err(e) => self.set_toast(format!("Refresh failed: {e}")),
        }
        self.render(display, Waveform::Gc16Full);
    }

    fn submit_newspaper_edit(&mut self, prompt: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect for Hermes newspaper edits.");
            self.render(display, Waveform::Du);
            return;
        }
        if prompt.trim().is_empty() && self.news_strokes.is_empty() {
            self.set_toast("Mark up a story or tap Ask AI first.");
            self.render(display, Waveform::Du);
            return;
        }
        let png_bytes = if !self.news_strokes.is_empty() {
            export_cropped_strokes_png(&self.news_strokes).ok()
        } else {
            None
        };
        self.draw_busy_banner(
            display,
            &format!("{} is editing your newspaper…", self.cfg.active_host_label()),
        );
        match self.bridge.newspaper_edit(&self.cfg, prompt, png_bytes.as_deref()) {
            Ok(resp) => {
                self.news_strokes.clear();
                if let Some(ed) = resp.edition {
                    self.news_edition = Some(ed);
                }
                if resp.changed {
                    self.draw_busy_banner(display, "Rendering updated broadsheet…");
                    let crect = self.canvas_rect;
                    if let Ok(png) = self.bridge.newspaper_render_png(&self.cfg, crect.w, crect.h) {
                        if let Ok(img) = Canvas::decode_image(&png) {
                            let title = self
                                .news_edition
                                .as_ref()
                                .map(|e| e.title.as_str())
                                .unwrap_or("The Morning Hermes");
                            self.store.save_cached_newspaper(title, Some(&png));
                            self.news_image = Some(img);
                        }
                    }
                }
                let summary = if resp.reply.trim().is_empty() {
                    "Edition updated.".to_string()
                } else {
                    resp.reply.trim().to_string()
                };
                self.set_toast(summary);
                self.render(display, Waveform::Gc16Full);
            }
            Err(e) => {
                self.set_toast(format!("Newspaper AI failed: {e}"));
                self.render(display, Waveform::Gl16);
            }
        }
    }


    // ---- Dedicated Excel / Sheets Flows (Formulas + Citations + AI) -------

    fn open_reader(&mut self, display: &mut Display) {
        self.screen = Screen::Reader;
        if self.reader_doc.is_none() && !self.cfg.air_gap {
            self.render(display, Waveform::Gl16);
            self.draw_busy_banner(display, "Loading Reader library…");
            if let Ok(list) = self.bridge.reader_list_files(&self.cfg, "") {
                self.reader_files = list;
            }
        }
        self.render(display, Waveform::Gl16);
    }

    fn open_reader_path(&mut self, path: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to open host documents.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, "Opening document…");
        match self.bridge.reader_open(&self.cfg, path) {
            Ok(doc) => {
                let page = doc.last_page.max(1);
                self.reader_doc = Some(doc);
                self.reader_page = page;
                self.reader_strokes.clear();
                self.reader_view.reset();
                self.reader_margin_reply.clear();
                self.reader_drawer_open = false;
                self.screen = Screen::Reader;
                self.load_reader_page(page, display);
            }
            Err(e) => {
                self.set_toast(format!("Reader open failed: {e}"));
                self.render(display, Waveform::Gl16);
            }
        }
    }


    fn fetch_reader_arxiv(&mut self, id_or_url: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to fetch arXiv PDFs.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, &format!("Downloading arXiv {id_or_url}…"));
        match self.bridge.reader_arxiv(&self.cfg, id_or_url) {
            Ok(doc) => {
                let page = doc.last_page.max(1);
                self.reader_doc = Some(doc);
                self.reader_page = page;
                self.reader_strokes.clear();
                self.reader_view.reset();
                self.reader_margin_reply.clear();
                self.reader_drawer_open = false;
                self.screen = Screen::Reader;
                self.load_reader_page(page, display);
            }
            Err(e) => {
                self.set_toast(format!("arXiv fetch failed: {e}"));
                self.render(display, Waveform::Gl16);
            }
        }
    }


    fn load_reader_page(&mut self, page: usize, display: &mut Display) {
        let Some(doc_id) = self.reader_doc.as_ref().map(|d| d.id.clone()) else {
            return;
        };
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to load document pages.");
            self.render(display, Waveform::Du);
            return;
        }
        let target = page.max(1);
        self.draw_busy_banner(display, &format!("Rendering page {target}…"));
        match self.bridge.reader_render_page(&self.cfg, &doc_id, target, display.width()) {
            Ok(bytes) => {
                match Canvas::decode_image(&bytes) {
                    Ok(img) => {
                        self.reader_image = Some(img);
                        self.reader_page = target;
                        self.reader_strokes.clear();
                        self.reader_view.reset();
                    }
                    Err(e) => self.set_toast(format!("Page decode failed: {e}")),
                }
            }
            Err(e) => self.set_toast(format!("Page render failed: {e}")),
        }
        self.render(display, Waveform::Gc16Full);
    }

    fn submit_reader_ask(&mut self, prompt: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect for Margin AI.");
            self.render(display, Waveform::Du);
            return;
        }
        let (doc_id, title) = match self.reader_doc.as_ref() {
            Some(d) => (d.id.clone(), d.title.clone()),
            None => {
                self.set_toast("Open a document first to use Margin AI.");
                self.render(display, Waveform::Du);
                return;
            }
        };
        if prompt.trim().is_empty() && self.reader_strokes.is_empty() {
            self.set_toast("Circle/underline on the page or tap Ask AI to type a question.");
            self.render(display, Waveform::Du);
            return;
        }
        let png_bytes = if !self.reader_strokes.is_empty() {
            let crect = self.canvas_rect;
            let local = Rect::new(0, 0, crect.w.max(600), crect.h.max(600));
            let mut comp = Canvas::new(local.w as usize, local.h as usize);
            if let Some(ref img) = self.reader_image {
                comp.blit_viewport_gray(img, local, self.reader_view.zoom, self.reader_view.pan_x, self.reader_view.pan_y);
            }
            for s in &self.reader_strokes {
                draw_stroke_view(&mut comp, local, s, self.reader_view, None);
            }
            comp.encode_png().ok()
        } else {
            None
        };
        self.draw_busy_banner(
            display,
            &format!("{} is reading page {}…", self.cfg.active_host_label(), self.reader_page),
        );
        match self.bridge.reader_ask(&self.cfg, &doc_id, &title, self.reader_page, prompt, png_bytes.as_deref()) {
            Ok(reply) => {
                self.reader_margin_reply = reply;
                self.reader_drawer_open = true;
                self.reader_drawer_scroll = 0;
                self.render(display, Waveform::Gl16);
            }
            Err(e) => {
                self.set_toast(format!("Margin AI failed: {e}"));
                self.render(display, Waveform::Gl16);
            }
        }
    }


    // ---- Fleet Ops Mission Control Flows ----------------------------------

    fn open_manga(&mut self, display: &mut Display) {
        self.screen = Screen::MangaSeries;
        self.render(display, Waveform::Gl16);
        self.refresh_manga_series(display);
    }

    fn refresh_manga_series(&mut self, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to load Manga series library.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, "Loading Manga series shelf…");
        let sort = if self.manga_sort_recent { "recent" } else { "alpha" };
        match self.bridge.manga_list_series(&self.cfg, &self.manga_query, sort) {
            Ok(list) => {
                self.manga_series = list;
                self.ensure_visible_manga_covers(display);
            }
            Err(e) => self.set_toast(format!("Manga library failed: {e}")),
        }
        self.screen = Screen::MangaSeries;
        self.render(display, Waveform::Gl16);
    }

    fn ensure_visible_manga_covers(&mut self, _display: &mut Display) {
        let start = self.manga_shelf_page * 6;
        let ids: Vec<String> = self
            .manga_series
            .iter()
            .skip(start)
            .take(6)
            .map(|s| s.id.clone())
            .collect();
        for sid in ids {
            if self.manga_cover_cache.contains_key(&sid) {
                continue;
            }
            if let Some(disk_cov) = self.store.load_manga_cover(&sid) {
                self.manga_cover_cache.insert(sid, disk_cov);
                continue;
            }
            if !self.cfg.air_gap {
                if let Ok(bytes) = self.bridge.manga_fetch_cover(&self.cfg, &sid, 420) {
                    if let Ok(img) = Canvas::decode_image(&bytes) {
                        self.store.save_manga_cover(&sid, &bytes);
                        self.manga_cover_cache.insert(sid, img);
                    }
                }
            }
        }
    }

    fn open_manga_series(&mut self, series_id: &str, page: usize, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to browse chapters.");
            self.render(display, Waveform::Du);
            return;
        }
        if !self.manga_cover_cache.contains_key(series_id) {
            if let Some(cov) = self.store.load_manga_cover(series_id) {
                self.manga_cover_cache.insert(series_id.to_string(), cov);
            } else if let Ok(bytes) = self.bridge.manga_fetch_cover(&self.cfg, series_id, 420) {
                if let Ok(img) = Canvas::decode_image(&bytes) {
                    self.store.save_manga_cover(series_id, &bytes);
                    self.manga_cover_cache.insert(series_id.to_string(), img);
                }
            }
        }
        self.draw_busy_banner(display, "Loading chapters…");
        match self.bridge.manga_series_detail(&self.cfg, series_id, page, 24) {
            Ok(detail) => {
                self.manga_active_series = Some(detail.series);
                self.manga_chapters = detail.chapters;
                self.manga_chapters_page = detail.page.max(1);
                self.manga_chapters_total_pages = detail.total_pages.max(1);
                self.screen = Screen::MangaChapters;
            }
            Err(e) => self.set_toast(format!("Series load failed: {e}")),
        }
        self.render(display, Waveform::Gl16);
    }

    fn load_manga_chapters_page(&mut self, page: usize, display: &mut Display) {
        if let Some(sid) = self.manga_active_series.as_ref().map(|s| s.id.clone()) {
            self.open_manga_series(&sid, page, display);
        }
    }

    fn jump_manga_chapter(&mut self, query: &str, display: &mut Display) {
        let Some(sid) = self.manga_active_series.as_ref().map(|s| s.id.clone()) else {
            return;
        };
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to jump chapters.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, &format!("Jumping to Ch. {query}…"));
        match self.bridge.manga_jump_chapter(&self.cfg, &sid, query) {
            Ok(ch) => {
                self.open_manga_chapter(&ch.id, 1, display);
            }
            Err(e) => {
                self.set_toast(format!("Jump failed: {e}"));
                self.render(display, Waveform::Gl16);
            }
        }
    }

    fn open_manga_chapter(&mut self, chapter_id: &str, page: usize, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to stream manga pages.");
            self.render(display, Waveform::Du);
            return;
        }
        let target_pg = page.max(1);
        self.draw_busy_banner(display, &format!("Loading page {target_pg}…"));
        match self
            .bridge
            .manga_fetch_page(&self.cfg, chapter_id, target_pg, display.width(), display.height())
        {
            Ok(resp) => match Canvas::decode_image(&resp.bytes) {
                Ok(img) => {
                    self.manga_chapter_id = chapter_id.to_string();
                    self.manga_page_num = resp.page;
                    self.manga_page_count = resp.page_count.max(1);
                    if !resp.series_title.is_empty() {
                        self.manga_series_title = resp.series_title;
                    }
                    if !resp.chapter_label.is_empty() {
                        self.manga_chapter_label = resp.chapter_label;
                    }
                    self.manga_prev_chapter_id = resp.prev_chapter_id;
                    self.manga_next_chapter_id = resp.next_chapter_id;
                    self.manga_page_image = Some(img);
                    self.manga_view.reset();
                    self.screen = Screen::MangaPage;
                    self.render(display, Waveform::Gc16Full);
                    return;
                }
                Err(e) => self.set_toast(format!("Manga image decode failed: {e}")),
            },
            Err(e) => self.set_toast(format!("Manga page load failed: {e}")),
        }
        self.render(display, Waveform::Gl16);
    }

    fn turn_manga_page(&mut self, forward: bool, display: &mut Display) {
        if self.manga_chapter_id.is_empty() {
            return;
        }
        let cid = self.manga_chapter_id.clone();
        if forward {
            if self.manga_page_num < self.manga_page_count {
                self.open_manga_chapter(&cid, self.manga_page_num + 1, display);
            } else {
                let next_ch = self.manga_next_chapter_id.clone();
                if !next_ch.is_empty() {
                    self.set_toast("Advancing to next chapter…");
                    self.open_manga_chapter(&next_ch, 1, display);
                } else {
                    self.set_toast("End of series reached!");
                    self.render(display, Waveform::Du);
                }
            }
        } else if self.manga_page_num > 1 {
            self.open_manga_chapter(&cid, self.manga_page_num - 1, display);
        } else {
            let prev_ch = self.manga_prev_chapter_id.clone();
            if !prev_ch.is_empty() {
                self.set_toast("Opening previous chapter…");
                self.open_manga_chapter(&prev_ch, 1, display);
            } else {
                self.set_toast("At Page 1 of the first chapter.");
                self.render(display, Waveform::Du);
            }
        }
    }

    fn open_fleet_ops(&mut self, display: &mut Display) {
        self.screen = Screen::FleetOps;
        self.render(display, Waveform::Gl16);
        self.refresh_fleet_ops(display);
    }

    fn refresh_fleet_ops(&mut self, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to probe live fleet machines.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, "Probing Hermes fleet & workstation vitals…");
        match self.bridge.fleet_ops_snapshot(&self.cfg) {
            Ok(snap) => {
                self.fleet_ops = Some(snap);
            }
            Err(e) => {
                self.set_toast(format!("Fleet Ops probe failed: {e}"));
            }
        }
        self.render(display, Waveform::Gl16);
    }

    fn submit_fleet_dispatch(&mut self, prompt: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to dispatch directives.");
            self.render(display, Waveform::Du);
            return;
        }
        let target = if self.fleet_dispatch_target.is_empty() {
            self.cfg.active_host.clone()
        } else {
            self.fleet_dispatch_target.clone()
        };
        self.draw_busy_banner(display, &format!("Dispatching directive to {target}…"));
        match self.bridge.fleet_ops_dispatch(&self.cfg, &target, prompt) {
            Ok(resp) => {
                self.fleet_dispatch_host = format!("{} · {}ms", resp.host, resp.latency_ms);
                self.fleet_dispatch_reply = resp.reply;
                self.render(display, Waveform::Gl16);
            }
            Err(e) => {
                self.set_toast(format!("Dispatch failed: {e}"));
                self.render(display, Waveform::Gl16);
            }
        }
    }


    // ---- Hermes Arcade / Games Flows --------------------------------------

    fn handle_game_tap(&mut self, x: i32, y: i32, tool: Option<PenTool>, display: &mut Display) {
        if let Some(prev) = self.last_tap_at {
            if prev.elapsed().as_millis() < 90 {
                return;
            }
        }
        self.last_tap_at = Some(Instant::now());

        if self.toast.is_some() && self.keyboard.is_none() {
            let tr = Self::toast_box_rect(display.width(), display.height());
            if tr.contains(x, y) {
                self.toast = None;
                self.render(display, Waveform::Du);
                return;
            }
        }

        let cmd = self.games.handle_tap(x, y, tool);
        if self.screen == Screen::GamesHub && cmd == GameCommand::RedrawFull {
            self.screen = Screen::GamePlay;
            self.render(display, Waveform::Gc16Full);
            return;
        }
        self.apply_game_command(cmd, display);
    }

    fn apply_game_command(&mut self, cmd: GameCommand, display: &mut Display) {
        match cmd {
            GameCommand::None => {}
            GameCommand::Redraw => {
                self.render(display, Waveform::Du);
            }
            GameCommand::RedrawFull => {
                // A new board: the flash also clears what the old one left behind.
                self.render(display, Waveform::Gc16Full);
            }
            GameCommand::ChessReply => {
                // Show the player's own move first; the answer takes a while.
                self.render(display, Waveform::Du);
                let cmd = crate::games::board_games::chess_reply(&mut self.games);
                self.drop_input = true;
                self.apply_game_command(cmd, display);
            }
            GameCommand::Reply => {
                self.render(display, Waveform::Du);
                let cmd = crate::games::table_games::reply(&mut self.games);
                self.drop_input = true;
                self.apply_game_command(cmd, display);
            }
            GameCommand::OpenStory => self.show_story(display),
            GameCommand::OpenGuess => self.show_guess(display),
            GameCommand::AskTopic => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap is on. The 24 topics here need no connection: tap Next topic.");
                    self.render(display, Waveform::Du);
                    return;
                }
                self.keyboard = Some((OnScreenKeyboard::new("Words about what?", "Any topic: your town, a book, fishing, the 80s", "Make it", ""), KeyboardTarget::GamesOwnTopic));
                self.render(display, Waveform::Du);
            }
            GameCommand::BackToHub => {
                self.screen = Screen::GamesHub;
                self.render(display, Waveform::Gl16);
            }
            GameCommand::GoHome => {
                self.screen = Screen::Home;
                self.render(display, Waveform::Gl16);
            }
            GameCommand::Toast(msg) => {
                self.set_toast(msg);
                self.render(display, Waveform::Du);
            }
            GameCommand::StatsChanged => {
                self.store.save_game_stats(&self.games.stats);
                self.render(display, Waveform::Du);
            }
            GameCommand::AiGenerateConnections => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap ON · Use Next Pack for 12 built-in offline packs!");
                    self.render(display, Waveform::Du);
                    return;
                }
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "AI Connections Theme",
                        "Optional theme (e.g. 'Space', 'Jazz', or leave blank)…",
                        "Generate",
                        "",
                    ),
                    KeyboardTarget::GamesAiConnectionsTheme,
                ));
                self.render(display, Waveform::Du);
            }
            GameCommand::AiGenerateCrossword => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap ON · Use Next Mini for 8 built-in offline puzzles!");
                    self.render(display, Waveform::Du);
                    return;
                }
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "AI Mini Crossword Theme",
                        "Optional theme (e.g. 'Cooking', 'Sci-Fi', or leave blank)…",
                        "Generate",
                        "",
                    ),
                    KeyboardTarget::GamesAiCrosswordTheme,
                ));
                self.render(display, Waveform::Du);
            }
        }
    }


    fn games_own_topic(&mut self, topic: &str, display: &mut Display) {
        if topic.is_empty() {
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, "Modesty is looking for words…");
        match self.bridge.games_words(&self.cfg, topic) {
            Ok((title, words)) => {
                let level = self.games.search.level;
                self.games.search = crate::games::WordSearch::new(&title, words, level, &mut self.games.rng_state);
            }
            Err(e) => self.set_toast(e),
        }
        self.drop_input = true;
        self.screen = Screen::GamePlay;
        self.render(display, Waveform::Gc16Full);
    }

    fn generate_ai_connections(&mut self, theme: &str, display: &mut Display) {
        self.draw_busy_banner(display, "Hermes is crafting a fresh Connections pack…");
        match self.bridge.games_generate_connections(&self.cfg, theme) {
            Ok(puz) => {
                let idx = self.games.connections.pack_idx;
                let mut rng = self.games.rng_state;
                self.games.connections = crate::games::ConnectionsState::from_puzzle(idx, puz, &mut rng);
                self.games.rng_state = rng;
                self.set_toast("Fresh AI Connections pack ready!");
            }
            Err(e) => self.set_toast(format!("AI pack failed: {e}")),
        }
        self.drop_input = true;
        self.screen = Screen::GamePlay;
        self.render(display, Waveform::Gl16);
    }

    fn generate_ai_crossword(&mut self, theme: &str, display: &mut Display) {
        self.draw_busy_banner(display, "Hermes is crafting a fresh 5x5 Mini Crossword…");
        match self.bridge.games_generate_crossword(&self.cfg, theme) {
            Ok(puz) => {
                let idx = self.games.crossword.idx;
                self.games.crossword = crate::games::CrosswordState::from_puzzle(idx, puz);
                self.set_toast("Fresh AI Mini Crossword ready!");
            }
            Err(e) => self.set_toast(format!("AI Mini failed: {e}")),
        }
        self.drop_input = true;
        self.screen = Screen::GamePlay;
        self.render(display, Waveform::Gl16);
    }

    fn open_sheets(&mut self, display: &mut Display) {
        self.screen = Screen::Sheets;
        self.render(display, Waveform::Gl16);
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect to load Sheets.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, "Loading Hermes Sheets…");
        match self.bridge.sheets_get(&self.cfg, None) {
            Ok(resp) => {
                self.sheets_list = resp.workbooks;
                self.workbook = resp.workbook;
            }
            Err(e) => self.set_toast(format!("Sheets load failed: {e}")),
        }
        self.render(display, Waveform::Gl16);
    }

    fn current_sheet_cell_raw(&self) -> String {
        self.workbook
            .as_ref()
            .and_then(|wb| wb.sheets.get(wb.active_sheet).or_else(|| wb.sheets.first()))
            .and_then(|sh| sh.cells.get(&self.sheet_selected_cell))
            .map(|c| c.raw.clone())
            .unwrap_or_default()
    }

    fn current_sheet_cell_citation(&self) -> String {
        self.workbook
            .as_ref()
            .and_then(|wb| wb.sheets.get(wb.active_sheet).or_else(|| wb.sheets.first()))
            .and_then(|sh| sh.cells.get(&self.sheet_selected_cell))
            .and_then(|c| c.citation.as_ref())
            .map(|ct| {
                if ct.note.is_empty() {
                    ct.source.clone()
                } else {
                    format!("{} | {}", ct.source, ct.note)
                }
            })
            .unwrap_or_default()
    }

    fn submit_sheets_ai(&mut self, prompt: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Connect for Sheets AI.");
            self.render(display, Waveform::Du);
            return;
        }
        if prompt.trim().is_empty() && self.sheet_strokes.is_empty() {
            self.set_toast("Mark up cells with pen or tap Ask AI first.");
            self.render(display, Waveform::Du);
            return;
        }
        let png_bytes = if !self.sheet_strokes.is_empty() {
            export_cropped_strokes_png(&self.sheet_strokes).ok()
        } else {
            None
        };
        let id = self.workbook.as_ref().map(|w| w.id.clone()).unwrap_or_default();
        let sel = self.sheet_selected_cell.clone();
        self.draw_busy_banner(
            display,
            &format!("{} is updating formulas & citations…", self.cfg.active_host_label()),
        );
        match self.bridge.sheets_ai(&self.cfg, &id, &sel, prompt, png_bytes.as_deref()) {
            Ok(resp) => {
                self.sheet_strokes.clear();
                self.sheets_list = resp.workbooks;
                if let Some(wb) = resp.workbook {
                    self.workbook = Some(wb);
                }
                let summary = if !resp.reply.trim().is_empty() {
                    resp.reply.trim().to_string()
                } else {
                    format!("Applied {} spreadsheet edits.", resp.applied)
                };
                self.set_toast(summary);
                self.render(display, Waveform::Gl16);
            }
            Err(e) => {
                self.set_toast(format!("Sheets AI failed: {e}"));
                self.render(display, Waveform::Gl16);
            }
        }
    }


    fn refresh_builder_page(&mut self, display: &mut Display) {
        if self.cfg.air_gap {
            self.bridge_status = "Air-Gapped".to_string();
            self.set_toast("Air-Gap Mode ON · Using cached Builder page.");
            self.render(display, Waveform::Du);
            return;
        }
        self.bridge_status = "Online".to_string();
        self.sync_builder_render_and_source(display);
        self.render(display, Waveform::Gc16Full);
    }

    fn send_builder_ink(&mut self, display: &mut Display) {
        if self.builder_strokes.is_empty() && self.builder_labels.is_empty() {
            self.set_toast("Sketch on the canvas, add shapes/labels, or tap Prompt first.");
            self.render(display, Waveform::Du);
            return;
        }
        let crect = self.canvas_rect;
        let local = Rect::new(0, 0, crect.w, crect.h);
        let png_bytes = if self.live_image.is_some() || !self.builder_labels.is_empty() {
            let mut composite = Canvas::new(crect.w as usize, crect.h as usize);
            self.paint_builder_canvas(&mut composite, local, CanvasView::default());
            composite.encode_png()
        } else {
            export_cropped_strokes_png(&self.builder_strokes)
        };
        let label_note = if self.builder_labels.is_empty() {
            None
        } else {
            let summary = self
                .builder_labels
                .iter()
                .map(|l| format!("'{}'", l.text))
                .collect::<Vec<_>>()
                .join(", ");
            Some(format!(
                "Build this exact wireframe layout with high-craft bold e-ink styling and real looked-up data for sections labeled: {summary}."
            ))
        };
        match png_bytes {
            Ok(bytes) => self.submit_builder_request(label_note.as_deref(), Some(&bytes), true, display),
            Err(e) => {
                self.set_toast(format!("Markup export failed: {e}"));
                self.render(display, Waveform::Du);
            }
        }
    }


    fn send_builder_prompt(&mut self, prompt: &str, display: &mut Display) {
        // If user also sketched wireframes/markups or placed labels on the canvas, include them!
        let has_ink = !self.builder_strokes.is_empty() || !self.builder_labels.is_empty();
        let png_bytes = if has_ink {
            let crect = self.canvas_rect;
            let local = Rect::new(0, 0, crect.w, crect.h);
            if self.live_image.is_some() || !self.builder_labels.is_empty() {
                let mut composite = Canvas::new(crect.w as usize, crect.h as usize);
                self.paint_builder_canvas(&mut composite, local, CanvasView::default());
                composite.encode_png().ok()
            } else {
                export_cropped_strokes_png(&self.builder_strokes).ok()
            }
        } else {
            None
        };
        self.submit_builder_request(Some(prompt), png_bytes.as_deref(), has_ink, display);
    }

    fn submit_builder_request(
        &mut self,
        prompt: Option<&str>,
        png: Option<&[u8]>,
        consume_ink: bool,
        display: &mut Display,
    ) {
        let rev = self.live_revision.clone();
        if self.cfg.air_gap {
            match self.store.enqueue_paper(NoteToKeep { text: prompt, png, intent: Some("build"), live_rev: &rev, host: &self.cfg.active_host, ..Default::default() }) {
                Ok(_) => {
                    if consume_ink {
                        self.builder_strokes.clear();
                        self.builder_labels.clear();
                        self.store.save_strokes("builder", &self.builder_strokes);
                    }
                    self.outbox_items = self.store.list_outbox();
                    self.set_toast(format!(
                        "Air-Gapped · Builder edit queued ({} pending)",
                        self.outbox_items.len()
                    ));
                }
                Err(e) => self.set_toast(format!("Outbox save failed: {e}")),
            }
            self.screen = Screen::Builder;
            self.render(display, Waveform::Gl16);
            return;
        }

        let active_origin = self.live_origin.clone().filter(|o| o.is_present());
        let busy_msg = match &active_origin {
            Some(orig) => format!("Sending back to {}…", orig.display_label()),
            None if self.live_image.is_some() => "Hermes is updating your HTML page…".to_string(),
            None => "Hermes is building your HTML page…".to_string(),
        };
        self.draw_busy_banner(display, &busy_msg);
        let sess_id = self.cfg.active_builder_session().to_string();
        let is_journal_page = {
            let t = self.live_title.to_ascii_lowercase();
            t.contains("daily check-in")
                || t.contains("daily checkin")
                || t.contains("private journal")
                || t.contains("cbt thought record")
                || t.contains("evening wind-down")
                || t.contains("grounding reset")
                || t.contains("weekly reflection")
                || t.contains("reflection digest")
        };
        let send_intent = if is_journal_page {
            Some("journal")
        } else if active_origin.is_some() {
            Some("page-reply")
        } else {
            Some("build")
        };
        match self.bridge.send_note_with_origin(
            &self.cfg,
            &sess_id,
            prompt,
            png,
            send_intent,
            &rev,
            active_origin.as_ref(),
            "",
        ) {
            Ok(reply) => {
                self.bridge_status = "Online".to_string();
                self.desk_note_replied();
                let routed_to_origin = reply
                    .routed_origin
                    .as_ref()
                    .filter(|o| o.is_present())
                    .or(active_origin.as_ref())
                    .cloned();
                if routed_to_origin.is_none() && !reply.session_id.is_empty() {
                    self.cfg.set_active_builder_session(reply.session_id.clone());
                    self.save_cfg();
                }
                if consume_ink {
                    self.builder_strokes.clear();
                    self.builder_labels.clear();
                    self.store.save_strokes("builder", &self.builder_strokes);
                }
                // Stay right on the Builder canvas and live-update the rendered HTML!
                if reply.page_changed {
                    self.sync_builder_render_and_source(display);
                    let summary = if reply.text.trim().is_empty() {
                        match &routed_to_origin {
                            Some(orig) => format!("Updated page from {}!", orig.display_label()),
                            None => "HTML page updated!".to_string(),
                        }
                    } else {
                        reply.text.trim().to_string()
                    };
                    self.set_toast(summary);
                    self.screen = Screen::Builder;
                    self.render(display, Waveform::Gc16Full);
                } else {
                    let summary = if reply.text.trim().is_empty() {
                        match &routed_to_origin {
                            Some(orig) => format!("Sent back to {}.", orig.display_label()),
                            None => "Hermes replied (HTML unchanged).".to_string(),
                        }
                    } else {
                        match &routed_to_origin {
                            Some(orig) => format!("{} → {}", orig.display_source(), reply.text.trim()),
                            None => reply.text.trim().to_string(),
                        }
                    };
                    self.set_toast(summary);
                    self.screen = Screen::Builder;
                    self.render(display, Waveform::Gl16);
                }
            }
            Err(e) => {
                if self.should_queue_offline(&e) {
                    self.bridge_status = "Offline".to_string();
                    match self.store.enqueue_paper(NoteToKeep { text: prompt, png, intent: Some("build"), live_rev: &rev, host: &self.cfg.active_host, ..Default::default() }) {
                        Ok(_) => {
                            if consume_ink {
                                self.builder_strokes.clear();
                                self.builder_labels.clear();
                                self.store.save_strokes("builder", &self.builder_strokes);
                            }
                            self.outbox_items = self.store.list_outbox();
                            self.set_toast(format!(
                                "Offline · Builder edit queued ({} pending)",
                                self.outbox_items.len()
                            ));
                        }
                        Err(oe) => self.set_toast(format!("Offline & outbox error: {oe}")),
                    }
                } else {
                    self.set_toast(format!("Builder failed: {e}"));
                }
                self.screen = Screen::Builder;
                self.render(display, Waveform::Gl16);
            }
        }
    }


    fn open_builder_pages(&mut self, display: &mut Display) {
        if !self.cfg.air_gap {
            self.draw_busy_banner(display, "Loading saved HTML pages…");
            match self.bridge.builder_list_pages(&self.cfg) {
                Ok(resp) => {
                    self.builder_pages = resp.pages;
                    self.builder_deployed = resp.deployed;
                    self.builder_active_page_id = resp.active_id;
                }
                Err(e) => self.set_toast(e),
            }
        }
        self.screen = Screen::BuilderPages;
        self.render(display, Waveform::Gl16);
    }

    fn open_builder_code(&mut self, display: &mut Display) {
        if !self.cfg.air_gap {
            self.draw_busy_banner(display, "Loading HTML source…");
            match self.bridge.fetch_live_page_source(&self.cfg) {
                Ok(src) => {
                    self.live_html_source = src.html;
                    if !src.title.is_empty() {
                        self.live_title = src.title;
                    }
                    if !src.revision.is_empty() {
                        self.live_revision = src.revision;
                    }
                    self.store.save_cached_html(&self.live_html_source);
                }
                Err(e) => self.set_toast(e),
            }
        }
        self.code_scroll = 0;
        self.screen = Screen::BuilderCode;
        self.render(display, Waveform::Gl16);
    }

    fn save_builder_page(&mut self, title: &str, display: &mut Display) {
        self.draw_busy_banner(display, "Saving HTML page…");
        match self.bridge.builder_save_page(&self.cfg, if title.is_empty() { None } else { Some(title) }) {
            Ok(resp) => {
                self.builder_pages = resp.pages;
                self.builder_active_page_id = resp.active_id;
                self.set_toast("Saved page to Builder library.");
            }
            Err(e) => self.set_toast(format!("Save failed: {e}")),
        }
        self.screen = Screen::BuilderPages;
        self.render(display, Waveform::Gl16);
    }

    fn new_builder_page(&mut self, display: &mut Display) {
        if !self.cfg.air_gap {
            self.draw_busy_banner(display, "Starting new blank HTML page…");
            match self.bridge.builder_new_page(&self.cfg) {
                Ok((meta, resp)) => {
                    self.live_revision = meta.revision;
                    self.builder_pages = resp.pages;
                    self.builder_active_page_id = resp.active_id;
                }
                Err(e) => self.set_toast(e),
            }
        }
        self.cfg.builder_session_id.clear();
        self.save_cfg();
        self.live_title.clear();
        self.live_origin = None;
        self.live_image = None;
        self.live_html_source.clear();
        self.builder_strokes.clear();
        self.builder_labels.clear();
        self.builder_view.reset();
        self.drafts_dirty_at = None;
        self.store.save_cached_live("", &self.live_revision, None);
        self.store.save_cached_html("");
        self.store.save_strokes("builder", &self.builder_strokes);
        self.screen = Screen::Builder;
        self.render(display, Waveform::Gc16Full);
    }

    fn select_builder_page(&mut self, id: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap Mode is active.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, "Opening saved HTML page…");
        match self.bridge.builder_open_page(&self.cfg, id) {
            Ok((meta, resp)) => {
                self.live_revision = meta.revision;
                self.live_title = meta.title;
                self.live_origin = meta.origin.filter(|o| o.is_present());
                self.builder_pages = resp.pages;
                self.builder_deployed = resp.deployed;
                self.builder_active_page_id = resp.active_id;
                self.builder_strokes.clear();
                self.builder_labels.clear();
                self.store.save_strokes("builder", &self.builder_strokes);
                let is_non_html = self
                    .builder_pages
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| !p.format.eq_ignore_ascii_case("html"))
                    .unwrap_or(false);
                if is_non_html {
                    self.draw_busy_banner(display, "Rendering document artifact…");
                    let crect = self.canvas_rect;
                    if let Ok(png) = self.bridge.fetch_builder_artifact_png(&self.cfg, id, 1, crect.w, crect.h) {
                        if let Ok(img) = Canvas::decode_image(&png) {
                            self.live_image = Some(img);
                        }
                    }
                } else {
                    self.sync_builder_render_and_source(display);
                }
                self.screen = Screen::Builder;
                self.render(display, Waveform::Gc16Full);
            }
            Err(e) => {
                self.set_toast(format!("Open failed: {e}"));
                self.render(display, Waveform::Gl16);
            }
        }
    }


    fn delete_builder_page(&mut self, id: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap Mode is active.");
            self.render(display, Waveform::Du);
            return;
        }
        match self.bridge.builder_delete_page(&self.cfg, id) {
            Ok(resp) => {
                self.builder_pages = resp.pages;
                self.builder_active_page_id = resp.active_id;
                self.set_toast("Deleted saved page.");
            }
            Err(e) => self.set_toast(format!("Delete failed: {e}")),
        }
        self.render(display, Waveform::Gl16);
    }

    fn open_session(&mut self, id: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap Mode is active.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, "Loading conversation…");
        match self.bridge.get_session_messages(&self.cfg, id) {
            Ok((title, msgs)) => {
                let mut blocks = Vec::new();
                for m in msgs {
                    if m.role == "user" {
                        let t = if !m.transcription.is_empty() { m.transcription } else { m.text };
                        blocks.push(format!("YOU:\n{t}"));
                    } else if m.role == "assistant" {
                        blocks.push(format!("HERMES:\n{}", m.text));
                    }
                }
                self.viewer_title = title;
                self.viewer_text = if blocks.is_empty() {
                    "No messages yet.".to_string()
                } else {
                    blocks.join("\n\n────────────────────────\n\n")
                };
                self.viewer_scroll = 0;
                self.viewer_session_id = id.to_string();
                self.screen = Screen::ChatView;
                self.render(display, Waveform::Gl16);
            }
            Err(e) => {
                self.set_toast(e);
                self.render(display, Waveform::Gl16);
            }
        }
    }
}

/// Returns the highest UTF-8 byte boundary in `buf` (>= `already`) that lands cleanly on
/// whitespace, newline, or punctuation so live e-ink streaming glides in whole words/phrases
/// instead of chopping words in half. When `force` is true, commits everything available.
pub(crate) fn find_word_boundary_commit_len(buf: &str, already: usize, force: bool) -> usize {
    if already >= buf.len() {
        return buf.len();
    }
    if force {
        return buf.len();
    }
    let tail = &buf[already..];
    let mut best = already;
    for (rel_idx, ch) in tail.char_indices() {
        let end = already + rel_idx + ch.len_utf8();
        if ch.is_whitespace() || matches!(ch, '.' | '!' | '?' | ',' | ';' | ':' | ')' | ']') {
            best = end;
        }
    }
    best
}

fn compute_table_col_widths(headers: &[String], rows: &[Vec<String>], total_w: i32) -> Vec<i32> {
    let ncols = headers
        .len()
        .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
        .max(1);
    let mut weights = vec![6.0f32; ncols];
    for (ci, h) in headers.iter().enumerate() {
        weights[ci] = weights[ci].max(h.chars().count().min(36) as f32);
    }
    for row in rows {
        for (ci, cell) in row.iter().enumerate() {
            if ci < ncols {
                // Soft square-root weighting prevents one huge prose column from crushing short status columns
                let len = cell.chars().count().min(90) as f32;
                weights[ci] = weights[ci].max(len.sqrt() * 4.5);
            }
        }
    }
    let sum: f32 = weights.iter().sum::<f32>().max(1.0);
    let min_col = ((total_w as f32 * 0.16).round() as i32).max(110);
    let mut widths: Vec<i32> = weights
        .iter()
        .map(|&w| ((total_w as f32 * (w / sum)).round() as i32).max(min_col))
        .collect();
    // Normalize exact sum to total_w
    let cur_sum: i32 = widths.iter().sum();
    if cur_sum != total_w && !widths.is_empty() {
        let diff = total_w - cur_sum;
        if let Some((max_i, _)) = widths.iter().enumerate().max_by_key(|&(_, v)| v) {
            widths[max_i] = (widths[max_i] + diff).max(min_col);
        }
    }
    widths
}

fn is_stray_micro_dot(s: &Stroke) -> bool {
    if s.points.is_empty() {
        return true;
    }
    if s.points.len() > 3 {
        return false;
    }
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for &(x, y, _) in &s.points {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    (max_x - min_x) < 10 && (max_y - min_y) < 10
}

fn draw_stream_cursor(canvas: &mut Canvas, x: i32, y: i32, size: f32, zoom: f32) {
    let cw = (10.0 * zoom).round().clamp(5.0, 20.0) as i32;
    let ch = (size * 0.84).round().max(14.0) as i32;
    canvas.fill_rounded_rect(Rect::new(x, y + 3, cw, ch), 2, BLACK, None);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InlineStyle {
    Plain,
    Bold,
    Code,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StyledWord {
    pub(crate) text: String,
    pub(crate) style: InlineStyle,
    pub(crate) space_before: bool,
}

/// Parses inline Markdown spans (`**bold**`, `__bold__`, `` `code` ``) cleanly,
/// including graceful handling of unclosed `**` during live token streaming.
pub(crate) fn parse_inline_spans(text: &str) -> Vec<(InlineStyle, String)> {
    let mut spans: Vec<(InlineStyle, String)> = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    let mut plain = String::new();

    let flush_plain = |plain: &mut String, spans: &mut Vec<(InlineStyle, String)>| {
        if !plain.is_empty() {
            spans.push((InlineStyle::Plain, std::mem::take(plain)));
        }
    };

    while i < n {
        // Inline `code`
        if chars[i] == '`' {
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == '`') {
                let end = i + 1 + rel_end;
                let inner: String = chars[i + 1..end].iter().collect();
                if !inner.is_empty() {
                    flush_plain(&mut plain, &mut spans);
                    spans.push((InlineStyle::Code, inner));
                    i = end + 1;
                    continue;
                }
            }
        }
        // Inline **bold** or __bold__
        if i + 1 < n && ((chars[i] == '*' && chars[i + 1] == '*') || (chars[i] == '_' && chars[i + 1] == '_')) {
            let delim = chars[i];
            let mut close = None;
            let mut j = i + 2;
            while j + 1 < n {
                if chars[j] == delim && chars[j + 1] == delim {
                    close = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(end) = close {
                let inner: String = chars[i + 2..end].iter().collect();
                if !inner.is_empty() {
                    flush_plain(&mut plain, &mut spans);
                    spans.push((InlineStyle::Bold, inner));
                    i = end + 2;
                    continue;
                }
            } else if i + 2 < n {
                // Mid-stream unclosed **bold: render the partial bold tail cleanly without flashing raw asterisks!
                let inner: String = chars[i + 2..].iter().collect();
                if !inner.trim().is_empty() {
                    flush_plain(&mut plain, &mut spans);
                    spans.push((InlineStyle::Bold, inner));
                    break;
                }
            }
        }
        plain.push(chars[i]);
        i += 1;
    }
    flush_plain(&mut plain, &mut spans);
    spans
}

pub(crate) fn wrap_inline_spans(fonts: &Fonts, text: &str, size: f32, max_width: i32) -> Vec<Vec<StyledWord>> {
    let spans = parse_inline_spans(text);
    let mut words: Vec<StyledWord> = Vec::new();
    let mut pending_space = false;

    for (style, raw) in spans {
        if style == InlineStyle::Code {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                words.push(StyledWord {
                    text: trimmed.to_string(),
                    style,
                    space_before: pending_space && !words.is_empty(),
                });
                pending_space = false;
            }
            continue;
        }
        let mut cur = String::new();
        for ch in raw.chars() {
            if ch.is_whitespace() {
                if !cur.is_empty() {
                    words.push(StyledWord {
                        text: std::mem::take(&mut cur),
                        style,
                        space_before: pending_space && !words.is_empty(),
                    });
                }
                pending_space = true;
            } else {
                cur.push(ch);
            }
        }
        if !cur.is_empty() {
            words.push(StyledWord {
                text: cur,
                style,
                space_before: pending_space && !words.is_empty(),
            });
            pending_space = false;
        }
    }

    if words.is_empty() {
        return vec![Vec::new()];
    }

    let space_w = fonts.measure_width(" ", size, false).max(6);
    let code_sz = (size * 0.80).clamp(14.0, 52.0);
    let mut lines: Vec<Vec<StyledWord>> = Vec::new();
    let mut cur_line: Vec<StyledWord> = Vec::new();
    let mut cur_w = 0i32;

    for mut w in words {
        let word_w = match w.style {
            InlineStyle::Plain => fonts.measure_width(&w.text, size, false),
            InlineStyle::Bold => fonts.measure_width(&w.text, size, true),
            InlineStyle::Code => fonts.measure_mono_width(&w.text, code_sz) + 18,
        };
        let sp = if cur_line.is_empty() || !w.space_before { 0 } else { space_w };
        if !cur_line.is_empty() && cur_w + sp + word_w > max_width {
            lines.push(cur_line);
            w.space_before = false;
            cur_w = word_w;
            cur_line = vec![w];
        } else {
            if cur_line.is_empty() {
                w.space_before = false;
            }
            cur_w += sp + word_w;
            cur_line.push(w);
        }
    }
    if !cur_line.is_empty() {
        lines.push(cur_line);
    }
    lines
}

fn draw_inline_line(
    fonts: &Fonts,
    canvas: &mut Canvas,
    x: i32,
    y: i32,
    words: &[StyledWord],
    size: f32,
    zoom: f32,
    ink_color: u8,
    max_width: i32,
) -> i32 {
    let space_w = fonts.measure_width(" ", size, false).max(6);
    let code_sz = (size * 0.80).clamp(14.0, 52.0);
    let pad_x = (8.0 * zoom).round().clamp(4.0, 14.0) as i32;
    let mut pen_x = x;
    let limit = x + max_width;

    for (idx, w) in words.iter().enumerate() {
        if idx > 0 && w.space_before {
            pen_x += space_w;
        }
        if pen_x >= limit {
            break;
        }
        let rem = (limit - pen_x).max(16);
        match w.style {
            InlineStyle::Plain => {
                let adv = fonts.draw_text(canvas, pen_x, y, &w.text, size, false, ink_color, Some(rem));
                pen_x += adv;
            }
            InlineStyle::Bold => {
                let adv = fonts.draw_text(canvas, pen_x, y, &w.text, size, true, BLACK, Some(rem));
                pen_x += adv;
            }
            InlineStyle::Code => {
                let tw = fonts.measure_mono_width(&w.text, code_sz).min((rem - pad_x * 2).max(16));
                let pill_w = (tw + pad_x * 2).min(rem);
                let pill_h = (size * 0.96).round().max(18.0) as i32;
                let pill_y = y + ((size - pill_h as f32) * 0.25).round() as i32;
                canvas.fill_rounded_rect(
                    Rect::new(pen_x, pill_y, pill_w, pill_h),
                    6,
                    LIGHT_BG,
                    Some((1, RULE_GRAY)),
                );
                let text_y = pill_y + ((pill_h as f32 - code_sz) * 0.42).round() as i32;
                fonts.draw_mono_text(canvas, pen_x + pad_x, text_y, &w.text, code_sz, BLACK, Some((pill_w - pad_x * 2).max(12)));
                pen_x += pill_w;
            }
        }
    }
    (pen_x - x).max(0)
}

pub(crate) enum RichPaperBlock {
    H1(String),
    H2(String),
    Rule,
    Bullet(String, String),
    Quote(Vec<String>),
    Code(Vec<String>),
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Paragraph(String),
}

fn strip_inline_md(s: &str) -> String {
    s.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .to_string()
}

fn is_md_table_sep(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('|') || !trimmed.contains('-') {
        return false;
    }
    trimmed
        .chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn parse_md_table_cells(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    if !trimmed.starts_with('|') || trimmed.matches('|').count() < 2 {
        return None;
    }
    let inner = trimmed.trim_start_matches('|').trim_end_matches('|');
    // Keep inline **bold** and `code` intact inside table cells!
    let cells: Vec<String> = inner.split('|').map(|c| c.trim().to_string()).collect();
    if cells.len() >= 2 {
        Some(cells)
    } else {
        None
    }
}

pub(crate) fn parse_rich_paper_blocks(text: &str) -> Vec<RichPaperBlock> {
    let mut blocks = Vec::new();
    let mut in_fence = false;
    let mut code_acc: Vec<String> = Vec::new();
    let mut quote_acc: Vec<String> = Vec::new();
    let mut table_headers: Option<Vec<String>> = None;
    let mut table_rows: Vec<Vec<String>> = Vec::new();

    let flush_quote = |quote_acc: &mut Vec<String>, blocks: &mut Vec<RichPaperBlock>| {
        if !quote_acc.is_empty() {
            blocks.push(RichPaperBlock::Quote(std::mem::take(quote_acc)));
        }
    };
    let flush_code = |code_acc: &mut Vec<String>, blocks: &mut Vec<RichPaperBlock>| {
        if !code_acc.is_empty() {
            blocks.push(RichPaperBlock::Code(std::mem::take(code_acc)));
        }
    };
    let flush_table = |table_headers: &mut Option<Vec<String>>,
                       table_rows: &mut Vec<Vec<String>>,
                       blocks: &mut Vec<RichPaperBlock>| {
        if let Some(headers) = table_headers.take() {
            blocks.push(RichPaperBlock::Table {
                headers,
                rows: std::mem::take(table_rows),
            });
        }
    };

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.starts_with("```") {
            flush_quote(&mut quote_acc, &mut blocks);
            flush_table(&mut table_headers, &mut table_rows, &mut blocks);
            if in_fence {
                flush_code(&mut code_acc, &mut blocks);
                in_fence = false;
            } else {
                in_fence = true;
            }
            continue;
        }
        if in_fence {
            code_acc.push(raw_line.trim_end().to_string());
            continue;
        }
        if line.is_empty() {
            flush_quote(&mut quote_acc, &mut blocks);
            flush_table(&mut table_headers, &mut table_rows, &mut blocks);
            continue;
        }
        if let Some(q) = line.strip_prefix("> ").or_else(|| if line == ">" { Some("") } else { None }) {
            flush_table(&mut table_headers, &mut table_rows, &mut blocks);
            let cleaned = strip_inline_md(q);
            if !cleaned.is_empty() {
                quote_acc.push(cleaned);
            }
            continue;
        }
        flush_quote(&mut quote_acc, &mut blocks);

        if is_md_table_sep(line) {
            continue;
        }
        if let Some(cells) = parse_md_table_cells(line) {
            if table_headers.is_none() {
                table_headers = Some(cells);
            } else {
                table_rows.push(cells);
            }
            continue;
        }
        flush_table(&mut table_headers, &mut table_rows, &mut blocks);

        if line == "---" || line == "***" || line == "___" {
            blocks.push(RichPaperBlock::Rule);
            continue;
        }
        if let Some(h1) = line.strip_prefix("# ") {
            blocks.push(RichPaperBlock::H1(strip_inline_md(h1)));
            continue;
        }
        if let Some(h2) = line
            .strip_prefix("## ")
            .or_else(|| line.strip_prefix("### "))
            .or_else(|| line.strip_prefix("#### "))
        {
            blocks.push(RichPaperBlock::H2(strip_inline_md(h2)));
            continue;
        }
        if let Some(b) = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .or_else(|| line.strip_prefix("• "))
        {
            blocks.push(RichPaperBlock::Bullet("•".to_string(), b.trim().to_string()));
            continue;
        }
        // Numbered list item like "1. First step"
        if let Some(dot_pos) = line.find(". ") {
            if dot_pos > 0 && dot_pos <= 3 && line[..dot_pos].chars().all(|c| c.is_ascii_digit()) {
                let num_marker = format!("{}.", &line[..dot_pos]);
                blocks.push(RichPaperBlock::Bullet(num_marker, line[dot_pos + 2..].trim().to_string()));
                continue;
            }
        }
        if line.starts_with('`') && line.ends_with('`') && line.len() > 2 && !line[1..line.len() - 1].contains('`') {
            blocks.push(RichPaperBlock::Code(vec![line[1..line.len() - 1].to_string()]));
            continue;
        }
        blocks.push(RichPaperBlock::Paragraph(line.to_string()));
    }
    flush_quote(&mut quote_acc, &mut blocks);
    flush_code(&mut code_acc, &mut blocks);
    flush_table(&mut table_headers, &mut table_rows, &mut blocks);
    blocks
}

/// Strips leading markdown `> ... Reasoning:` blockquote preambles and any stray `You wrote: ...` echo
/// so only Hermes's actual rich-text answer gets written onto the ruled paper.
fn clean_reply_for_paper(raw: &str) -> String {
    let mut trimmed = raw.trim();
    if trimmed.starts_with('>') && trimmed.contains("Reasoning:") {
        let mut out = Vec::new();
        let mut in_quote = true;
        for line in trimmed.lines() {
            let l = line.trim_start();
            if in_quote {
                if l.starts_with('>') || l.is_empty() {
                    continue;
                }
                in_quote = false;
            }
            out.push(line);
        }
        let joined = out.join("\n").trim().to_string();
        if !joined.is_empty() {
            return strip_you_wrote_line(&joined);
        }
    }

    trimmed = trimmed.trim();
    strip_you_wrote_line(trimmed)
}

fn strip_you_wrote_line(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("you wrote:") {
        if let Some(pos) = s.find('\n') {
            let rest = s[pos + 1..].trim();
            if !rest.is_empty() {
                return rest.to_string();
            }
        }
    }

    s.to_string()
}

/// Tight-crops strokes to their bounding box (+ margin) and downscales cleanly if wide,
/// cutting vision OCR upload size by 8-15x for much faster and sharper handwriting recognition.
fn export_cropped_strokes_png(strokes: &[Stroke]) -> Result<Vec<u8>, String> {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for s in strokes {
        for &(x, y, t) in &s.points {
            let r = (t / 2).max(2);
            min_x = min_x.min(x - r);
            min_y = min_y.min(y - r);
            max_x = max_x.max(x + r);
            max_y = max_y.max(y + r);
        }
    }

    if min_x > max_x || min_y > max_y {
        return Err("No ink points to export".to_string());
    }
    let pad = 32;
    let raw_w = ((max_x - min_x) + pad * 2).max(200);
    let raw_h = ((max_y - min_y) + pad * 2).max(120);
    let max_dim = 960.0f32;
    let scale = if raw_w as f32 > max_dim || raw_h as f32 > max_dim {
        (max_dim / raw_w as f32).min(max_dim / raw_h as f32)
    } else {
        1.0
    };
    let out_w = ((raw_w as f32 * scale).round() as usize).max(120);
    let out_h = ((raw_h as f32 * scale).round() as usize).max(80);
    let mut clean = Canvas::new(out_w, out_h);
    let ox = min_x - pad;
    let oy = min_y - pad;
    for s in strokes {
        if s.points.is_empty() {
            continue;
        }
        if s.points.len() == 1 {
            let (x, y, t) = s.points[0];
            let sx = ((x - ox) as f32 * scale).round() as i32;
            let sy = ((y - oy) as f32 * scale).round() as i32;
            let st = ((t as f32 * scale).round() as i32).max(2);
            clean.fill_circle(sx, sy, (st / 2).max(1), BLACK);
            continue;
        }
        for pair in s.points.windows(2) {
            let (x0, y0, _) = pair[0];
            let (x1, y1, t1) = pair[1];
            let sx0 = ((x0 - ox) as f32 * scale).round() as i32;
            let sy0 = ((y0 - oy) as f32 * scale).round() as i32;
            let sx1 = ((x1 - ox) as f32 * scale).round() as i32;
            let sy1 = ((y1 - oy) as f32 * scale).round() as i32;
            let st = ((t1 as f32 * scale).round() as i32).max(2);
            clean.draw_thick_line(sx0, sy0, sx1, sy1, st, BLACK);
        }
    }

    clean.encode_png()
}

/// Composites an inline Paper attachment (PDF page / image / doc) together with overlapping
/// user stylus strokes so Hermes sees both the document and the user's circles/notes on top.
fn export_paper_markup_composite_png(
    strokes: &[Stroke],
    card_world: Rect,
    img: &Canvas,
) -> Result<Vec<u8>, String> {
    let mut min_x = card_world.x;
    let mut min_y = card_world.y;
    let mut max_x = card_world.x + card_world.w;
    let mut max_y = card_world.y + card_world.h;
    for s in strokes {
        for &(x, y, t) in &s.points {
            let r = (t / 2).max(2);
            min_x = min_x.min(x - r);
            min_y = min_y.min(y - r);
            max_x = max_x.max(x + r);
            max_y = max_y.max(y + r);
        }
    }

    let pad = 28;
    let raw_w = ((max_x - min_x) + pad * 2).max(320);
    let raw_h = ((max_y - min_y) + pad * 2).max(240);
    let max_dim = 1024.0f32;
    let scale = if raw_w as f32 > max_dim || raw_h as f32 > max_dim {
        (max_dim / raw_w as f32).min(max_dim / raw_h as f32)
    } else {
        1.0
    };
    let out_w = ((raw_w as f32 * scale).round() as usize).max(160);
    let out_h = ((raw_h as f32 * scale).round() as usize).max(120);
    let mut comp = Canvas::new(out_w, out_h);
    let ox = min_x - pad;
    let oy = min_y - pad;

    // Blit the document/image inside its gallery region (above the 52px quiet caption footer)
    let footer_h = 52;
    let body_x = card_world.x + 8;
    let body_y = card_world.y + 8;
    let body_w = (card_world.w - 16).max(1);
    let body_h = (card_world.h - footer_h - 16).max(1);
    let fit = (body_w as f32 / img.width.max(1) as f32).min(body_h as f32 / img.height.max(1) as f32);
    let fit_w = (img.width as f32 * fit).round() as i32;
    let fit_h = (img.height as f32 * fit).round() as i32;
    let img_wx = body_x + (body_w - fit_w) / 2;
    let img_wy = body_y + (body_h - fit_h) / 2;

    let dest = Rect::new(
        ((img_wx - ox) as f32 * scale).round() as i32,
        ((img_wy - oy) as f32 * scale).round() as i32,
        ((fit_w as f32 * scale).round() as i32).max(1),
        ((fit_h as f32 * scale).round() as i32).max(1),
    );
    let full_clip = Rect::new(0, 0, out_w as i32, out_h as i32);
    comp.blit_scaled_clipped_gray(img, dest, full_clip);

    // Draw user stylus markup strokes crisply on top
    for s in strokes {
        if s.points.is_empty() {
            continue;
        }
        if s.points.len() == 1 {
            let (x, y, t) = s.points[0];
            let sx = ((x - ox) as f32 * scale).round() as i32;
            let sy = ((y - oy) as f32 * scale).round() as i32;
            let st = ((t as f32 * scale).round() as i32).max(2);
            comp.fill_circle(sx, sy, (st / 2).max(1), BLACK);
            continue;
        }
        for pair in s.points.windows(2) {
            let (x0, y0, _) = pair[0];
            let (x1, y1, t1) = pair[1];
            let sx0 = ((x0 - ox) as f32 * scale).round() as i32;
            let sy0 = ((y0 - oy) as f32 * scale).round() as i32;
            let sx1 = ((x1 - ox) as f32 * scale).round() as i32;
            let sy1 = ((y1 - oy) as f32 * scale).round() as i32;
            let st = ((t1 as f32 * scale).round() as i32).max(2);
            comp.draw_thick_line(sx0, sy0, sx1, sy1, st, BLACK);
        }
    }

    comp.encode_png()
}

/// Keys above the page on the Paper screen.
const PAPER_KEYS: i32 = 7;

/// Where the title starts on a strip with a key on its left.
const STRIP_TEXT_LEFT: i32 = 266;

/// Characters of a message the bottom bar shows at once.
const TOAST_WINDOW_CHARS: usize = 66;

/// The part of a long message the bottom bar shows at `offset`, cut between words.
/// The bar moves on by less than a window, so a word left out here is whole in its neighbour.
pub(crate) fn toast_window(text: &str, offset: usize, window: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= window {
        return text.to_string();
    }
    let mut start = offset.min(chars.len() - window);
    let mut end = start + window;
    if start > 0 && !chars[start - 1].is_whitespace() {
        if let Some(gap) = chars[start..end].iter().position(|c| c.is_whitespace()) {
            start += gap;
        }
    }
    if end < chars.len() && !chars[end].is_whitespace() {
        if let Some(gap) = chars[start..end].iter().rposition(|c| c.is_whitespace()).filter(|g| *g > 0) {
            end = start + gap;
        }
    }
    let shown: String = chars[start..end].iter().collect();
    let head = if start > 0 { "…" } else { "" };
    let tail = if end < chars.len() { "…" } else { "" };
    format!("{head}{}{tail}", shown.trim())
}

fn draw_stroke_view(
    canvas: &mut Canvas,
    crect: Rect,
    stroke: &Stroke,
    view: CanvasView,
    override_color: Option<u8>,
) {
    let color = override_color.unwrap_or(stroke.color);
    if stroke.points.is_empty() {
        return;
    }
    if stroke.points.len() == 1 {
        let (wx, wy, t) = stroke.points[0];
        let (sx, sy) = view.world_to_screen(crect, wx, wy);
        let st = ((t as f32) * view.zoom).round().max(2.0) as i32;
        canvas.fill_circle_clipped(sx, sy, (st / 2).max(1), color, crect);
        return;
    }
    for pair in stroke.points.windows(2) {
        let (wx0, wy0, _) = pair[0];
        let (wx1, wy1, t1) = pair[1];
        let (sx0, sy0) = view.world_to_screen(crect, wx0, wy0);
        let (sx1, sy1) = view.world_to_screen(crect, wx1, wy1);
        let st = ((t1 as f32) * view.zoom).round().max(2.0) as i32;
        canvas.draw_thick_line_clipped(sx0, sy0, sx1, sy1, st, color, crect);
    }
}

fn draw_stroke_on(canvas: &mut Canvas, crect: Rect, stroke: &Stroke, override_color: Option<u8>) {
    let color = override_color.unwrap_or(stroke.color);
    if stroke.points.is_empty() {
        return;
    }
    if stroke.points.len() == 1 {
        let (x, y, t) = stroke.points[0];
        canvas.fill_circle(crect.x + x, crect.y + y, (t / 2).max(1), color);
        return;
    }
    for pair in stroke.points.windows(2) {
        let (x0, y0, _) = pair[0];
        let (x1, y1, t1) = pair[1];
        canvas.draw_thick_line(crect.x + x0, crect.y + y0, crect.x + x1, crect.y + y1, t1, color);
    }
}

/// Never leak IPv4/IPv6 addresses, Tailscale .ts.net domains, URLs, ports, or tokens in the Host dropdown UI.
pub fn sanitize_public_host_info(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    if lower.contains("://")
        || lower.contains(':')
        || lower.contains('/')
        || lower.contains('.')
        || lower == "localhost"
    {
        return None;
    }
    Some(s.to_string())
}

fn dist_sq_point_to_segment(px: i32, py: i32, x0: i32, y0: i32, x1: i32, y1: i32) -> i32 {
    let dx = (x1 - x0) as f32;
    let dy = (y1 - y0) as f32;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1.0 {
        return (px - x0).pow(2) + (py - y0).pow(2);
    }
    let t = ((((px - x0) as f32) * dx + ((py - y0) as f32) * dy) / len_sq).clamp(0.0, 1.0);
    let proj_x = x0 as f32 + t * dx;
    let proj_y = y0 as f32 + t * dy;
    let ex = px as f32 - proj_x;
    let ey = py as f32 - proj_y;
    (ex * ex + ey * ey).round() as i32
}

fn stroke_hits_point(s: &Stroke, cx: i32, cy: i32, r2: i32) -> bool {
    if s.points.is_empty() {
        return false;
    }
    if s.points.len() == 1 {
        let (px, py, _) = s.points[0];
        return (px - cx).pow(2) + (py - cy).pow(2) <= r2;
    }
    s.points
        .windows(2)
        .any(|w| dist_sq_point_to_segment(cx, cy, w[0].0, w[0].1, w[1].0, w[1].1) <= r2)
}

/// Builds a razor-sharp geometric wireframe stroke for the Builder shape tools.
pub fn build_shape_stroke(tool: BuilderTool, x0: i32, y0: i32, x1: i32, y1: i32) -> Option<Stroke> {
    let dx = x1 - x0;
    let dy = y1 - y0;
    if dx.abs() < 18 && dy.abs() < 18 {
        return None;
    }
    let w = 6;
    match tool {
        BuilderTool::Box => {
            let l = x0.min(x1);
            let r = x0.max(x1);
            let t = y0.min(y1);
            let b = y0.max(y1);
            Some(Stroke {
                color: BLACK,
                points: vec![(l, t, w), (r, t, w), (r, b, w), (l, b, w), (l, t, w)],
            })
        }
        BuilderTool::Split2 => {
            let l = x0.min(x1);
            let r = x0.max(x1);
            let t = y0.min(y1);
            let b = y0.max(y1);
            let mid = (l + r) / 2;
            Some(Stroke {
                color: BLACK,
                points: vec![
                    (l, t, w),
                    (r, t, w),
                    (r, b, w),
                    (l, b, w),
                    (l, t, w),
                    (mid, t, w),
                    (mid, b, w),
                ],
            })
        }
        BuilderTool::Line => {
            // Auto-snap cleanly to exact horizontal or vertical within ~14 degrees
            let (ex, ey) = if dy.abs() * 4 < dx.abs() {
                (x1, y0)
            } else if dx.abs() * 4 < dy.abs() {
                (x0, y1)
            } else {
                (x1, y1)
            };
            Some(Stroke {
                color: BLACK,
                points: vec![(x0, y0, w), (ex, ey, w)],
            })
        }
        BuilderTool::Circle => {
            let cx = (x0 + x1) as f32 * 0.5;
            let cy = (y0 + y1) as f32 * 0.5;
            let rx = ((x1 - x0).abs() as f32 * 0.5).max(12.0);
            let ry = ((y1 - y0).abs() as f32 * 0.5).max(12.0);
            let steps = 36;
            let mut pts = Vec::with_capacity(steps + 1);
            for i in 0..=steps {
                let ang = (i as f32 / steps as f32) * std::f32::consts::TAU;
                let px = (cx + rx * ang.cos()).round() as i32;
                let py = (cy + ry * ang.sin()).round() as i32;
                pts.push((px, py, w));
            }
            Some(Stroke { color: BLACK, points: pts })
        }
        BuilderTool::Pen | BuilderTool::Label | BuilderTool::Erase => None,
    }
}

/// Converts a 0-based column index into Excel column letters (0 -> "A", 25 -> "Z", 26 -> "AA").
pub fn col_index_to_letters(idx: usize) -> String {
    let mut n = idx + 1;
    let mut out = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        out.insert(0, char::from(b'A' + rem as u8));
        n = (n - 1) / 26;
    }
    if out.is_empty() { "A".to_string() } else { out }
}

/// Formats numeric spreadsheet values in clean accounting style (thousand commas, parentheses for negatives).
pub fn format_accounting_cell(raw: &str) -> (String, bool) {
    let s = raw.trim();
    if s.is_empty() {
        return (String::new(), false);
    }
    if let Ok(v) = s.parse::<f64>() {
        if !v.is_finite() {
            return (s.to_string(), false);
        }
        let neg = v < 0.0;
        let abs = v.abs();
        let rounded_int = (abs - abs.round()).abs() < 1e-6;
        let formatted_abs = if rounded_int {
            add_thousands_commas(&format!("{}", abs.round() as i64))
        } else {
            let full = format!("{abs:.2}");
            if let Some((whole, frac)) = full.split_once('.') {
                format!("{}.{frac}", add_thousands_commas(whole))
            } else {
                add_thousands_commas(&full)
            }
        };
        let out = if neg {
            format!("({formatted_abs})")
        } else {
            formatted_abs
        };
        return (out, true);
    }
    (s.to_string(), false)
}

fn add_thousands_commas(digits: &str) -> String {
    let chars: Vec<char> = digits.chars().collect();
    let mut out = String::with_capacity(chars.len() + chars.len() / 3);
    for (i, ch) in chars.iter().enumerate() {
        if i > 0 && (chars.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*ch);
    }
    out
}

fn home_art_path(cfg_path: &Path) -> PathBuf {
    cfg_path
        .parent()
        .unwrap_or_else(|| Path::new("/mnt/us/hermes-shell"))
        .join("home-art.png")
}

fn load_home_art(cfg_path: &Path) -> Option<Canvas> {
    let custom = home_art_path(cfg_path);
    if let Ok(bytes) = std::fs::read(&custom) {
        if let Ok(img) = Canvas::decode_image(&bytes) {
            return Some(img);
        }
    }
    Canvas::decode_image(HOME_ART_PNG).ok()
}
