use crate::bridge::{ArtworkMeta, BridgeClient, BuilderPageSummary, SessionSummary};
use crate::config::{
    adjust_frontlight, frontlight_percent, read_battery_percent, read_clock_hhmm, read_frontlight,
    read_wifi_radio, set_wifi_radio, write_frontlight, ShellConfig,
};
use crate::fb::{
    Canvas, Display, Rect, Waveform, BLACK, DARK_GRAY, LIGHT_BG, MID_GRAY, RULE_GRAY, WHITE,
};
use crate::font::Fonts;
use crate::input::{InputEvent, PenTool};
use crate::keyboard::{KeyboardAction, OnScreenKeyboard};
use crate::storage::{LocalStore, OutboxItem, OutboxKind, PaperReply};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Paper,
    Builder,
    BuilderPages,
    BuilderCode,
    Art,
    ChatList,
    ChatView,
    Reply,
    Gallery,
    Outbox,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitAction {
    None,
    LaunchKoreader,
    ExitToKindle,
    Reboot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stroke {
    pub points: Vec<(i32, i32, i32)>, // (canvas_x, canvas_y, thickness)
    pub color: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct BrushSpec {
    pub label: &'static str,
    pub base_size: i32,
    pub color: u8,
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
        self.pan_y = (cy_world - (crect.h as f32 * 0.5) / new_zoom).clamp(-600.0, 9000.0);
    }

    pub fn pan_by_screen(&mut self, dx: i32, dy: i32) {
        self.pan_x = (self.pan_x - dx as f32 / self.zoom).clamp(-1200.0, 3200.0);
        self.pan_y = (self.pan_y - dy as f32 / self.zoom).clamp(-600.0, 9000.0);
    }
}

pub const ART_BRUSHES: [BrushSpec; 5] = [
    BrushSpec { label: "Fine", base_size: 5, color: BLACK },
    BrushSpec { label: "Med", base_size: 10, color: BLACK },
    BrushSpec { label: "Bold", base_size: 18, color: BLACK },
    BrushSpec { label: "Shade", base_size: 26, color: MID_GRAY },
    BrushSpec { label: "White", base_size: 18, color: WHITE },
];

#[derive(Debug, Clone, Copy)]
pub enum KeyboardTarget {
    PaperType,
    BuilderPrompt,
    BuilderSaveName,
    ArtPrompt,
    SettingBridgeUrl,
    SettingOnyxUrl,
    SettingLanUrl,
    SettingRemoteKey,
}

#[derive(Debug, Clone)]
struct HitButton {
    rect: Rect,
    action: BtnAction,
}

#[derive(Debug, Clone)]
enum BtnAction {
    GoHome,
    OpenNewPaper,
    OpenCurrentPage,
    OpenArtStudio,
    OpenChatHistory,
    OpenSettings,
    LaunchKoreader,
    // Paper
    PaperNew,
    PaperUndo,
    PaperClear,
    PaperChat,
    PaperType,
    PaperSend,
    PaperReplyExpand,
    // Builder (dedicated HTML studio)
    BuilderNewPage,
    BuilderUndo,
    BuilderClear,
    BuilderOpenCode,
    BuilderRefresh,
    BuilderPrompt,
    BuilderApply,
    BuilderOpenPages,
    BuilderSaveCurrent,
    BuilderSelectPage(String),
    BuilderDeletePage(String),
    BuilderBackToCanvas,
    CodeScrollUp,
    CodeScrollDown,
    // Art
    ArtNew,
    ArtCycleBrush,
    ArtUndo,
    ArtClear,
    ArtPrompt,
    ArtEdit,
    ArtMake,
    ArtGallery,
    ArtRefresh,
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
    // Settings & Hardware
    ToggleHost,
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

pub struct App {
    pub cfg: ShellConfig,
    pub cfg_path: PathBuf,
    pub store: LocalStore,
    pub fonts: Fonts,
    pub bridge: BridgeClient,
    pub screen: Screen,
    pub exit_action: ExitAction,

    pub bridge_status: String,
    pub toast: Option<(String, Instant)>,

    // Hardware sleep state
    pub sleeping: bool,
    saved_frontlight: (i32, i32),

    // Offline outbox
    pub outbox_items: Vec<OutboxItem>,

    // Paper (pure writing & persistent stacked cursive Hermes replies)
    pub paper_strokes: Vec<Stroke>,
    pub paper_sent_count: usize,
    pub paper_replies: Vec<PaperReply>,
    pub paper_view: CanvasView,
    active_paper_stroke: Option<Stroke>,
    pending_pen_dirty: Option<Rect>,
    drafts_dirty_at: Option<Instant>,

    // Dedicated HTML Builder state (separate from Paper!)
    pub live_title: String,
    pub live_revision: String,
    pub live_image: Option<Canvas>,
    pub live_html_source: String,
    pub builder_strokes: Vec<Stroke>,
    pub builder_view: CanvasView,
    active_builder_stroke: Option<Stroke>,
    pub builder_pages: Vec<BuilderPageSummary>,
    pub builder_active_page_id: Option<String>,
    pub code_scroll: usize,

    // Art Studio state
    pub art_meta: Option<ArtworkMeta>,
    pub art_image: Option<Canvas>,
    pub art_history: Vec<ArtworkMeta>,
    pub art_strokes: Vec<Stroke>,
    active_art_stroke: Option<Stroke>,

    // Chat / Reply viewer state
    pub sessions: Vec<SessionSummary>,
    pub viewer_title: String,
    pub viewer_text: String,
    pub viewer_scroll: usize,
    pub viewer_session_id: String,
    pub reply_page_updated: bool,

    // On-screen keyboard overlay
    pub keyboard: Option<(OnScreenKeyboard, KeyboardTarget)>,

    // Dynamic layout hitboxes for current rendered frame
    buttons: Vec<HitButton>,
    canvas_rect: Rect,
}

impl App {
    pub fn new(cfg: ShellConfig, cfg_path: PathBuf) -> Self {
        let store_root = cfg_path
            .parent()
            .unwrap_or_else(|| Path::new("/mnt/us/hermes-shell"))
            .to_path_buf();
        let store = LocalStore::new(store_root);
        let paper_strokes = store.load_strokes("paper");
        let paper_replies = store.load_paper_replies();
        let builder_strokes = store.load_strokes("builder");
        let art_strokes = store.load_strokes("art");
        let (live_title, live_revision, live_image) = store.load_cached_live();
        let live_html_source = store.load_cached_html();
        let (art_meta, art_image) = store.load_cached_art();
        let outbox_items = store.list_outbox();
        let bridge_status = if cfg.air_gap {
            "Air-Gapped".to_string()
        } else {
            "Checking…".to_string()
        };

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
            sleeping: false,
            saved_frontlight: (0, 0),
            outbox_items,
            paper_sent_count: if !paper_replies.is_empty() { paper_strokes.len() } else { 0 },
            paper_strokes,
            paper_replies,
            paper_view: CanvasView::default(),
            active_paper_stroke: None,
            pending_pen_dirty: None,
            drafts_dirty_at: None,
            live_title,
            live_revision,
            live_image,
            live_html_source,
            builder_strokes,
            builder_view: CanvasView::default(),
            active_builder_stroke: None,
            builder_pages: Vec::new(),
            builder_active_page_id: None,
            code_scroll: 0,
            art_meta,
            art_image,
            art_history: Vec::new(),
            art_strokes,
            active_art_stroke: None,
            sessions: Vec::new(),
            viewer_title: String::new(),
            viewer_text: String::new(),
            viewer_scroll: 0,
            viewer_session_id: String::new(),
            reply_page_updated: false,
            keyboard: None,
            buttons: Vec::new(),
            canvas_rect: Rect::new(0, 240, 1860, 2240),
        }
    }

    pub fn save_cfg(&self) {
        let _ = self.cfg.save(&self.cfg_path);
    }

    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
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
            "art_strokes": self.art_strokes.len(),
            "has_html_page": self.live_image.is_some(),
            "has_artwork": self.art_image.is_some(),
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
            Ok(_) => self.bridge_status = "Online".to_string(),
            Err(_) => self.bridge_status = "Offline".to_string(),
        }
    }

    pub fn enter_sleep(&mut self, display: &mut Display) {
        self.flush_all_drafts();
        self.saved_frontlight = read_frontlight();
        write_frontlight(0, 0);
        self.sleeping = true;
        self.keyboard = None;
        self.draw_sleep_cover(display);
    }

    pub fn wake_from_sleep(&mut self, display: &mut Display) {
        self.sleeping = false;
        write_frontlight(self.saved_frontlight.0, self.saved_frontlight.1);
        self.render(display, Waveform::Gc16Full);
    }

    fn draw_sleep_cover(&mut self, display: &mut Display) {
        self.buttons.clear();
        let w = display.width();
        let h = display.height();
        display.canvas.clear(WHITE);

        let clock = read_clock_hhmm();
        let batt = read_battery_percent()
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "Scribe".to_string());
        let mode_note = if self.cfg.air_gap {
            "Air-Gapped"
        } else {
            self.bridge_status.as_str()
        };

        if let Some(ref art) = self.art_image {
            let art_rect = Rect::new(0, 0, w, h - 200);
            display.canvas.blit_fit_gray(art, art_rect, true);
            display.canvas.fill_rect(Rect::new(0, h - 200, w, 200), WHITE);
            display.canvas.fill_rect(Rect::new(0, h - 200, w, 4), BLACK);
            let title = self
                .art_meta
                .as_ref()
                .filter(|m| !m.title.is_empty())
                .map(|m| m.title.as_str())
                .unwrap_or("Hermes Art Studio");
            self.fonts.draw_centered(
                &mut display.canvas,
                w / 2,
                h - 134,
                title,
                38.0,
                true,
                BLACK,
                Some(w - 120),
            );
            let sub = format!("{clock}  ·  {batt}  ·  {mode_note}  ·  Press power button to wake");
            self.fonts.draw_centered(
                &mut display.canvas,
                w / 2,
                h - 68,
                &sub,
                26.0,
                false,
                DARK_GRAY,
                Some(w - 120),
            );
        } else {
            // Calm Swiss minimalist typographic sleep cover
            display.canvas.fill_rounded_rect(
                Rect::new(72, 72, w - 144, h - 144),
                24,
                WHITE,
                Some((4, BLACK)),
            );
            self.fonts.draw_centered(
                &mut display.canvas,
                w / 2,
                h / 2 - 140,
                "HERMES",
                96.0,
                true,
                BLACK,
                Some(w - 240),
            );
            display.canvas.fill_rect(Rect::new(w / 2 - 120, h / 2 - 44, 240, 4), BLACK);
            let status_line = if self.outbox_items.is_empty() {
                format!("{clock}  ·  {batt}  ·  {mode_note}")
            } else {
                format!(
                    "{clock}  ·  {batt}  ·  {mode_note}  ·  {} queued offline",
                    self.outbox_items.len()
                )
            };
            self.fonts.draw_centered(
                &mut display.canvas,
                w / 2,
                h / 2 + 28,
                &status_line,
                32.0,
                false,
                DARK_GRAY,
                Some(w - 240),
            );
            self.fonts.draw_centered(
                &mut display.canvas,
                w / 2,
                h - 180,
                "Sleeping  ·  Press power button to wake",
                28.0,
                false,
                MID_GRAY,
                Some(w - 240),
            );
        }

        display.flush_full(Waveform::Gc16Full);
    }

    // ---- Rendering --------------------------------------------------------

    pub fn render(&mut self, display: &mut Display, waveform: Waveform) {
        self.buttons.clear();
        let w = display.width();
        let h = display.height();
        display.canvas.clear(WHITE);

        match self.screen {
            Screen::Home => self.draw_home(&mut display.canvas, w, h),
            Screen::Paper => self.draw_paper(&mut display.canvas, w, h),
            Screen::Builder => self.draw_builder(&mut display.canvas, w, h),
            Screen::BuilderPages => self.draw_builder_pages(&mut display.canvas, w, h),
            Screen::BuilderCode => self.draw_builder_code(&mut display.canvas, w, h),
            Screen::Art => self.draw_art(&mut display.canvas, w, h),
            Screen::ChatList => self.draw_chat_list(&mut display.canvas, w, h),
            Screen::ChatView => self.draw_text_viewer(&mut display.canvas, w, h, false),
            Screen::Reply => self.draw_text_viewer(&mut display.canvas, w, h, true),
            Screen::Gallery => self.draw_gallery(&mut display.canvas, w, h),
            Screen::Outbox => self.draw_outbox(&mut display.canvas, w, h),
            Screen::Settings => self.draw_settings(&mut display.canvas, w, h),
        }

        if let Some((ref mut kb, _)) = self.keyboard {
            kb.draw(&mut display.canvas, &self.fonts);
        } else if let Some((ref msg, ts)) = self.toast {
            if ts.elapsed().as_secs() < 5 {
                let tw = (w - 160).min(1200);
                let tr = Rect::new((w - tw) / 2, h - 168, tw, 96);
                display.canvas.fill_rounded_rect(tr, 16, BLACK, None);
                self.fonts.draw_centered(
                    &mut display.canvas,
                    tr.x + tr.w / 2,
                    tr.y + tr.h / 2,
                    msg,
                    30.0,
                    true,
                    WHITE,
                    Some(tr.w - 48),
                );
            } else {
                self.toast = None;
            }
        }

        display.flush_full(waveform);
    }

    fn draw_busy_banner(&self, display: &mut Display, text: &str) {
        let w = display.width();
        let h = display.height();
        let bw = 1120;
        let bh = 150;
        let rect = Rect::new((w - bw) / 2, (h - bh) / 2, bw, bh);
        display.canvas.fill_rounded_rect(rect, 18, WHITE, Some((5, BLACK)));
        self.fonts.draw_centered(
            &mut display.canvas,
            rect.x + rect.w / 2,
            rect.y + rect.h / 2,
            text,
            34.0,
            true,
            BLACK,
            Some(rect.w - 60),
        );
        display.flush(rect, Waveform::Du);
    }

    fn draw_button(&mut self, canvas: &mut Canvas, rect: Rect, label: &str, primary: bool, action: BtnAction) {
        let (fill, fg) = if primary { (BLACK, WHITE) } else { (WHITE, BLACK) };
        canvas.fill_rounded_rect(rect, 12, fill, Some((3, BLACK)));
        self.fonts.draw_centered(
            canvas,
            rect.x + rect.w / 2,
            rect.y + rect.h / 2,
            label,
            30.0,
            true,
            fg,
            Some(rect.w - 20),
        );
        self.buttons.push(HitButton { rect, action });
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
        canvas.fill_rect(Rect::new(0, 0, w, header_h), WHITE);
        canvas.fill_rect(Rect::new(0, header_h - 3, w, 3), BLACK);

        let mut text_left = 44;
        if let Some((lbl, act)) = left_label {
            let r = Rect::new(28, 22, 210, 82);
            self.draw_button(canvas, r, lbl, false, act);
            text_left = 266;
        }
        let mut text_right = w - 44;
        if let Some((lbl, act)) = right_label {
            let r = Rect::new(w - 258, 22, 230, 82);
            self.draw_button(canvas, r, lbl, false, act);
            text_right = w - 280;
        }

        let avail_w = (text_right - text_left).max(200);
        self.fonts.draw_text(canvas, text_left, 20, title, 40.0, true, BLACK, Some(avail_w));
        self.fonts.draw_text(canvas, text_left, 72, subtitle, 25.0, false, DARK_GRAY, Some(avail_w));
        header_h
    }

    fn draw_home(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let clock = read_clock_hhmm();
        let batt = read_battery_percent()
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "Scribe".to_string());
        let host = self.cfg.active_host_label();
        let status_label = if self.cfg.air_gap {
            "Air-Gapped".to_string()
        } else {
            format!("{host} {}", self.bridge_status)
        };
        let sub = format!("{clock}  ·  {batt}  ·  {status_label}");
        let top = self.draw_header(canvas, w, None, "HERMES", &sub, Some(("Settings", BtnAction::OpenSettings)));
        // 1-tap Shatner <-> Onyx Hermes host switcher pill right beside Settings
        let host_pill = Rect::new(w - 576, 22, 300, 82);
        let host_lbl = format!("Host: {host}");
        self.draw_button(canvas, host_pill, &host_lbl, self.cfg.is_onyx(), BtnAction::ToggleHost);

        let pad = 56;
        let gap = 40;
        let card_w = (w - pad * 2 - gap) / 2;
        let card_h = 540;
        let start_y = top + 120;

        let cards: [(Rect, &str, &str, &str, bool, BtnAction); 4] = [
            (
                Rect::new(pad, start_y, card_w, card_h),
                "01",
                "New Paper",
                "Fresh sheet of paper.\nPick up your pen, write notes, and talk with Hermes.",
                true,
                BtnAction::OpenNewPaper,
            ),
            (
                Rect::new(pad + card_w + gap, start_y, card_w, card_h),
                "02",
                "Builder",
                "Build and edit live HTML pages with Hermes.\nSketch layouts or mark edits right on top.",
                false,
                BtnAction::OpenCurrentPage,
            ),
            (
                Rect::new(pad, start_y + card_h + gap, card_w, card_h),
                "03",
                "Art Studio",
                "Draw sketches, generate AI art, and edit images with your pen.",
                false,
                BtnAction::OpenArtStudio,
            ),
            (
                Rect::new(pad + card_w + gap, start_y + card_h + gap, card_w, card_h),
                "04",
                "Chat History",
                "Read past conversations with Hermes and pick up any thread.",
                false,
                BtnAction::OpenChatHistory,
            ),
        ];

        for (rect, badge, title, desc, primary, action) in cards {
            let (fill, border_w, fg, sub_fg) = if primary {
                (LIGHT_BG, 5, BLACK, DARK_GRAY)
            } else {
                (WHITE, 3, BLACK, DARK_GRAY)
            };
            canvas.fill_rounded_rect(rect, 22, fill, Some((border_w, BLACK)));
            self.fonts.draw_text(canvas, rect.x + 42, rect.y + 42, badge, 30.0, true, DARK_GRAY, Some(120));
            self.fonts.draw_text(canvas, rect.x + 42, rect.y + 116, title, 52.0, true, fg, Some(rect.w - 84));
            canvas.fill_rect(Rect::new(rect.x + 42, rect.y + 196, 110, 4), BLACK);
            let lines = self.fonts.wrap_lines(desc, 31.0, false, rect.w - 84);
            for (i, line) in lines.iter().take(5).enumerate() {
                self.fonts.draw_text(canvas, rect.x + 42, rect.y + 232 + i as i32 * 46, line, 31.0, false, sub_fg, Some(rect.w - 84));
            }
            self.buttons.push(HitButton { rect, action });
        }

        let footer_y = h - 220;

        // Contextual Air-Gap / Offline Outbox banner (only shown when relevant, keeping Home calm)
        let queued = self.outbox_items.len();
        if self.cfg.air_gap || queued > 0 {
            let bar_r = Rect::new(pad, footer_y - 210, w - pad * 2, 134);
            let fill = if self.cfg.air_gap { LIGHT_BG } else { WHITE };
            canvas.fill_rounded_rect(bar_r, 18, fill, Some((4, BLACK)));
            let headline = if self.cfg.air_gap && queued > 0 {
                format!("Air-Gap Mode Active  ·  {queued} queued offline")
            } else if self.cfg.air_gap {
                "Air-Gap Mode Active  ·  All network traffic blocked".to_string()
            } else if queued == 1 {
                "1 offline note queued in Outbox".to_string()
            } else {
                format!("{queued} offline notes queued in Outbox")
            };
            self.fonts.draw_text(
                canvas,
                bar_r.x + 36,
                bar_r.y + 48,
                &headline,
                31.0,
                true,
                BLACK,
                Some(bar_r.w - 520),
            );
            if queued > 0 {
                let view_r = Rect::new(bar_r.x + bar_r.w - 468, bar_r.y + 22, 204, 90);
                self.draw_button(canvas, view_r, "Outbox", false, BtnAction::OpenOutbox);
            }
            let right_r = Rect::new(bar_r.x + bar_r.w - 248, bar_r.y + 22, 224, 90);
            if self.cfg.air_gap {
                self.draw_button(canvas, right_r, "Go Online", true, BtnAction::ToggleAirGap);
            } else {
                self.draw_button(canvas, right_r, "Sync Now", true, BtnAction::SyncOutbox);
            }
        }

        // Clean bottom bar: 1-tap jump into KOReader for books
        canvas.fill_rect(Rect::new(pad, footer_y - 38, w - pad * 2, 2), RULE_GRAY);
        let books_rect = Rect::new(pad, footer_y, w - pad * 2, 134);
        canvas.fill_rounded_rect(books_rect, 18, WHITE, Some((3, BLACK)));
        self.fonts.draw_centered(
            canvas,
            books_rect.x + books_rect.w / 2,
            books_rect.y + books_rect.h / 2,
            "Read Books  (Open KOReader)",
            36.0,
            true,
            BLACK,
            Some(books_rect.w - 60),
        );
        self.buttons.push(HitButton { rect: books_rect, action: BtnAction::LaunchKoreader });
    }

    fn draw_paper(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let mode_str = if self.cfg.ruled_paper { "Ruled paper" } else { "Blank paper" };
        let strokes_str = if self.paper_strokes.is_empty() {
            "Ready".to_string()
        } else if self.paper_strokes.len() == 1 {
            "1 stroke".to_string()
        } else {
            format!("{} strokes", self.paper_strokes.len())
        };
        let sub = format!("{mode_str}  ·  {strokes_str}  ·  {}", self.bridge_status);
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            "Hermes Paper",
            &sub,
            Some(("Chat", BtnAction::PaperChat)),
        );

        let bar_h = 112;
        let bar_y = top + 8;
        let specs: [(&str, bool, BtnAction); 6] = [
            ("New Paper", false, BtnAction::PaperNew),
            ("Undo", false, BtnAction::PaperUndo),
            ("Clear", false, BtnAction::PaperClear),
            ("Chat", false, BtnAction::PaperChat),
            ("Type", false, BtnAction::PaperType),
            ("Send", true, BtnAction::PaperSend),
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
        let view = self.paper_view;
        self.paint_paper_canvas(canvas, crect, view);
        self.draw_paper_inline_replies(canvas, crect);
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

    fn paint_paper_canvas(&self, canvas: &mut Canvas, crect: Rect, view: CanvasView) {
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
        if self.paper_strokes.is_empty() && self.active_paper_stroke.is_none() && self.paper_replies.is_empty() {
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
        for s in &self.paper_strokes {
            draw_stroke_view(canvas, crect, s, view, None);
        }
        if let Some(ref s) = self.active_paper_stroke {
            draw_stroke_view(canvas, crect, s, view, None);
        }
    }

    fn reply_snapped_start_y(desired_wy: i32) -> i32 {
        let line_step = 84;
        let first_rule_wy = 110;
        let desired = desired_wy.max(first_rule_wy);
        let offset_rules = ((desired - first_rule_wy).max(0) + line_step - 1) / line_step;
        first_rule_wy + offset_rules * line_step
    }

    fn reply_bottom_world_y(&self, reply: &PaperReply, crect: Rect) -> i32 {
        let line_step = 84;
        let start_rule = Self::reply_snapped_start_y(reply.start_y);
        let text_w_world = (crect.w - 152).max(200);
        let wrapped = self.fonts.wrap_script_lines(&reply.text, 48.0, text_w_world);
        // 1 line for "— Hermes" signature + wrapped lines
        start_rule + (1 + wrapped.len().max(1) as i32) * line_step
    }

    /// Renders ALL stacked Hermes replies onto the ruled paper in cursive fountain-pen handwriting,
    /// keeping every previous answer intact as you converse down the page.
    fn draw_paper_inline_replies(&mut self, canvas: &mut Canvas, crect: Rect) {
        if self.paper_replies.is_empty() {
            return;
        }
        let replies = self.paper_replies.clone();
        let view = self.paper_view;
        let line_step = 84;
        let font_sz = (48.0 * view.zoom).clamp(24.0, 96.0);
        let sig_sz = (38.0 * view.zoom).clamp(20.0, 76.0);
        let text_w_world = (crect.w - 152).max(200);
        let ink_color: u8 = 0x26;

        for reply in &replies {
            if reply.text.trim().is_empty() {
                continue;
            }
            let mut rule_wy = Self::reply_snapped_start_y(reply.start_y);
            let wrapped = self.fonts.wrap_script_lines(&reply.text, 48.0, text_w_world);

            let (sig_sx, sig_sy) = view.world_to_screen(crect, 72, rule_wy - 54);
            if sig_sy >= crect.y - 10 && sig_sy < crect.y + crect.h - 40 {
                let host = if reply.host.is_empty() {
                    self.cfg.active_host_label()
                } else {
                    reply.host.as_str()
                };
                let sig_label = format!("— Hermes ({host})");
                self.fonts.draw_script_text(
                    canvas,
                    sig_sx,
                    sig_sy,
                    &sig_label,
                    sig_sz,
                    DARK_GRAY,
                    Some((crect.w - sig_sx - 32).max(120)),
                );
            }
            rule_wy += line_step;

            for (i, line) in wrapped.iter().enumerate() {
                let wy = rule_wy + i as i32 * line_step;
                let (sx, sy) = view.world_to_screen(crect, 76, wy - 58);
                if sy < crect.y - 16 {
                    continue;
                }
                if sy > crect.y + crect.h - 104 {
                    break;
                }
                self.fonts.draw_script_text(
                    canvas,
                    sx,
                    sy,
                    line,
                    font_sz,
                    ink_color,
                    Some((crect.w - sx - 32).max(120)),
                );
            }
        }

        // Subtle bottom-right "Full" pill to open the complete scrollable thread view
        let btn_y = crect.y + crect.h - 92;
        let fr = Rect::new(crect.w - 206, btn_y, 164, 68);
        self.draw_button(canvas, fr, "Full", false, BtnAction::PaperReplyExpand);
    }

    fn draw_builder(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let title = if self.live_image.is_some() && !self.live_title.is_empty() {
            self.live_title.clone()
        } else {
            "HTML Builder".to_string()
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
        let sub = format!("{state_str}  ·  {markup_str}  ·  {}", self.bridge_status);
        let pages_lbl = if self.builder_pages.is_empty() {
            "Pages".to_string()
        } else {
            format!("Pages ({})", self.builder_pages.len())
        };
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            &title,
            &sub,
            Some((pages_lbl.as_str(), BtnAction::BuilderOpenPages)),
        );

        let bar_h = 112;
        let bar_y = top + 8;
        let action_lbl = if self.live_image.is_some() { "Apply" } else { "Build" };
        let specs: [(&str, bool, BtnAction); 7] = [
            ("New Page", false, BtnAction::BuilderNewPage),
            ("Undo", false, BtnAction::BuilderUndo),
            ("Clear", false, BtnAction::BuilderClear),
            ("Code", false, BtnAction::BuilderOpenCode),
            ("Refresh", false, BtnAction::BuilderRefresh),
            ("Prompt", false, BtnAction::BuilderPrompt),
            (action_lbl, true, BtnAction::BuilderApply),
        ];
        let pad_x = 18;
        let gap = 12;
        let btn_w = (w - pad_x * 2 - gap * 6) / 7;
        for (i, (lbl, prim, act)) in specs.into_iter().enumerate() {
            let r = Rect::new(pad_x + i as i32 * (btn_w + gap), bar_y, btn_w, bar_h - 16);
            self.draw_button(canvas, r, lbl, prim, act);
        }

        let div_y = bar_y + bar_h - 4;
        canvas.fill_rect(Rect::new(0, div_y, w, 4), BLACK);

        let crect = Rect::new(0, div_y + 4, w, h - (div_y + 4));
        self.canvas_rect = crect;
        let view = self.builder_view;
        self.paint_builder_canvas(canvas, crect, view);
        self.draw_zoom_pill(canvas, crect, view);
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
            if self.builder_strokes.is_empty() && self.active_builder_stroke.is_none() {
                let box_r = Rect::new(crect.x + crect.w / 2 - 520, crect.y + 56, 1040, 86);
                canvas.fill_rounded_rect(box_r, 14, WHITE, Some((2, RULE_GRAY)));
                self.fonts.draw_centered(
                    canvas,
                    box_r.x + box_r.w / 2,
                    box_r.y + box_r.h / 2,
                    "Sketch a wireframe, drag to pan, or tap Prompt -> Build.",
                    27.0,
                    false,
                    DARK_GRAY,
                    Some(box_r.w - 40),
                );
            }
        }
        for s in &self.builder_strokes {
            draw_stroke_view(canvas, crect, s, view, None);
        }
        if let Some(ref s) = self.active_builder_stroke {
            draw_stroke_view(canvas, crect, s, view, None);
        }
    }

    fn draw_builder_pages(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let count = self.builder_pages.len();
        let sub = format!("{count} saved HTML page{}  ·  Tap any page to open", if count == 1 { "" } else { "s" });
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Builder", BtnAction::BuilderBackToCanvas)),
            "Builder Pages",
            &sub,
            Some(("Save Page", BtnAction::BuilderSaveCurrent)),
        );

        let pad = 44;
        let mut y = top + 30;

        // Prominent "+ New Blank Page" action at top
        let new_r = Rect::new(pad, y, w - pad * 2, 118);
        self.draw_button(canvas, new_r, "+  New Blank HTML Page  (Auto-saves current)", true, BtnAction::BuilderNewPage);
        y += 144;

        if self.builder_pages.is_empty() {
            self.fonts.draw_centered(
                canvas,
                w / 2,
                h / 2,
                "No saved pages yet. Build an HTML page and tap Save Current.",
                33.0,
                false,
                DARK_GRAY,
                Some(w - 120),
            );
            return;
        }

        let row_h = 142;
        let max_rows = ((h - y - 40) / (row_h + 18)).max(1) as usize;
        let items: Vec<BuilderPageSummary> = self.builder_pages.iter().take(max_rows).cloned().collect();
        let active_id = self.builder_active_page_id.clone();

        for pg in items {
            let is_active = active_id.as_deref() == Some(pg.id.as_str());
            let r = Rect::new(pad, y, w - pad * 2, row_h);
            let fill = if is_active { LIGHT_BG } else { WHITE };
            canvas.fill_rounded_rect(r, 16, fill, Some((if is_active { 5 } else { 3 }, BLACK)));

            let title = if pg.title.is_empty() { "Untitled Page".to_string() } else { pg.title.clone() };
            let badge = if is_active { "  [ACTIVE]" } else { "" };
            self.fonts.draw_text(
                canvas,
                r.x + 32,
                r.y + 28,
                &format!("{title}{badge}"),
                34.0,
                true,
                BLACK,
                Some(r.w - 460),
            );
            let kb = (pg.bytes as f32 / 1024.0).max(0.1);
            let date_part = pg.updated_at.get(..16).unwrap_or(&pg.updated_at).replace('T', " ");
            let meta = format!("{kb:.1} KB  ·  {date_part}");
            self.fonts.draw_text(canvas, r.x + 32, r.y + 82, &meta, 24.0, false, DARK_GRAY, Some(r.w - 460));

            let open_r = Rect::new(r.x + r.w - 412, r.y + 26, 186, 90);
            let del_r = Rect::new(r.x + r.w - 208, r.y + 26, 182, 90);
            self.draw_button(canvas, open_r, "Open", !is_active, BtnAction::BuilderSelectPage(pg.id.clone()));
            self.draw_button(canvas, del_r, "Delete", false, BtnAction::BuilderDeletePage(pg.id));
            y += row_h + 18;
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
            Some(("< Builder", BtnAction::BuilderBackToCanvas)),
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

    fn draw_art(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let title = self
            .art_meta
            .as_ref()
            .filter(|m| !m.title.is_empty())
            .map(|m| m.title.clone())
            .unwrap_or_else(|| "Hermes Art Studio".to_string());
        let brush = ART_BRUSHES[self.cfg.art_brush % ART_BRUSHES.len()];
        let state_str = if self.art_image.is_some() { "Artwork loaded" } else { "Blank canvas" };
        let stroke_lbl = if self.art_strokes.len() == 1 {
            "1 stroke".to_string()
        } else {
            format!("{} strokes", self.art_strokes.len())
        };
        let sub = format!("{state_str}  ·  Brush: {}  ·  {stroke_lbl}", brush.label);

        let top = self.draw_header(
            canvas,
            w,
            Some(("< Home", BtnAction::GoHome)),
            &title,
            &sub,
            Some(("Gallery", BtnAction::ArtGallery)),
        );

        let bar_h = 112;
        let bar_y = top + 8;
        let brush_lbl = format!("Brush: {}", brush.label);
        let specs: [(&str, bool, BtnAction); 7] = [
            ("New", false, BtnAction::ArtNew),
            (&brush_lbl, false, BtnAction::ArtCycleBrush),
            ("Undo", false, BtnAction::ArtUndo),
            ("Clear", false, BtnAction::ArtClear),
            ("Prompt", false, BtnAction::ArtPrompt),
            ("Edit Art", false, BtnAction::ArtEdit),
            ("Make Art", true, BtnAction::ArtMake),
        ];
        let pad_x = 18;
        let gap = 12;
        let btn_w = (w - pad_x * 2 - gap * 6) / 7;
        for (i, (lbl, prim, act)) in specs.into_iter().enumerate() {
            let r = Rect::new(pad_x + i as i32 * (btn_w + gap), bar_y, btn_w, bar_h - 16);
            self.draw_button(canvas, r, lbl, prim, act);
        }

        let div_y = bar_y + bar_h - 4;
        canvas.fill_rect(Rect::new(0, div_y, w, 4), BLACK);

        let crect = Rect::new(0, div_y + 4, w, h - (div_y + 4));
        self.canvas_rect = crect;
        self.paint_art_canvas(canvas, crect);
    }

    fn paint_art_canvas(&self, canvas: &mut Canvas, crect: Rect) {
        if let Some(ref img) = self.art_image {
            canvas.blit_fit_gray(img, crect, true);
        } else {
            canvas.fill_rect(crect, WHITE);
            if self.art_strokes.is_empty() && self.active_art_stroke.is_none() {
                self.fonts.draw_centered(
                    canvas,
                    crect.x + crect.w / 2,
                    crect.y + 62,
                    "Draw a sketch or tap Prompt, then tap Make Art.",
                    28.0,
                    false,
                    MID_GRAY,
                    Some(crect.w - 120),
                );
            }
        }
        for s in &self.art_strokes {
            draw_stroke_on(canvas, crect, s, None);
        }
        if let Some(ref s) = self.active_art_stroke {
            draw_stroke_on(canvas, crect, s, None);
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

    fn draw_gallery(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let top = self.draw_header(
            canvas,
            w,
            Some(("< Studio", BtnAction::OpenArtStudio)),
            "Art Studio Gallery",
            "Tap any previous artwork to load and edit it",
            Some(("Refresh", BtnAction::ArtRefresh)),
        );
        let pad = 44;
        let row_h = 138;
        let mut y = top + 30;
        if self.art_history.is_empty() {
            self.fonts.draw_centered(canvas, w / 2, h / 2, "No saved artworks yet.", 36.0, false, DARK_GRAY, Some(w - 120));
            return;
        }
        let max_rows = ((h - y - 40) / (row_h + 18)).max(1) as usize;
        let items: Vec<ArtworkMeta> = self.art_history.iter().take(max_rows).cloned().collect();
        for art in items {
            let r = Rect::new(pad, y, w - pad * 2, row_h);
            canvas.fill_rounded_rect(r, 14, WHITE, Some((3, BLACK)));
            let title = if art.title.is_empty() { art.id.clone() } else { art.title.clone() };
            self.fonts.draw_text(canvas, r.x + 32, r.y + 38, &title, 34.0, true, BLACK, Some(r.w - 64));
            self.buttons.push(HitButton { rect: r, action: BtnAction::SelectArtwork(art.id) });
            y += row_h + 18;
        }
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
            format!("{count} queued locally  ·  Tap Sync All when online")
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
        let row_h = 118;
        let row_gap = 18;
        let mut y = top + 28;

        // 0. Active Hermes Host (Shatner <-> Onyx-Hermes)
        {
            let r = Rect::new(pad, y, row_w, row_h);
            canvas.fill_rounded_rect(r, 14, LIGHT_BG, Some((4, BLACK)));
            let label = format!(
                "Active Hermes Host:  {}  ({})",
                self.cfg.active_host_label(),
                self.bridge_status
            );
            self.fonts.draw_text(canvas, r.x + 32, r.y + 40, &label, 30.0, true, BLACK, Some(r.w - 320));
            let br = Rect::new(r.x + r.w - 260, r.y + 16, 234, 86);
            let next_lbl = if self.cfg.is_onyx() { "Use Shatner" } else { "Use Onyx" };
            self.draw_button(canvas, br, next_lbl, true, BtnAction::ToggleHost);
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

        let rows: [(String, &str, BtnAction); 6] = [
            (format!("Shatner Bridge URL:  {}", self.cfg.bridge_url), "Edit", BtnAction::EditBridgeUrl),
            (format!("Onyx-Hermes URL:  {}", self.cfg.onyx_bridge_url), "Edit", BtnAction::EditOnyxUrl),
            (format!("Fallback LAN URL:  {}", self.cfg.lan_url), "Edit", BtnAction::EditLanUrl),
            (format!("Remote Key:  {key_masked}"), "Edit", BtnAction::EditRemoteKey),
            (format!("Paper Style:  {}", if self.cfg.ruled_paper { "Ruled Lines" } else { "Blank White" }), "Toggle", BtnAction::ToggleRuled),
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

        // Device Power (Sleep / Exit to Kindle / Reboot)
        {
            let r = Rect::new(pad, y, row_w, row_h);
            canvas.fill_rounded_rect(r, 14, WHITE, Some((3, BLACK)));
            self.fonts.draw_text(canvas, r.x + 32, r.y + 40, "Device Power", 30.0, true, BLACK, Some(r.w - 760));
            let slp_r = Rect::new(r.x + r.w - 716, r.y + 16, 196, 86);
            let ext_r = Rect::new(r.x + r.w - 504, r.y + 16, 256, 86);
            let rbt_r = Rect::new(r.x + r.w - 232, r.y + 16, 206, 86);
            self.draw_button(canvas, slp_r, "Sleep", false, BtnAction::EnterSleep);
            self.draw_button(canvas, ext_r, "Kindle Home", false, BtnAction::ExitToKindle);
            self.draw_button(canvas, rbt_r, "Reboot", false, BtnAction::RebootKindle);
        }
    }

    // ---- Input Handling ---------------------------------------------------

    pub fn handle_event(&mut self, ev: InputEvent, display: &mut Display) {
        // While sleeping, ignore all touches/pen input; only PowerButton wakes cleanly.
        if self.sleeping {
            if matches!(ev, InputEvent::PowerButton) {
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
            InputEvent::FingerSwipe { dx, dy } => {
                match self.screen {
                    Screen::Paper => {
                        self.paper_view.pan_by_screen(dx, dy);
                        self.render(display, Waveform::Gl16);
                    }
                    Screen::Builder => {
                        self.builder_view.pan_by_screen(dx, dy);
                        self.render(display, Waveform::Gl16);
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
                    _ => {}
                }
            }
            InputEvent::PenDown { x, y, pressure, tool } => {
                // Allow stylus to tap ANY UI button (including floating zoom / Full pills!)
                let on_button = self.buttons.iter().any(|b| b.rect.contains(x, y));
                if on_button
                    || !matches!(self.screen, Screen::Paper | Screen::Builder | Screen::Art)
                    || !self.canvas_rect.contains(x, y)
                {
                    self.handle_tap(x, y, display);
                    return;
                }
                self.on_pen_down(x, y, pressure, tool, display);
            }
            InputEvent::PenMove { x, y, pressure, tool } => {
                if matches!(self.screen, Screen::Paper | Screen::Builder | Screen::Art)
                    && self.canvas_rect.contains(x, y)
                {
                    self.on_pen_move(x, y, pressure, tool, display);
                }
            }
            InputEvent::PenUp => {
                self.on_pen_up(display);
            }
            InputEvent::PowerButton => {
                self.enter_sleep(display);
            }
        }
    }

    fn active_canvas_view(&self) -> CanvasView {
        match self.screen {
            Screen::Paper => self.paper_view,
            Screen::Builder => self.builder_view,
            _ => CanvasView::default(),
        }
    }

    fn on_pen_down(&mut self, sx: i32, sy: i32, pressure: f32, tool: PenTool, display: &mut Display) {
        let crect = self.canvas_rect;
        let view = self.active_canvas_view();
        let (cx, cy) = view.screen_to_world(crect, sx, sy);

        if matches!(tool, PenTool::Eraser) {
            self.erase_at(cx, cy, display);
            return;
        }

        // Richer, slightly thicker rollerball ink (5..12px at 1.0x on 300 PPI Scribe)
        let (world_thickness, screen_thickness, color) = match self.screen {
            Screen::Art => {
                let b = ART_BRUSHES[self.cfg.art_brush % ART_BRUSHES.len()];
                let t = ((b.base_size as f32) * (0.7 + 0.65 * pressure)).round() as i32;
                (t.max(3), t.max(3), b.color)
            }
            _ => {
                let st = (5.0 + 6.5 * pressure).round() as i32;
                let wt = ((st as f32) / view.zoom).round() as i32;
                (wt.max(4), st.max(4), BLACK)
            }
        };

        let stroke = Stroke { points: vec![(cx, cy, world_thickness)], color };
        let was_empty = match self.screen {
            Screen::Paper => self.paper_strokes.is_empty() && self.paper_replies.is_empty(),
            Screen::Builder => self.builder_strokes.is_empty() && self.live_image.is_none(),
            Screen::Art => self.art_strokes.is_empty() && self.art_image.is_none(),
            _ => false,
        };

        match self.screen {
            Screen::Paper => self.active_paper_stroke = Some(stroke),
            Screen::Builder => self.active_builder_stroke = Some(stroke),
            Screen::Art => self.active_art_stroke = Some(stroke),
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

        if matches!(tool, PenTool::Eraser) {
            self.erase_at(cx, cy, display);
            return;
        }

        let active = match self.screen {
            Screen::Paper => self.active_paper_stroke.as_mut(),
            Screen::Builder => self.active_builder_stroke.as_mut(),
            Screen::Art => self.active_art_stroke.as_mut(),
            _ => None,
        };
        let Some(stroke) = active else { return };
        let Some(&(lx, ly, _)) = stroke.points.last() else { return };
        let (x0, y0) = view.world_to_screen(crect, lx, ly);
        if (sx - x0).abs() < 2 && (sy - y0).abs() < 2 {
            return;
        }

        let (world_thickness, screen_thickness) = match self.screen {
            Screen::Art => {
                let b = ART_BRUSHES[self.cfg.art_brush % ART_BRUSHES.len()];
                let t = ((b.base_size as f32) * (0.7 + 0.65 * pressure)).round() as i32;
                (t.max(3), t.max(3))
            }
            _ => {
                let st = (5.0 + 6.5 * pressure).round() as i32;
                let wt = ((st as f32) / view.zoom).round() as i32;
                (wt.max(4), st.max(4))
            }
        };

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
        if self.drafts_dirty_at.take().is_some() {
            self.store.save_strokes("paper", &self.paper_strokes);
            self.store.save_strokes("builder", &self.builder_strokes);
            self.store.save_strokes("art", &self.art_strokes);
        }
    }

    fn on_pen_up(&mut self, display: &mut Display) {
        self.flush_pending_pen(display);
        let committed = match self.screen {
            Screen::Paper => self.active_paper_stroke.take().map(|s| {
                self.paper_strokes.push(s);
            }),
            Screen::Builder => self.active_builder_stroke.take().map(|s| {
                self.builder_strokes.push(s);
            }),
            Screen::Art => self.active_art_stroke.take().map(|s| {
                self.art_strokes.push(s);
            }),
            _ => None,
        };
        if committed.is_some() {
            // Defer flash write so fast handwriting never blocks on FAT32 FUSE I/O
            self.drafts_dirty_at = Some(Instant::now());
            self.refresh_canvas_header_only(display);
        }
    }

    fn refresh_canvas_header_only(&self, display: &mut Display) {
        let w = display.width();
        let text_left = 266;
        let text_right = w - 280;
        let avail_w = (text_right - text_left).max(200);
        let patch = Rect::new(text_left - 8, 8, avail_w + 16, 114);
        display.canvas.fill_rect(patch, WHITE);

        let (title, sub) = match self.screen {
            Screen::Paper => {
                let mode_str = if self.cfg.ruled_paper { "Ruled paper" } else { "Blank paper" };
                let strokes_str = if self.paper_strokes.is_empty() {
                    "Ready".to_string()
                } else if self.paper_strokes.len() == 1 {
                    "1 stroke".to_string()
                } else {
                    format!("{} strokes", self.paper_strokes.len())
                };
                (
                    "Hermes Paper".to_string(),
                    format!("{mode_str}  ·  {strokes_str}  ·  {}", self.bridge_status),
                )
            }
            Screen::Builder => {
                let title = if self.live_image.is_some() && !self.live_title.is_empty() {
                    self.live_title.clone()
                } else {
                    "HTML Builder".to_string()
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
                (title, format!("{state_str}  ·  {markup_str}  ·  {}", self.bridge_status))
            }
            Screen::Art => {
                let title = self
                    .art_meta
                    .as_ref()
                    .filter(|m| !m.title.is_empty())
                    .map(|m| m.title.clone())
                    .unwrap_or_else(|| "Hermes Art Studio".to_string());
                let brush = ART_BRUSHES[self.cfg.art_brush % ART_BRUSHES.len()];
                let state_str = if self.art_image.is_some() { "Artwork loaded" } else { "Blank canvas" };
                let stroke_lbl = if self.art_strokes.len() == 1 {
                    "1 stroke".to_string()
                } else {
                    format!("{} strokes", self.art_strokes.len())
                };
                (title, format!("{state_str}  ·  Brush: {}  ·  {stroke_lbl}", brush.label))
            }
            _ => return,
        };

        self.fonts.draw_text(&mut display.canvas, text_left, 20, &title, 40.0, true, BLACK, Some(avail_w));
        self.fonts.draw_text(&mut display.canvas, text_left, 72, &sub, 25.0, false, DARK_GRAY, Some(avail_w));
        display.flush(patch, Waveform::Du);
    }

    fn erase_at(&mut self, cx: i32, cy: i32, display: &mut Display) {
        let r2 = 34 * 34;
        let (changed, kind) = match self.screen {
            Screen::Paper => {
                let before = self.paper_strokes.len();
                self.paper_strokes.retain(|s| {
                    !s.points.iter().any(|&(px, py, _)| (px - cx).pow(2) + (py - cy).pow(2) <= r2)
                });
                (self.paper_strokes.len() != before, "paper")
            }
            Screen::Builder => {
                let before = self.builder_strokes.len();
                self.builder_strokes.retain(|s| {
                    !s.points.iter().any(|&(px, py, _)| (px - cx).pow(2) + (py - cy).pow(2) <= r2)
                });
                (self.builder_strokes.len() != before, "builder")
            }
            Screen::Art => {
                let before = self.art_strokes.len();
                self.art_strokes.retain(|s| {
                    !s.points.iter().any(|&(px, py, _)| (px - cx).pow(2) + (py - cy).pow(2) <= r2)
                });
                (self.art_strokes.len() != before, "art")
            }
            _ => return,
        };
        if changed {
            match kind {
                "paper" => self.store.save_strokes("paper", &self.paper_strokes),
                "builder" => self.store.save_strokes("builder", &self.builder_strokes),
                _ => self.store.save_strokes("art", &self.art_strokes),
            }
            self.render(display, Waveform::Gl16);
        }
    }

    fn handle_tap(&mut self, x: i32, y: i32, display: &mut Display) {
        let hit = self.buttons.iter().find(|b| b.rect.contains(x, y)).map(|b| b.action.clone());
        let Some(action) = hit else { return };

        match action {
            BtnAction::GoHome => {
                self.screen = Screen::Home;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::OpenNewPaper => {
                self.screen = Screen::Paper;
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
            BtnAction::OpenArtStudio => {
                self.screen = Screen::Art;
                self.render(display, Waveform::Gl16);
                if !self.cfg.air_gap {
                    self.refresh_art_state(display);
                } else if self.art_image.is_some() {
                    self.set_toast("Air-Gapped · Showing cached artwork");
                    self.render(display, Waveform::Du);
                }
            }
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
            BtnAction::OpenSettings => {
                self.screen = Screen::Settings;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::LaunchKoreader => {
                self.exit_action = ExitAction::LaunchKoreader;
            }
            // Paper actions (pure writing & chat — never touches Builder HTML!)
            BtnAction::PaperNew => self.start_new_paper(display),
            BtnAction::PaperUndo => {
                if self.paper_strokes.pop().is_some() {
                    self.store.save_strokes("paper", &self.paper_strokes);
                    self.render(display, Waveform::Gl16);
                }
            }
            BtnAction::PaperClear => {
                self.paper_strokes.clear();
                self.paper_sent_count = 0;
                self.paper_replies.clear();
                self.store.save_strokes("paper", &self.paper_strokes);
                self.store.save_paper_replies(&self.paper_replies);
                self.render(display, Waveform::Gl16);
            }
            BtnAction::PaperChat => {
                let id = self.cfg.active_notebook_session().to_string();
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
            BtnAction::PaperSend => self.send_paper_ink(display),
            BtnAction::PaperReplyExpand => {
                if !self.paper_replies.is_empty() {
                    let stitched = self
                        .paper_replies
                        .iter()
                        .map(|r| {
                            let h = if r.host.is_empty() {
                                self.cfg.active_host_label()
                            } else {
                                r.host.as_str()
                            };
                            format!("HERMES ({h}):\n{}", r.text)
                        })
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
            // Dedicated HTML Builder actions
            BtnAction::BuilderNewPage => self.new_builder_page(display),
            BtnAction::BuilderUndo => {
                if self.builder_strokes.pop().is_some() {
                    self.store.save_strokes("builder", &self.builder_strokes);
                    self.render(display, Waveform::Gl16);
                }
            }
            BtnAction::BuilderClear => {
                self.builder_strokes.clear();
                self.store.save_strokes("builder", &self.builder_strokes);
                self.render(display, Waveform::Gl16);
            }
            BtnAction::BuilderOpenCode => self.open_builder_code(display),
            BtnAction::BuilderRefresh => self.refresh_builder_page(display),
            BtnAction::BuilderPrompt => {
                let (title, placeholder, submit) = if self.live_image.is_some() {
                    (
                        "Edit HTML Page",
                        "Describe layout, style, or content changes for this HTML page…",
                        "Apply Edits",
                    )
                } else {
                    (
                        "Build HTML Page",
                        "Describe the HTML page or mini-app Hermes should build…",
                        "Build HTML",
                    )
                };
                self.keyboard = Some((
                    OnScreenKeyboard::new(title, placeholder, submit, ""),
                    KeyboardTarget::BuilderPrompt,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::BuilderApply => self.send_builder_ink(display),
            BtnAction::BuilderOpenPages => self.open_builder_pages(display),
            BtnAction::BuilderSaveCurrent => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap Mode ON · Page is cached locally.");
                    self.render(display, Waveform::Du);
                    return;
                }
                let default_name = self.live_title.clone();
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Save HTML Page As",
                        "Page name (e.g. Weekly Dashboard)…",
                        "Save Page",
                        &default_name,
                    ),
                    KeyboardTarget::BuilderSaveName,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::BuilderSelectPage(id) => self.select_builder_page(&id, display),
            BtnAction::BuilderDeletePage(id) => self.delete_builder_page(&id, display),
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
            // Art actions
            BtnAction::ArtNew => {
                if !self.cfg.air_gap {
                    let _ = self.bridge.art_new(&self.cfg);
                }
                self.cfg.art_session_id.clear();
                self.save_cfg();
                self.art_meta = None;
                self.art_image = None;
                self.art_strokes.clear();
                self.store.save_cached_art(None, None);
                self.store.save_strokes("art", &self.art_strokes);
                self.render(display, Waveform::Gc16Full);
            }
            BtnAction::ArtCycleBrush => {
                self.cfg.art_brush = (self.cfg.art_brush + 1) % ART_BRUSHES.len();
                self.save_cfg();
                self.render(display, Waveform::Du);
            }
            BtnAction::ArtUndo => {
                if self.art_strokes.pop().is_some() {
                    self.store.save_strokes("art", &self.art_strokes);
                    self.render(display, Waveform::Gl16);
                }
            }
            BtnAction::ArtClear => {
                self.art_strokes.clear();
                self.store.save_strokes("art", &self.art_strokes);
                self.render(display, Waveform::Gl16);
            }
            BtnAction::ArtPrompt => {
                self.keyboard = Some((
                    OnScreenKeyboard::new(
                        "Art Studio Prompt",
                        "Describe the artwork or edit (e.g. 'sumi-e ink mountain castle')…",
                        if self.art_image.is_some() { "Edit Artwork" } else { "Make Art" },
                        "",
                    ),
                    KeyboardTarget::ArtPrompt,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::ArtEdit => self.submit_art("edit", "", display),
            BtnAction::ArtMake => self.submit_art("generate", "", display),
            BtnAction::ArtGallery => {
                if self.cfg.air_gap {
                    self.set_toast("Air-Gap Mode is active (gallery is on bridge).");
                    self.render(display, Waveform::Du);
                    return;
                }
                self.draw_busy_banner(display, "Loading Art Gallery…");
                if let Ok(st) = self.bridge.art_state(&self.cfg) {
                    self.art_history = st.history;
                }
                self.screen = Screen::Gallery;
                self.render(display, Waveform::Gl16);
            }
            BtnAction::ArtRefresh => self.refresh_art_state(display),
            // Lists / Viewer
            BtnAction::SelectSession(id) => self.open_session(&id, display),
            BtnAction::SelectArtwork(id) => {
                self.draw_busy_banner(display, "Loading artwork…");
                if let Ok(meta) = self.bridge.art_select(&self.cfg, &id) {
                    if let Ok(bytes) = self.bridge.art_download(&self.cfg, Some(&meta.id)) {
                        if let Ok(img) = Canvas::decode_image(&bytes) {
                            self.store.save_cached_art(Some(&meta), Some(&bytes));
                            self.art_meta = Some(meta);
                            self.art_image = Some(img);
                            self.art_strokes.clear();
                            self.store.save_strokes("art", &self.art_strokes);
                        }
                    }
                }
                self.screen = Screen::Art;
                self.render(display, Waveform::Gc16Full);
            }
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
                if let Some(item) = self.outbox_items.iter().find(|it| it.id == id).cloned() {
                    self.store.remove_outbox_item(&item);
                    self.outbox_items = self.store.list_outbox();
                    self.set_toast("Discarded queued item.");
                }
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
                    Screen::Builder => {
                        self.builder_view.zoom_by(crect, 1.25);
                        self.render(display, Waveform::Gl16);
                    }
                    _ => {}
                }
            }
            // Settings & Hardware
            BtnAction::ToggleHost => {
                self.cfg.active_host = if self.cfg.is_onyx() {
                    "shatner".to_string()
                } else {
                    "onyx".to_string()
                };
                self.bridge.reset();
                self.save_cfg();
                self.draw_busy_banner(
                    display,
                    &format!("Switching to {} Hermes…", self.cfg.active_host_label()),
                );
                self.probe_bridge_status();
                self.set_toast(format!(
                    "Connected host: {} ({})",
                    self.cfg.active_host_label(),
                    self.bridge_status
                ));
                self.render(display, Waveform::Gl16);
            }
            BtnAction::ToggleAirGap => {
                self.cfg.air_gap = !self.cfg.air_gap;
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
                    OnScreenKeyboard::new("Shatner Bridge URL", "http://100.x.y.z:8791", "Save", &cur),
                    KeyboardTarget::SettingBridgeUrl,
                ));
                self.render(display, Waveform::Du);
            }
            BtnAction::EditOnyxUrl => {
                let cur = self.cfg.onyx_bridge_url.clone();
                self.keyboard = Some((
                    OnScreenKeyboard::new("Onyx-Hermes Bridge URL", "http://100.x.y.z:8792", "Save", &cur),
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
                if text.trim().is_empty() {
                    self.render(display, Waveform::Gl16);
                    return;
                }
                self.send_paper_payload(Some(text.trim()), None, false, display);
            }
            KeyboardTarget::BuilderPrompt => {
                if text.trim().is_empty() {
                    self.render(display, Waveform::Gl16);
                    return;
                }
                self.send_builder_prompt(text.trim(), display);
            }
            KeyboardTarget::BuilderSaveName => {
                self.save_builder_page(text.trim(), display);
            }
            KeyboardTarget::ArtPrompt => {
                let mode = if self.art_image.is_some() { "edit" } else { "generate" };
                self.submit_art(mode, text.trim(), display);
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
        }
    }

    // ---- Bridge & Offline Outbox Flows ------------------------------------

    fn should_queue_offline(&self, err: &str) -> bool {
        if self.cfg.air_gap {
            return true;
        }
        let lower = err.to_ascii_lowercase();
        lower.contains("air-gap")
            || lower.contains("connect failed")
            || lower.contains("dns/resolve")
            || lower.contains("no address")
            || lower.contains("bridge url not configured")
            || lower.contains("write headers failed")
            || lower.contains("read status failed")
    }

    fn start_new_paper(&mut self, display: &mut Display) {
        self.cfg.set_active_notebook_session(String::new());
        self.save_cfg();
        self.paper_strokes.clear();
        self.paper_sent_count = 0;
        self.paper_replies.clear();
        self.paper_view.reset();
        self.drafts_dirty_at = None;
        self.store.save_strokes("paper", &self.paper_strokes);
        self.store.save_paper_replies(&self.paper_replies);
        self.screen = Screen::Paper;
        self.render(display, Waveform::Gl16);
    }

    fn send_paper_ink(&mut self, display: &mut Display) {
        if self.paper_strokes.is_empty() {
            self.set_toast("Write on the paper first, then tap Send.");
            self.render(display, Waveform::Du);
            return;
        }
        // Only send new strokes written since the last Hermes reply (or all if user didn't add new ones)
        let start_idx = if self.paper_sent_count < self.paper_strokes.len() {
            self.paper_sent_count
        } else {
            0
        };
        let slice = &self.paper_strokes[start_idx..];

        match export_cropped_strokes_png(slice) {
            Ok(bytes) => self.send_paper_payload(None, Some(&bytes), true, display),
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
        display: &mut Display,
    ) {
        if self.cfg.air_gap {
            match self.store.enqueue_paper(text, png, None, "") {
                Ok(_) => {
                    if from_ink {
                        self.paper_sent_count = self.paper_strokes.len();
                    }
                    self.outbox_items = self.store.list_outbox();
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

        self.draw_busy_banner(
            display,
            &format!("Sending note to {} Hermes…", self.cfg.active_host_label()),
        );
        let sess_id = self.cfg.active_notebook_session().to_string();
        match self.bridge.send_note(&self.cfg, &sess_id, text, png, None, "") {
            Ok(reply) => {
                self.bridge_status = "Online".to_string();
                if !reply.session_id.is_empty() {
                    self.cfg.set_active_notebook_session(reply.session_id.clone());
                    self.save_cfg();
                }
                if from_ink {
                    self.paper_sent_count = self.paper_strokes.len();
                }
                // Append Hermes's cursive reply cleanly below BOTH all user strokes AND all previous replies
                // so earlier answers NEVER disappear as the conversation continues down the page!
                let crect = self.canvas_rect;
                let max_stroke_y = self
                    .paper_strokes
                    .iter()
                    .flat_map(|s| s.points.iter())
                    .map(|&(_, y, _)| y)
                    .max()
                    .unwrap_or(110);
                let max_reply_y = self
                    .paper_replies
                    .iter()
                    .map(|r| self.reply_bottom_world_y(r, crect))
                    .max()
                    .unwrap_or(110);
                let reply_start_y = max_stroke_y.max(max_reply_y) + 84;
                let cleaned = clean_reply_for_paper(&reply.text);
                let inline = PaperReply {
                    text: cleaned,
                    start_y: reply_start_y,
                    host: self.cfg.active_host_label().to_string(),
                };
                let new_bottom_y = self.reply_bottom_world_y(&inline, crect);
                self.paper_replies.push(inline);
                self.store.save_paper_replies(&self.paper_replies);

                // Smoothly auto-pan down if the new reply extends past the visible bottom of the page
                let vis_h_world = crect.h as f32 / self.paper_view.zoom;
                let vis_bottom = self.paper_view.pan_y + vis_h_world - 130.0;
                if new_bottom_y as f32 > vis_bottom {
                    let target_pan = (reply_start_y as f32 - vis_h_world * 0.35).max(0.0);
                    self.paper_view.pan_y = target_pan.clamp(0.0, 9000.0);
                }

                self.screen = Screen::Paper;
                self.render(display, Waveform::Gl16);
            }
            Err(e) => {
                if self.should_queue_offline(&e) {
                    self.bridge_status = "Offline".to_string();
                    match self.store.enqueue_paper(text, png, None, "") {
                        Ok(_) => {
                            if from_ink {
                                self.paper_sent_count = self.paper_strokes.len();
                            }
                            self.outbox_items = self.store.list_outbox();
                            self.set_toast(format!(
                                "Offline · Saved to Outbox ({} pending)",
                                self.outbox_items.len()
                            ));
                        }
                        Err(oe) => self.set_toast(format!("Offline & outbox error: {oe}")),
                    }
                } else {
                    self.set_toast(format!("Send failed: {e}"));
                }
                self.render(display, Waveform::Gl16);
            }
        }
    }

    // ---- Dedicated HTML Builder Flows (Multi-Page, Stay-On-Page, Code) ----

    fn sync_builder_render_and_source(&mut self, display: &mut Display) {
        let Ok(meta) = self.bridge.fetch_live_page_meta(&self.cfg) else {
            return;
        };
        self.live_revision = meta.revision;
        self.live_title = meta.title.clone();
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
            self.builder_active_page_id = resp.active_id;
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
        if self.builder_strokes.is_empty() {
            self.set_toast("Sketch on the canvas or tap Prompt first.");
            self.render(display, Waveform::Du);
            return;
        }
        let crect = self.canvas_rect;
        let local = Rect::new(0, 0, crect.w, crect.h);
        let png_bytes = if self.live_image.is_some() {
            let mut composite = Canvas::new(crect.w as usize, crect.h as usize);
            self.paint_builder_canvas(&mut composite, local, CanvasView::default());
            composite.encode_png()
        } else {
            export_cropped_strokes_png(&self.builder_strokes)
        };
        match png_bytes {
            Ok(bytes) => self.submit_builder_request(None, Some(&bytes), true, display),
            Err(e) => {
                self.set_toast(format!("Markup export failed: {e}"));
                self.render(display, Waveform::Du);
            }
        }
    }

    fn send_builder_prompt(&mut self, prompt: &str, display: &mut Display) {
        // If user also sketched wireframes/markups on the canvas, include them along with the prompt!
        let has_ink = !self.builder_strokes.is_empty();
        let png_bytes = if has_ink {
            let crect = self.canvas_rect;
            let local = Rect::new(0, 0, crect.w, crect.h);
            if self.live_image.is_some() {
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
            match self.store.enqueue_paper(prompt, png, Some("redline"), &rev) {
                Ok(_) => {
                    if consume_ink {
                        self.builder_strokes.clear();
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

        self.draw_busy_banner(
            display,
            if self.live_image.is_some() {
                "Hermes is updating your HTML page…"
            } else {
                "Hermes is building your HTML page…"
            },
        );
        let sess_id = self.cfg.active_builder_session().to_string();
        match self.bridge.send_note(&self.cfg, &sess_id, prompt, png, Some("redline"), &rev) {
            Ok(reply) => {
                self.bridge_status = "Online".to_string();
                if !reply.session_id.is_empty() {
                    self.cfg.set_active_builder_session(reply.session_id.clone());
                    self.save_cfg();
                }
                if consume_ink {
                    self.builder_strokes.clear();
                    self.store.save_strokes("builder", &self.builder_strokes);
                }
                // Stay right on the Builder canvas and live-update the rendered HTML!
                if reply.page_changed {
                    self.sync_builder_render_and_source(display);
                    let summary: String = reply.text.lines().next().unwrap_or("HTML page updated!").chars().take(68).collect();
                    self.set_toast(if summary.trim().is_empty() {
                        "HTML page updated!".to_string()
                    } else {
                        summary
                    });
                    self.screen = Screen::Builder;
                    self.render(display, Waveform::Gc16Full);
                } else {
                    let summary: String = reply.text.chars().take(72).collect();
                    self.set_toast(if summary.trim().is_empty() {
                        "Hermes replied (HTML unchanged).".to_string()
                    } else {
                        summary
                    });
                    self.screen = Screen::Builder;
                    self.render(display, Waveform::Gl16);
                }
            }
            Err(e) => {
                if self.should_queue_offline(&e) {
                    self.bridge_status = "Offline".to_string();
                    match self.store.enqueue_paper(prompt, png, Some("redline"), &rev) {
                        Ok(_) => {
                            if consume_ink {
                                self.builder_strokes.clear();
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
        self.live_image = None;
        self.live_html_source.clear();
        self.builder_strokes.clear();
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
                self.builder_pages = resp.pages;
                self.builder_active_page_id = resp.active_id;
                self.builder_strokes.clear();
                self.store.save_strokes("builder", &self.builder_strokes);
                self.sync_builder_render_and_source(display);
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

    fn refresh_art_state(&mut self, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap Mode ON · Using cached artwork.");
            self.render(display, Waveform::Du);
            return;
        }
        let Ok(st) = self.bridge.art_state(&self.cfg) else {
            self.render(display, Waveform::Gl16);
            return;
        };
        self.art_history = st.history;
        if let Some(meta) = st.artwork {
            if meta.has_image {
                if let Ok(bytes) = self.bridge.art_download(&self.cfg, Some(&meta.id)) {
                    if let Ok(img) = Canvas::decode_image(&bytes) {
                        self.store.save_cached_art(Some(&meta), Some(&bytes));
                        self.art_meta = Some(meta);
                        self.art_image = Some(img);
                    }
                }
            }
        }
        self.render(display, Waveform::Gc16Full);
    }

    fn submit_art(&mut self, mode: &str, prompt: &str, display: &mut Display) {
        if self.art_strokes.is_empty() && prompt.trim().is_empty() {
            self.set_toast("Draw on the canvas or tap Prompt first.");
            self.render(display, Waveform::Du);
            return;
        }
        let crect = self.canvas_rect;
        let local = Rect::new(0, 0, crect.w, crect.h);
        let composite_png = if !self.art_strokes.is_empty() || self.art_image.is_some() {
            let mut comp = Canvas::new(crect.w as usize, crect.h as usize);
            self.paint_art_canvas(&mut comp, local);
            comp.encode_png().ok()
        } else {
            None
        };
        let strokes_png = if self.art_image.is_some() && !self.art_strokes.is_empty() {
            let mut mask = Canvas::new(crect.w as usize, crect.h as usize);
            for s in &self.art_strokes {
                let col = if s.color == WHITE { DARK_GRAY } else { s.color };
                draw_stroke_on(&mut mask, local, s, Some(col));
            }
            mask.encode_png().ok()
        } else {
            None
        };

        if self.cfg.air_gap {
            match self.store.enqueue_art(mode, prompt, composite_png.as_deref(), strokes_png.as_deref()) {
                Ok(_) => {
                    self.art_strokes.clear();
                    self.store.save_strokes("art", &self.art_strokes);
                    self.outbox_items = self.store.list_outbox();
                    self.set_toast(format!(
                        "Air-Gapped · Art saved to Outbox ({} pending)",
                        self.outbox_items.len()
                    ));
                }
                Err(e) => self.set_toast(format!("Outbox save failed: {e}")),
            }
            self.render(display, Waveform::Gl16);
            return;
        }

        self.draw_busy_banner(
            display,
            if mode == "edit" {
                "Sending edits to Hermes… updating artwork."
            } else {
                "Hermes is generating your artwork…"
            },
        );

        match self.bridge.art_send(
            &self.cfg,
            mode,
            prompt,
            composite_png.as_deref(),
            strokes_png.as_deref(),
        ) {
            Ok(resp) => {
                self.bridge_status = "Online".to_string();
                if !resp.session_id.is_empty() {
                    self.cfg.set_active_art_session(resp.session_id);
                    self.save_cfg();
                }
                if resp.image_changed {
                    if let Some(meta) = resp.artwork {
                        if let Ok(bytes) = self.bridge.art_download(&self.cfg, Some(&meta.id)) {
                            if let Ok(img) = Canvas::decode_image(&bytes) {
                                self.store.save_cached_art(Some(&meta), Some(&bytes));
                                self.art_meta = Some(meta);
                                self.art_image = Some(img);
                                self.art_strokes.clear();
                                self.store.save_strokes("art", &self.art_strokes);
                                if !resp.text.is_empty() {
                                    self.set_toast(resp.text.chars().take(72).collect::<String>());
                                }
                                self.render(display, Waveform::Gc16Full);
                                return;
                            }
                        }
                    }
                }
                self.viewer_title = "Hermes Art Studio".to_string();
                self.viewer_text = if resp.text.is_empty() {
                    "Hermes replied without returning an image.".to_string()
                } else {
                    resp.text
                };
                self.viewer_scroll = 0;
                self.reply_page_updated = false;
                self.screen = Screen::Reply;
                self.render(display, Waveform::Gl16);
            }
            Err(e) => {
                if self.should_queue_offline(&e) {
                    self.bridge_status = "Offline".to_string();
                    match self.store.enqueue_art(mode, prompt, composite_png.as_deref(), strokes_png.as_deref()) {
                        Ok(_) => {
                            self.art_strokes.clear();
                            self.store.save_strokes("art", &self.art_strokes);
                            self.outbox_items = self.store.list_outbox();
                            self.set_toast(format!(
                                "Offline · Art saved to Outbox ({} pending)",
                                self.outbox_items.len()
                            ));
                        }
                        Err(oe) => self.set_toast(format!("Offline & outbox error: {oe}")),
                    }
                } else {
                    self.set_toast(format!("Art error: {e}"));
                }
                self.render(display, Waveform::Gl16);
            }
        }
    }

    fn sync_outbox(&mut self, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Turn off Air-Gap Mode first to sync Outbox.");
            self.render(display, Waveform::Du);
            return;
        }
        let items = self.store.list_outbox();
        if items.is_empty() {
            self.outbox_items.clear();
            self.set_toast("Outbox is empty.");
            self.render(display, Waveform::Du);
            return;
        }
        let total = items.len();
        let mut synced = 0usize;
        for (idx, item) in items.iter().enumerate() {
            self.draw_busy_banner(display, &format!("Syncing ({}/{total}): {}", idx + 1, item.label));
            let res: Result<(), String> = match &item.payload {
                OutboxKind::Paper {
                    text,
                    intent,
                    live_rev,
                    png_file,
                } => {
                    let png = png_file.as_deref().and_then(|f| self.store.read_outbox_blob(f));
                    let is_builder = intent.as_deref() == Some("redline");
                    let sess_id = if is_builder {
                        self.cfg.builder_session_id.clone()
                    } else {
                        self.cfg.notebook_session_id.clone()
                    };
                    self.bridge
                        .send_note(
                            &self.cfg,
                            &sess_id,
                            text.as_deref(),
                            png.as_deref(),
                            intent.as_deref(),
                            live_rev,
                        )
                        .map(|reply| {
                            if !reply.session_id.is_empty() {
                                if is_builder {
                                    self.cfg.builder_session_id = reply.session_id;
                                } else {
                                    self.cfg.notebook_session_id = reply.session_id;
                                }
                                self.save_cfg();
                            }
                            if reply.page_changed {
                                if let Ok(meta) = self.bridge.fetch_live_page_meta(&self.cfg) {
                                    self.live_revision = meta.revision;
                                    self.live_title = meta.title;
                                    let crect = self.canvas_rect;
                                    if let Ok(png_bytes) =
                                        self.bridge.fetch_live_page_png(&self.cfg, crect.w, crect.h)
                                    {
                                        if let Ok(img) = Canvas::decode_image(&png_bytes) {
                                            self.store.save_cached_live(
                                                &self.live_title,
                                                &self.live_revision,
                                                Some(&png_bytes),
                                            );
                                            self.live_image = Some(img);
                                        }
                                    }
                                }
                            }
                        })
                }
                OutboxKind::Art {
                    mode,
                    prompt,
                    composite_file,
                    strokes_file,
                } => {
                    let comp = composite_file.as_deref().and_then(|f| self.store.read_outbox_blob(f));
                    let strokes = strokes_file.as_deref().and_then(|f| self.store.read_outbox_blob(f));
                    self.bridge
                        .art_send(&self.cfg, mode, prompt, comp.as_deref(), strokes.as_deref())
                        .map(|resp| {
                            if !resp.session_id.is_empty() {
                                self.cfg.art_session_id = resp.session_id;
                                self.save_cfg();
                            }
                            if resp.image_changed {
                                if let Some(meta) = resp.artwork {
                                    if let Ok(bytes) = self.bridge.art_download(&self.cfg, Some(&meta.id)) {
                                        if let Ok(img) = Canvas::decode_image(&bytes) {
                                            self.store.save_cached_art(Some(&meta), Some(&bytes));
                                            self.art_meta = Some(meta);
                                            self.art_image = Some(img);
                                        }
                                    }
                                }
                            }
                        })
                }
            };
            match res {
                Ok(()) => {
                    self.store.remove_outbox_item(item);
                    synced += 1;
                }
                Err(e) => {
                    self.outbox_items = self.store.list_outbox();
                    self.set_toast(format!("Synced {synced}/{total}. Stopped: {e}"));
                    self.render(display, Waveform::Gl16);
                    return;
                }
            }
        }
        self.bridge_status = "Online".to_string();
        self.outbox_items = self.store.list_outbox();
        self.set_toast(format!("Synced all {synced} queued item(s) to Hermes!"));
        self.render(display, Waveform::Gc16Full);
    }
}

/// Strips leading markdown `> ... Reasoning:` blockquote preambles so only Hermes's
/// actual answer gets written onto the ruled paper in cursive ink.
fn clean_reply_for_paper(raw: &str) -> String {
    let trimmed = raw.trim();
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
            return joined;
        }
    }
    trimmed.to_string()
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
    let pad = 64;
    let raw_w = ((max_x - min_x) + pad * 2).max(240);
    let raw_h = ((max_y - min_y) + pad * 2).max(160);
    let max_dim = 1100.0f32;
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
