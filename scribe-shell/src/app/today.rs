//! Today home page, live sleep cover and the cycling wallpapers.
//!
//! Home and the sleep cover show the same snapshot from the bridge
//! (`/api/today`). It is fetched on a background thread and cached on the
//! device, so neither screen ever waits on the network.
use super::*;
use crate::bridge::TodaySnapshot;
use crate::font::{SERIF, SERIF_BOLD, SERIF_ITALIC};
use std::time::Duration;

const MODESTY_EMBLEM_PNG: &[u8] = include_bytes!("../../assets/modesty-emblem.png");
const TODAY_CACHE: &str = "cached_today.json";
const WALLPAPER_STATE: &str = "wallpaper_idx.txt";
// Home asks often so a page an agent sends shows up within half a minute.
const TODAY_RECHECK_SECS: u64 = 30;
const TODAY_PENDING_RECHECK_SECS: u64 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wallpaper {
    Hermes,
    Modesty,
    ModestyAscii,
}

impl Wallpaper {
    pub const COUNT: usize = 3;

    pub fn from_idx(idx: usize) -> Self {
        match idx % Self::COUNT {
            0 => Wallpaper::Hermes,
            1 => Wallpaper::Modesty,
            _ => Wallpaper::ModestyAscii,
        }
    }
}

const MODESTY_BANNER: [&str; 5] = [
    "█   █  ███  ████  █████  ████ █████ █   █",
    "██ ██ █   █ █   █ █     █       █   █   █",
    "█ █ █ █   █ █   █ ██     ███    █     █  ",
    "█   █ █   █ █   █ █         █   █     █  ",
    "█   █  ███  ████  █████ ████    █     █  ",
];
const MODESTY_BANNER_COLS: i32 = 41;
/// Local date as `YYYY-MM-DD` and the hour of day.
fn local_date_and_hour() -> (String, i32) {
    // SAFETY: `time` accepts a null pointer and `localtime_r` writes only into `tm`.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (
            format!("{:04}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday),
            tm.tm_hour,
        )
    }
}

/// "Saturday, December 26" -> "SATURDAY".
fn weekday_of(date_label: &str) -> String {
    date_label.split(',').next().unwrap_or("").trim().to_uppercase()
}

pub(super) fn load_cached_today(store: &LocalStore) -> Option<TodaySnapshot> {
    let raw = store.load_text(TODAY_CACHE)?;
    serde_json::from_str::<TodaySnapshot>(&raw).ok()
}

pub(super) fn load_wallpaper_idx(store: &LocalStore) -> usize {
    store
        .load_text(WALLPAPER_STATE)
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(0)
        % Wallpaper::COUNT
}

const HOME_APPS: [(&str, &str, bool); 9] = [
    ("paper", "Paper", true),
    ("reader", "Reader", false),
    ("newspaper", "News", false),
    ("desk", "Desk", false),
    ("sheets", "Sheets", false),
    ("desktop", "Desktop", false),
    ("fleet", "Fleet", false),
    ("xfeed", "X Feed", false),
    ("games", "Games", true),
];

fn home_app_action(idx: usize) -> BtnAction {
    match idx {
        0 => BtnAction::OpenNewPaper,
        1 => BtnAction::OpenReader,
        2 => BtnAction::OpenNewspaper,
        3 => BtnAction::OpenDesk,
        4 => BtnAction::OpenSheets,
        5 => BtnAction::OpenRemoteDesktop,
        6 => BtnAction::OpenFleetOps,
        7 => BtnAction::OpenXFeed,
        _ => BtnAction::OpenGames,
    }
}

impl App {
    // ---- Data ---------------------------------------------------------

    /// The snapshot, unless it was made for another day.
    fn today_for_now(&self) -> Option<TodaySnapshot> {
        let snap = self.today.as_ref()?;
        let (date, _) = local_date_and_hour();
        if snap.date.is_empty() || snap.date == date {
            Some(snap.clone())
        } else {
            None
        }
    }

    pub(super) fn kick_today_refresh(&mut self) {
        if !self.today_auto || self.cfg.air_gap || self.today_rx.is_some() {
            return;
        }
        if let Some(next) = self.today_next_check {
            if Instant::now() < next {
                return;
            }
        }
        self.today_next_check = Some(Instant::now() + Duration::from_secs(TODAY_RECHECK_SECS));
        let cfg = self.cfg.clone();
        let base = self.bridge.cached_base();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut client = BridgeClient::with_cached_base(base);
            let _ = tx.send(client.today_snapshot(&cfg));
        });
        self.today_rx = Some(rx);
    }

    pub(super) fn force_today_refresh(&mut self) {
        self.today_next_check = None;
        self.kick_today_refresh();
    }

    /// Takes a finished fetch, if any. Returns true when it repainted Home.
    pub(super) fn poll_today(&mut self, display: &mut Display) -> bool {
        let on_home = self.screen == Screen::Home && !self.sleeping;
        let Some(rx) = self.today_rx.as_ref() else {
            if on_home {
                self.kick_today_refresh();
            }
            return false;
        };
        let res = match rx.try_recv() {
            Ok(res) => res,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.today_rx = None;
                return false;
            }
        };
        self.today_rx = None;
        let Ok(snap) = res else {
            return false;
        };
        if snap.refreshing || snap.stale {
            // The bridge is still writing today's page: look again soon.
            self.today_next_check =
                Some(Instant::now() + Duration::from_secs(TODAY_PENDING_RECHECK_SECS));
        }
        let changed = self
            .today
            .as_ref()
            .map(|old| !old.same_content(&snap))
            .unwrap_or(true);
        if changed {
            if let Ok(js) = serde_json::to_string(&snap) {
                self.store.save_text(TODAY_CACHE, &js);
            }
        }
        // A page (or a new version of one) that the last snapshot did not have.
        let arrival = self.today.as_ref().and_then(|old| {
            snap.reviews
                .iter()
                .find(|r| r.is_new() && !old.reviews.iter().any(|o| o.id == r.id && o.version == r.version && o.is_new()))
                .cloned()
        });
        self.today = Some(snap);
        let idle_on_home = on_home && self.keyboard.is_none() && !self.quick_shade_open;
        if let Some(review) = arrival {
            if idle_on_home && self.cfg.follow_agent && self.builder_strokes.is_empty() && self.builder_labels.is_empty() {
                self.open_review(&review.id, display);
                return true;
            }
            self.set_toast(format!("New from {}: {}", review.sender(), review.title));
        }
        if changed && idle_on_home {
            self.render(display, Waveform::Gl16);
            return true;
        }
        false
    }

    pub(super) fn advance_wallpaper(&mut self) {
        self.wallpaper_idx = (self.wallpaper_idx + 1) % Wallpaper::COUNT;
        self.store
            .save_text(WALLPAPER_STATE, &self.wallpaper_idx.to_string());
    }

    // ---- Text helpers -------------------------------------------------

    /// The largest size, `size` at most, at which the whole text fits in `max_w`.
    pub(crate) fn size_to_fit(&self, text: &str, size: f32, style: u8, max_w: i32) -> f32 {
        let mut fit = size;
        while fit > 12.0 && self.fonts.measure_serif(text, fit, style) > max_w {
            fit -= 2.0;
        }
        fit
    }

    pub(super) fn fit_serif(&self, text: &str, size: f32, style: u8, max_w: i32) -> String {
        if self.fonts.measure_serif(text, size, style) <= max_w {
            return text.to_string();
        }
        let mut chars: Vec<char> = text.chars().collect();
        while chars.len() > 1 {
            chars.pop();
            let candidate: String = chars.iter().collect::<String>().trim_end().to_string() + "…";
            if self.fonts.measure_serif(&candidate, size, style) <= max_w {
                return candidate;
            }
        }
        String::new()
    }

    /// Small spaced capitals over a hairline. Returns the y below it.
    pub(super) fn draw_section_label(&self, canvas: &mut Canvas, x: i32, y: i32, w: i32, label: &str) -> i32 {
        canvas.fill_rect(Rect::new(x, y + 7, 14, 14), BLACK);
        self.fonts.draw_label(canvas, x + 30, y, label, 23.0, DARK_GRAY, Some(w - 30));
        canvas.fill_rect(Rect::new(x, y + 40, w, 2), MID_GRAY);
        y + 62
    }

    /// Wrapped serif paragraph, at most `max_lines`. Returns the y below it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_serif_block(
        &self,
        canvas: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        text: &str,
        size: f32,
        style: u8,
        color: u8,
        line_h: i32,
        max_lines: usize,
    ) -> i32 {
        let mut lines = self.fonts.wrap_serif(text, size, style, w);
        if lines.len() > max_lines {
            lines.truncate(max_lines);
            if let Some(last) = lines.last_mut() {
                let cut = format!("{last}…");
                *last = self.fit_serif(&cut, size, style, w);
            }
        }
        let mut cy = y;
        for line in &lines {
            self.fonts
                .draw_serif(canvas, x, cy, line, size, style, color, Some(w));
            cy += line_h;
        }
        cy
    }

    // ---- Wallpapers ---------------------------------------------------

    fn modesty_emblem(&mut self) -> Option<&Canvas> {
        if self.modesty_emblem.is_none() {
            self.modesty_emblem = Canvas::decode_image(MODESTY_EMBLEM_PNG).ok();
        }
        self.modesty_emblem.as_ref()
    }

    fn draw_modesty_banner(canvas: &mut Canvas, x: i32, y: i32, cell_w: i32, cell_h: i32, color: u8) {
        for (row, line) in MODESTY_BANNER.iter().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                if ch == '█' {
                    canvas.fill_rect(
                        Rect::new(x + col as i32 * cell_w, y + row as i32 * cell_h, cell_w, cell_h),
                        color,
                    );
                }
            }
        }
    }

    /// The terminal banner in its box, centred on (`cx`, `cy`), with the unit tag under it.
    fn draw_modesty_ascii(&self, canvas: &mut Canvas, cx: i32, cy: i32, cell_w: i32) {
        let cell_h = cell_w * 5 / 4;
        let banner_w = MODESTY_BANNER_COLS * cell_w;
        let banner_h = cell_h * MODESTY_BANNER.len() as i32;
        let tag_size = (cell_w as f32 * 1.15).clamp(22.0, 44.0);
        let tag_gap = cell_h;
        let total_h = banner_h + cell_h * 2 + tag_gap + tag_size as i32;
        let top = cy - total_h / 2;
        let line = (cell_w / 5).max(3);
        let frame = Rect::new(cx - banner_w / 2 - cell_w, top, banner_w + cell_w * 2, banner_h + cell_h * 2);
        canvas.stroke_rect(frame, line, BLACK);
        Self::draw_modesty_banner(canvas, cx - banner_w / 2, top + cell_h, cell_w, cell_h, BLACK);
        self.fonts.draw_mono_text(
            canvas,
            frame.x,
            frame.y + frame.h + tag_gap,
            "[ M-01 ] MODESTY LOCAL UNIT",
            tag_size,
            DARK_GRAY,
            Some(frame.w),
        );
    }

    /// The wide wallpaper strip on Home.
    fn draw_home_wallpaper(&mut self, canvas: &mut Canvas, frame: Rect) {
        let wallpaper = Wallpaper::from_idx(self.wallpaper_idx);
        canvas.fill_rounded_rect(frame, 24, WHITE, Some((4, BLACK)));
        let inner = Rect::new(frame.x + 14, frame.y + 14, (frame.w - 28).max(1), (frame.h - 28).max(1));
        match wallpaper {
            Wallpaper::Hermes => {
                canvas.stroke_rect(inner, 2, MID_GRAY);
                if let Some(ref art) = self.home_art {
                    let area = Rect::new(inner.x + 6, inner.y + 6, (inner.w - 12).max(1), (inner.h - 12).max(1));
                    let scale = (area.w as f32 / art.width.max(1) as f32)
                        .min(area.h as f32 / art.height.max(1) as f32);
                    let fit_w = ((art.width as f32 * scale).round() as i32).max(1);
                    let fit_h = ((art.height as f32 * scale).round() as i32).max(1);
                    let fit = Rect::new(area.x + (area.w - fit_w) / 2, area.y + (area.h - fit_h) / 2, fit_w, fit_h);
                    canvas.blit_scaled_clipped_gray(art, fit, area);
                }
            }
            Wallpaper::Modesty => {
                canvas.fill_rounded_rect(inner, 14, BLACK, None);
                let side = (inner.h - 40).min(inner.w / 2).max(1);
                let emblem_rect = Rect::new(inner.x + inner.w / 9, inner.y + (inner.h - side) / 2, side, side);
                if let Some(emblem) = self.modesty_emblem().cloned() {
                    canvas.blit_fit_gray(&emblem, emblem_rect, false);
                }
                let text_x = emblem_rect.x + side + 70;
                let text_w = (inner.x + inner.w - text_x - 60).max(1);
                let mid = inner.y + inner.h / 2;
                // A short day leaves a tall picture with a big emblem: the name gives way, it is never cut.
                let size = self.size_to_fit("Modesty", 128.0, SERIF_BOLD, text_w);
                self.fonts.draw_serif(canvas, text_x, mid - (96.0 * size / 128.0) as i32, "Modesty", size, SERIF_BOLD, WHITE, None);
                let unit = "L O C A L   U N I T   ·   M - 0 1";
                let unit_size = self.size_to_fit(unit, 26.0, SERIF, text_w - 6);
                self.fonts.draw_text(canvas, text_x + 6, mid + (64.0 * size / 128.0) as i32, unit, unit_size, false, MID_GRAY, None);
            }
            Wallpaper::ModestyAscii => {
                canvas.stroke_rect(inner, 2, MID_GRAY);
                let cell_w = ((inner.w - 200) / (MODESTY_BANNER_COLS + 2)).min((inner.h - 120) / 10).clamp(8, 34);
                self.draw_modesty_ascii(canvas, inner.x + inner.w / 2, inner.y + inner.h / 2, cell_w);
            }
        }
        self.buttons.push(HitButton {
            rect: frame,
            action: BtnAction::OpenArtStudio,
        });
    }

    /// The large picture on the sleep cover.
    fn draw_sleep_wallpaper(&mut self, canvas: &mut Canvas, area: Rect) {
        let w_mid = area.x + area.w / 2;
        match Wallpaper::from_idx(self.wallpaper_idx) {
            Wallpaper::Hermes => {
                self.fonts.draw_centered(canvas, w_mid, area.y + 60, "H E R M E S", 82.0, true, BLACK, Some(area.w));
                canvas.fill_rect(Rect::new(w_mid - 120, area.y + 128, 240, 4), BLACK);
                let side = (area.h - 190).min(area.w).min(1440).max(1);
                let seal_rect = Rect::new(w_mid - side / 2, area.y + 170 + (area.h - 190 - side) / 2, side, side);
                if let Ok(seal) = Canvas::decode_image(NOUS_SLEEP_SEAL_PNG) {
                    canvas.blit_fit_gray(&seal, seal_rect, false);
                }
            }
            Wallpaper::Modesty => {
                canvas.fill_rounded_rect(area, 28, BLACK, None);
                let side = (area.h - 250).min(area.w - 120).max(1);
                let emblem_rect = Rect::new(w_mid - side / 2, area.y + 40, side, side);
                if let Some(emblem) = self.modesty_emblem().cloned() {
                    canvas.blit_fit_gray(&emblem, emblem_rect, false);
                }
                let label = "M O D E S T Y";
                let lw = self.fonts.measure_width(label, 76.0, true);
                self.fonts.draw_text(canvas, w_mid - lw / 2, area.y + area.h - 170, label, 76.0, true, WHITE, None);
            }
            Wallpaper::ModestyAscii => {
                let cell_w = ((area.w - 120) / (MODESTY_BANNER_COLS + 2)).clamp(8, 36);
                self.draw_modesty_ascii(canvas, w_mid, area.y + area.h / 2, cell_w);
            }
        }
    }

    // ---- Home ---------------------------------------------------------

    fn home_icon(&mut self, idx: usize) -> Canvas {
        if self.home_icons.len() != HOME_APPS.len() {
            let mut icons = Vec::with_capacity(HOME_APPS.len());
            for (kind, _, primary) in HOME_APPS {
                let mut c = Canvas::new(260, 260);
                c.clear(WHITE);
                let r = Rect::new(0, 0, 260, 260);
                let (fill, border) = if primary { (LIGHT_BG, 7) } else { (WHITE, 6) };
                c.fill_rounded_rect(r, 60, fill, Some((border, BLACK)));
                self.draw_app_icon_glyph(&mut c, r, kind);
                icons.push(c);
            }
            self.home_icons = icons;
        }
        self.home_icons[idx].clone()
    }

    pub(super) fn draw_home(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        self.kick_today_refresh();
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
        let name = self.cfg.os_name().to_uppercase();
        let top = self.draw_header(canvas, w, None, &name, &sub, Some(("Settings", BtnAction::OpenSettings)));
        let host_pill = Rect::new(w - 620, 22, 344, 82);
        let host_lbl = format!("Host: {host} v");
        self.draw_button(canvas, host_pill, &host_lbl, false, BtnAction::OpenHostDropdown);

        let pad = 72;
        let full_w = w - pad * 2;
        let today = self.today_for_now();
        let queued = self.outbox_items.len();

        // Masthead: the date, the weather, one sentence on the day.
        let mut y = top + 50;
        let date_label = today
            .as_ref()
            .map(|t| t.date_label.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Today".to_string());
        let weather = today
            .as_ref()
            .and_then(|t| t.weather.first())
            .map(|wx| format!("{}  ·  {}", wx.temp, wx.short))
            .unwrap_or_default();
        let weather_w = if weather.is_empty() { 0 } else { self.fonts.measure_width(&weather, 32.0, false) + 40 };
        self.fonts.draw_serif(canvas, pad, y, &date_label, 88.0, SERIF_BOLD, BLACK, Some(full_w - weather_w));
        if !weather.is_empty() {
            self.fonts.draw_text(canvas, w - pad - weather_w + 40, y + 44, &weather, 32.0, false, DARK_GRAY, None);
        }
        y += 124;
        let summary = today.as_ref().map(|t| t.summary.clone()).unwrap_or_default();
        if !summary.is_empty() {
            y = self.draw_serif_block(canvas, pad, y, full_w, &summary, 40.0, SERIF_ITALIC, DARK_GRAY, 56, 2) + 14;
        }
        canvas.fill_rect(Rect::new(pad, y, full_w, 3), BLACK);
        let cols_top = y + 36;
        let cols_limit = 1560;
        self.buttons.push(HitButton {
            rect: Rect::new(pad, top + 30, full_w, cols_top - top - 40),
            action: BtnAction::RefreshToday,
        });

        let col_gap = 72;
        let col_w = (full_w - col_gap) / 2;
        let left_x = pad;
        let right_x = pad + col_w + col_gap;
        // Left: the calendar, then what to do.
        let mut ly = self.draw_section_label(canvas, left_x, cols_top, col_w, "TODAY");
        match today.as_ref() {
            Some(t) if !t.events.is_empty() => {
                for ev in t.events.iter().take(6) {
                    let time_w = if ev.time.is_empty() { 0 } else { 200 };
                    if time_w > 0 {
                        self.fonts.draw_text(canvas, left_x, ly + 9, &ev.time, 28.0, true, DARK_GRAY, Some(time_w - 16));
                    }
                    let title = self.fit_serif(&ev.title, 38.0, SERIF, col_w - time_w);
                    self.fonts.draw_serif(canvas, left_x + time_w, ly, &title, 38.0, SERIF, BLACK, None);
                    ly += 64;
                }
            }
            Some(t) if t.agent_ok => {
                self.fonts.draw_serif(canvas, left_x, ly, "Nothing on the calendar.", 36.0, SERIF_ITALIC, DARK_GRAY, Some(col_w));
                ly += 64;
            }
            Some(_) => {
                self.fonts.draw_serif(canvas, left_x, ly, "Your day is being written…", 36.0, SERIF_ITALIC, DARK_GRAY, Some(col_w));
                ly += 64;
            }
            None => {
                let note = if self.cfg.air_gap { "Air-gapped. Go online to see today." } else { "Waiting for the bridge…" };
                self.fonts.draw_serif(canvas, left_x, ly, note, 36.0, SERIF_ITALIC, DARK_GRAY, Some(col_w));
                ly += 64;
            }
        }
        let priorities = today.as_ref().map(|t| t.priorities.clone()).unwrap_or_default();
        if !priorities.is_empty() {
            ly = self.draw_section_label(canvas, left_x, ly + 30, col_w, "TO DO");
            for item in priorities.iter().take(5) {
                if ly > cols_limit - 100 {
                    break;
                }
                canvas.stroke_rect(Rect::new(left_x + 2, ly + 10, 30, 30), 3, BLACK);
                let top = ly;
                ly = self.draw_serif_block(canvas, left_x + 54, ly, col_w - 100, item, 36.0, SERIF, BLACK, 48, 2) + 16;
                self.draw_talk_key(canvas, Rect::new(left_x, top - 8, col_w, ly - top), item, "To do");
            }
        }

        // Right: what the agents did, then what is waiting on the owner.
        let mut ry = cols_top;
        let reviews = today.as_ref().map(|t| t.reviews.clone()).unwrap_or_default();
        if !reviews.is_empty() {
            ry = self.draw_section_label(canvas, right_x, ry, col_w, "TO REVIEW");
            for review in reviews.iter().take(3) {
                let style = if review.is_new() { SERIF_BOLD } else { SERIF };
                if review.is_new() {
                    canvas.fill_circle(right_x + 12, ry + 26, 10, BLACK);
                } else {
                    canvas.fill_circle(right_x + 12, ry + 26, 10, BLACK);
                    canvas.fill_circle(right_x + 12, ry + 26, 7, WHITE);
                }
                let title = self.fit_serif(&review.title, 36.0, style, col_w - 44);
                self.fonts.draw_serif(canvas, right_x + 44, ry, &title, 36.0, style, BLACK, None);
                let mut meta = format!("{}  ·  {}", review.sender(), review.time);
                if review.is_new() {
                    meta.push_str(if review.version > 1 { "  ·  new version" } else { "  ·  new" });
                }
                self.fonts.draw_text(canvas, right_x + 44, ry + 50, &meta, 24.0, false, DARK_GRAY, Some(col_w - 44));
                self.buttons.push(HitButton {
                    rect: Rect::new(right_x, ry - 6, col_w, 96),
                    action: BtnAction::OpenReview(review.id.clone()),
                });
                ry += 100;
            }
            ry += 26;
        }
        let away_top = ry;
        ry = self.draw_section_label(canvas, right_x, ry, col_w, "WHILE YOU WERE AWAY");
        let overnight = today.as_ref().map(|t| t.overnight.clone()).unwrap_or_default();
        let overnight_max = if reviews.is_empty() { 4 } else { 3 };
        if overnight.is_empty() {
            self.fonts.draw_serif(canvas, right_x, ry, "No new threads overnight.", 36.0, SERIF_ITALIC, DARK_GRAY, Some(col_w));
            ry += 64;
        }
        for thread in overnight.iter().take(overnight_max) {
            let title = self.fit_serif(&thread.title, 36.0, SERIF, col_w);
            self.fonts.draw_serif(canvas, right_x, ry, &title, 36.0, SERIF, BLACK, None);
            let meta = if thread.messages == 1 {
                format!("{}  ·  1 message", thread.time)
            } else {
                format!("{}  ·  {} messages", thread.time, thread.messages)
            };
            self.fonts.draw_text(canvas, right_x, ry + 50, &meta, 24.0, false, DARK_GRAY, Some(col_w));
            ry += 100;
        }
        self.buttons.push(HitButton {
            rect: Rect::new(right_x, away_top, col_w, (ry - away_top).max(1)),
            action: BtnAction::OpenChatHistory,
        });
        ry = self.draw_section_label(canvas, right_x, ry + 26, col_w, "WAITING ON YOU");
        let waiting = today.as_ref().map(|t| t.waiting.clone()).unwrap_or_default();
        let waiting_top = ry;
        if queued > 0 {
            let line = if queued == 1 { "1 note is waiting to send".to_string() } else { format!("{queued} notes are waiting to send") };
            canvas.fill_circle(right_x + 10, ry + 26, 7, BLACK);
            self.fonts.draw_serif(canvas, right_x + 40, ry, &line, 36.0, SERIF_BOLD, BLACK, Some(col_w - 40));
            ry += 60;
        }
        for item in waiting.iter().take(4) {
            if ry > cols_limit - 100 {
                break;
            }
            canvas.fill_circle(right_x + 10, ry + 26, 7, BLACK);
            let top = ry;
            ry = self.draw_serif_block(canvas, right_x + 40, ry, col_w - 86, item, 36.0, SERIF, BLACK, 48, 2) + 16;
            self.draw_talk_key(canvas, Rect::new(right_x, top - 8, col_w, ry - top), item, "Waiting on you");
        }
        if queued == 0 && waiting.is_empty() {
            self.fonts.draw_serif(canvas, right_x, ry, "Nothing is waiting on you.", 36.0, SERIF_ITALIC, DARK_GRAY, Some(col_w));
            ry += 64;
        }
        // The columns end where their text ends; the wallpaper takes what is left.
        let cols_bottom = (ly.max(ry) + 40).clamp(cols_top + 420, cols_limit);
        canvas.fill_rect(Rect::new(right_x - col_gap / 2, cols_top, 2, cols_bottom - cols_top - 30), RULE_GRAY);
        if queued > 0 {
            self.buttons.push(HitButton {
                rect: Rect::new(right_x, waiting_top, col_w, 60),
                action: BtnAction::OpenOutbox,
            });
        }

        // One row of apps.
        canvas.fill_rect(Rect::new(pad, cols_bottom, full_w, 2), RULE_GRAY);
        let apps_top = cols_bottom + 36;
        let cell_w = full_w / HOME_APPS.len() as i32;
        let icon_sz = 148;
        for (idx, (_, label, _)) in HOME_APPS.iter().enumerate() {
            let cx = pad + cell_w * idx as i32 + cell_w / 2;
            let icon_rect = Rect::new(cx - icon_sz / 2, apps_top, icon_sz, icon_sz);
            let icon = self.home_icon(idx);
            canvas.blit_fit_gray(&icon, icon_rect, false);
            self.fonts.draw_centered(canvas, cx, apps_top + icon_sz + 36, label, 27.0, true, BLACK, Some(cell_w - 8));
            self.buttons.push(HitButton {
                rect: Rect::new(cx - cell_w / 2 + 4, apps_top - 12, cell_w - 8, icon_sz + 76),
                action: home_app_action(idx),
            });
        }

        // Wallpaper, then the offline dock when there is something to say.
        let show_dock = self.cfg.air_gap || queued > 0;
        let art_bottom = if show_dock { h - 214 } else { h - 70 };
        // Sits on the bottom edge and never grows past a picture's natural shape.
        let art_h = (art_bottom - (apps_top + icon_sz + 100)).min(full_w * 14 / 25);
        if art_h >= 240 {
            self.draw_home_wallpaper(canvas, Rect::new(pad, art_bottom - art_h, full_w, art_h));
        }
        if show_dock {
            let bar_r = Rect::new(pad, h - 188, full_w, 128);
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
            self.fonts.draw_text(canvas, bar_r.x + 36, bar_r.y + 44, &headline, 30.0, true, BLACK, Some(bar_r.w - 520));
            if queued > 0 {
                let view_r = Rect::new(bar_r.x + bar_r.w - 468, bar_r.y + 20, 204, 88);
                self.draw_button(canvas, view_r, "Outbox", false, BtnAction::OpenOutbox);
            }
            let right_r = Rect::new(bar_r.x + bar_r.w - 248, bar_r.y + 20, 224, 88);
            if self.cfg.air_gap {
                self.draw_button(canvas, right_r, "Go Online", true, BtnAction::ToggleAirGap);
            } else {
                self.draw_button(canvas, right_r, "Sync Now", true, BtnAction::SyncOutbox);
            }
        }
    }

    /// Makes a line of the page something to tap: a small arrow at its end, and the whole row as the key.
    fn draw_talk_key(&mut self, canvas: &mut Canvas, row: Rect, item: &str, list: &'static str) {
        let (x, y) = (row.x + row.w - 22, row.y + 32);
        for i in 0..12 {
            canvas.fill_rect(Rect::new(x + i, y - 12 + i, 3, 3), DARK_GRAY);
            canvas.fill_rect(Rect::new(x + i, y + 12 - i, 3, 3), DARK_GRAY);
        }
        self.buttons.push(HitButton { rect: row, action: BtnAction::Discuss(item.to_string(), list) });
    }

    /// Opens a conversation about one line of the page, on a paper page of its own. The agent looks it up and
    /// begins; the owner goes on with the pen. The same line tapped again goes back to that page.
    pub(super) fn discuss(&mut self, item: String, list: &'static str, display: &mut Display) {
        self.sync_current_paper_page();
        if let Some(idx) = self.paper_pages.iter().rposition(|p| p.title == item && !p.is_blank()) {
            self.load_paper_page(idx);
            self.screen = Screen::Paper;
            self.render(display, Waveform::Gl16);
            return;
        }
        if self.pending_paper_job.is_some() {
            self.set_toast("An answer is still on its way. Tap again when it is there.");
            self.render(display, Waveform::Du);
            return;
        }
        self.start_new_paper(display);
        let top = self.paper_content_bottom_world_y(self.canvas_rect) + 40;
        self.paper_replies.push(PaperReply { text: item.clone(), start_y: top, host: "You".to_string(), ..Default::default() });
        if let Some(page) = self.paper_pages.get_mut(self.paper_page_idx) {
            page.title = item.clone();
        }
        self.sync_current_paper_page();
        self.store.save_paper_pages(&mut self.paper_pages);
        let ask = format!(
            "Let's talk about this line from my Today page, under \"{list}\": \"{item}\"\n\n\
             First look up what you know about it. Then tell me in a few short lines what it is about, what is still open and what you suggest as the next step, \
             and ask me the one thing you need from me. We are only talking: do not send, change, delete or decide anything until I say so."
        );
        self.send_paper_payload(Some(&ask), None, false, None, display);
    }

    // ---- Sleep cover --------------------------------------------------

    pub(super) fn draw_sleep_cover(&mut self, display: &mut Display) {
        self.buttons.clear();
        let w = display.width();
        let h = display.height();
        display.canvas.clear(WHITE);

        let clock = read_clock_hhmm();
        let batt = read_battery_percent()
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "Scribe".to_string());
        let mode_note = if self.cfg.air_gap {
            "Air-Gapped".to_string()
        } else {
            self.bridge_status.clone()
        };

        display.canvas.fill_rounded_rect(Rect::new(64, 64, w - 128, h - 128), 20, WHITE, Some((4, BLACK)));
        display.canvas.stroke_rect(Rect::new(80, 80, w - 160, h - 160), 2, BLACK);

        // A PIN means the owner wants nothing readable on a locked tablet.
        let locked = !self.cfg.pin_code.trim().is_empty();
        let (_, hour) = local_date_and_hour();
        let agenda = if locked { None } else { self.today_for_now() }.and_then(|t| {
            let show_tomorrow = hour >= 15;
            let (label, events) = if show_tomorrow {
                (format!("TOMORROW  ·  {}", weekday_of(&t.tomorrow_label)), t.tomorrow.clone())
            } else {
                (format!("TODAY  ·  {}", weekday_of(&t.date_label)), t.events.clone())
            };
            let has_any = !events.is_empty() || !t.summary.is_empty() || !t.waiting.is_empty();
            has_any.then_some((label, events, t))
        });

        let inner_x = 150;
        let inner_w = w - inner_x * 2;
        let art_top = 140;
        let footer_top = h - 330;
        let art_h = if agenda.is_some() { 1380 } else { footer_top - art_top - 30 };
        self.draw_sleep_wallpaper(&mut display.canvas, Rect::new(inner_x, art_top, inner_w, art_h));

        if let Some((label, events, t)) = agenda {
            let mut y = art_top + art_h + 56;
            display.canvas.fill_rect(Rect::new(inner_x, y, inner_w, 3), BLACK);
            y += 34;
            let col_gap = 70;
            let col_w = (inner_w - col_gap) / 2;
            let right_x = inner_x + col_w + col_gap;
            let bottom = footer_top - 20;

            let mut ly = self.draw_section_label(&mut display.canvas, inner_x, y, col_w, &label);
            if events.is_empty() {
                self.fonts.draw_serif(&mut display.canvas, inner_x, ly, "Nothing on the calendar.", 36.0, SERIF_ITALIC, DARK_GRAY, Some(col_w));
            }
            for ev in events.iter().take(6) {
                if ly > bottom - 56 {
                    break;
                }
                let time_w = if ev.time.is_empty() { 0 } else { 200 };
                if time_w > 0 {
                    self.fonts.draw_text(&mut display.canvas, inner_x, ly + 9, &ev.time, 28.0, true, DARK_GRAY, Some(time_w - 16));
                }
                let title = self.fit_serif(&ev.title, 38.0, SERIF, col_w - time_w);
                self.fonts.draw_serif(&mut display.canvas, inner_x + time_w, ly, &title, 38.0, SERIF, BLACK, None);
                ly += 62;
            }

            let mut ry = y;
            if !t.summary.is_empty() {
                ry = self.draw_section_label(&mut display.canvas, right_x, ry, col_w, "THE DAY");
                ry = self.draw_serif_block(&mut display.canvas, right_x, ry, col_w, &t.summary, 38.0, SERIF_ITALIC, BLACK, 54, 5) + 30;
            }
            if !t.waiting.is_empty() && ry < bottom - 120 {
                ry = self.draw_section_label(&mut display.canvas, right_x, ry, col_w, "WAITING ON YOU");
                for item in t.waiting.iter().take(3) {
                    if ry > bottom - 56 {
                        break;
                    }
                    display.canvas.fill_circle(right_x + 10, ry + 26, 7, BLACK);
                    let line = self.fit_serif(item, 36.0, SERIF, col_w - 40);
                    self.fonts.draw_serif(&mut display.canvas, right_x + 40, ry, &line, 36.0, SERIF, BLACK, None);
                    ry += 58;
                }
            }
        }

        let status_line = if self.outbox_items.is_empty() {
            format!("{clock}  ·  {batt}  ·  {mode_note}")
        } else {
            format!("{clock}  ·  {batt}  ·  {mode_note}  ·  {} queued offline", self.outbox_items.len())
        };
        display.canvas.fill_rect(Rect::new(w / 2 - 140, h - 300, 280, 3), BLACK);
        self.fonts.draw_centered(&mut display.canvas, w / 2, h - 238, &status_line, 32.0, false, BLACK, Some(w - 240));
        self.fonts.draw_centered(&mut display.canvas, w / 2, h - 172, "Tap screen or press power to wake", 26.0, false, DARK_GRAY, Some(w - 240));

        display.flush_full(Waveform::Gc16Full);
    }
}
