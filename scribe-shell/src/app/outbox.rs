//! Notes written without a connection: they go out by themselves once there is one, and the answer
//! comes to the place on the page that was kept for it.
//!
//! One note at a time is sent from a background thread, so the pen never waits.
use super::*;
use crate::bridge::{PaperAttachmentMeta, SendReply};
use crate::storage::NoteToKeep;
use std::time::Duration;

const FIRST_WAIT: Duration = Duration::from_secs(15);
const LONGEST_WAIT: Duration = Duration::from_secs(300);
const REFUSED_WAIT: Duration = Duration::from_secs(60);
/// The ruled lines are this far apart. Writing moves down by whole lines to make room for an answer.
const LINE: i32 = 84;

enum OutboxMsg {
    NoLine,
    Refused(OutboxItem, String),
    Answered(OutboxItem, Box<Answer>),
}

#[derive(Default)]
struct Answer {
    reply: SendReply,
    pictures: Vec<(PaperAttachmentMeta, Vec<u8>)>,
    /// The page on the Desk, when the note changed it: title, revision, picture.
    page: Option<(String, String, Vec<u8>)>,
}

pub struct OutboxState {
    tx: mpsc::Sender<OutboxMsg>,
    rx: Receiver<OutboxMsg>,
    sending: bool,
    next_try: Option<Instant>,
    wait: Duration,
    refused: HashMap<String, (u32, Instant)>,
    arrived: Option<(OutboxItem, Box<Answer>)>,
}

impl OutboxState {
    pub(super) fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { tx, rx, sending: false, next_try: None, wait: FIRST_WAIT, refused: HashMap::new(), arrived: None }
    }

    /// Tries again `after` this time, whatever went wrong before.
    pub(super) fn hurry(&mut self, after: Duration) {
        self.next_try = Some(Instant::now() + after);
        self.wait = FIRST_WAIT;
        self.refused.clear();
    }
}

fn deliver(cfg: &ShellConfig, store: &LocalStore, item: &OutboxItem, session: &str) -> Result<Answer, String> {
    let mut client = BridgeClient::new();
    let mut answer = Answer::default();
    let blob = |file: &Option<String>| file.as_deref().and_then(|f| store.read_outbox_blob(f));
    match &item.payload {
        OutboxKind::Paper { text, intent, live_rev, png_file, send_id, .. } => {
            let name = if send_id.is_empty() { &item.id } else { send_id };
            answer.reply = client.send_note(cfg, session, text.as_deref(), blob(png_file).as_deref(), intent.as_deref(), live_rev, name)?;
            for meta in &answer.reply.attachments {
                if let Ok(png) = client.paper_attachment_render_png(cfg, &meta.id, meta.page.max(1), 1400) {
                    answer.pictures.push((meta.clone(), png));
                }
            }
            if answer.reply.page_changed {
                if let Ok(meta) = client.fetch_live_page_meta(cfg) {
                    if let Ok(png) = client.fetch_live_page_png(cfg, crate::fb::DEFAULT_WIDTH as i32, crate::fb::DEFAULT_HEIGHT as i32 - 248) {
                        answer.page = Some((meta.title, meta.revision, png));
                    }
                }
            }
        }
        OutboxKind::Art { mode, prompt, composite_file, strokes_file } => {
            let sent = client.art_send(cfg, mode, prompt, blob(composite_file).as_deref(), blob(strokes_file).as_deref())?;
            answer.reply.session_id = sent.session_id;
        }
    }
    Ok(answer)
}

fn is_builder_note(intent: &Option<String>) -> bool {
    matches!(intent.as_deref(), Some("build") | Some("redline"))
}

impl App {
    /// The settings for talking to `host`, also when another one is chosen at the moment.
    fn cfg_for_host(&self, host: &str) -> ShellConfig {
        let mut cfg = self.cfg.clone();
        if !host.is_empty() && host != cfg.active_host {
            cfg.active_host = host.to_string();
            cfg.active_host_label.clear();
        }
        cfg
    }

    /// Puts a note from page `page_idx` in the outbox and keeps a place for its answer: the empty
    /// answer that is already there, or a new one under everything on the page.
    pub(super) fn keep_paper_note(&mut self, page_idx: usize, slot: Option<usize>, note: NoteToKeep, crect: Rect) -> Result<(), String> {
        self.sync_current_paper_page();
        let Some(page) = self.paper_pages.get(page_idx) else { return Err("The page is gone".to_string()) };
        let (page_id, host) = (page.id.clone(), self.cfg.active_host.clone());
        let item = self.store.enqueue_paper(NoteToKeep { page_id: &page_id, host: &host, ..note })?;
        let label = self.cfg.active_host_label();
        let bottom = self.page_bottom_world_y(&self.paper_pages[page_idx], crect);
        self.edit_paper_page(page_idx, |page| {
            let slot = slot.filter(|i| page.replies.get(*i).is_some_and(|r| r.text.trim().is_empty())).unwrap_or_else(|| {
                page.replies.push(PaperReply { start_y: bottom + 44, ..Default::default() });
                page.replies.len() - 1
            });
            page.replies[slot].host = label;
            page.replies[slot].waiting = item.id;
        });
        self.store.save_paper_pages(&mut self.paper_pages);
        self.outbox_items = self.store.list_outbox();
        self.outbox.hurry(FIRST_WAIT);
        Ok(())
    }

    /// Changes a page, also the one that is open: what is on the screen follows, the view stays.
    pub(super) fn edit_paper_page(&mut self, idx: usize, change: impl FnOnce(&mut PaperPage)) {
        self.sync_current_paper_page();
        let Some(page) = self.paper_pages.get_mut(idx) else { return };
        change(page);
        page.touch();
        if idx == self.paper_page_idx {
            self.paper_strokes = page.strokes.clone();
            self.paper_replies = page.replies.clone();
            self.paper_attachments = page.attachments.clone();
            self.paper_sent_count = page.sent_count;
        }
    }

    /// The owner threw the note away: its place on the page goes too.
    pub(super) fn discard_outbox_item(&mut self, id: &str) {
        let Some(item) = self.outbox_items.iter().find(|i| i.id == id).cloned() else { return };
        self.store.remove_outbox_item(&item);
        self.outbox_items = self.store.list_outbox();
        if let Some(idx) = self.paper_pages.iter().position(|p| p.replies.iter().any(|r| r.waiting == id)) {
            self.edit_paper_page(idx, |page| page.replies.retain(|r| r.waiting != id));
            self.store.save_paper_pages(&mut self.paper_pages);
        }
    }

    /// The Sync key.
    pub(super) fn sync_outbox(&mut self, display: &mut Display) {
        let count = self.store.outbox_count();
        if self.cfg.air_gap {
            self.set_toast("Turn off Air-Gap Mode first to sync Outbox.");
        } else if count == 0 {
            self.outbox_items.clear();
            self.set_toast("Outbox is empty.");
        } else {
            self.outbox.hurry(Duration::ZERO);
            self.set_toast(if count == 1 { "Sending your note. You can go on.".to_string() } else { format!("Sending {count} notes. You can go on.") });
        }
        self.render(display, Waveform::Du);
    }

    /// Sends the next note when it is time, and brings answers to their pages. True when it painted.
    pub(super) fn poll_outbox(&mut self, display: &mut Display) -> bool {
        let mut painted = false;
        while let Ok(msg) = self.outbox.rx.try_recv() {
            self.outbox.sending = false;
            match msg {
                OutboxMsg::NoLine => {
                    self.outbox.next_try = Some(Instant::now() + self.outbox.wait);
                    self.outbox.wait = (self.outbox.wait * 2).min(LONGEST_WAIT);
                }
                OutboxMsg::Refused(item, why) => {
                    let times = self.outbox.refused.get(&item.id).map_or(0, |r| r.0) + 1;
                    self.outbox.refused.insert(item.id.clone(), (times, Instant::now() + REFUSED_WAIT * times.min(30)));
                    if times == 1 && !self.sleeping {
                        self.set_toast(format!("A waiting note did not get through: {why}. It stays in the Outbox and is tried again."));
                        self.render(display, Waveform::Du);
                        painted = true;
                    }
                }
                OutboxMsg::Answered(item, answer) => {
                    self.outbox.wait = FIRST_WAIT;
                    self.outbox.arrived = Some((item, answer));
                }
            }
        }
        // Writing may move to make room, so the answer waits until the pen rests.
        let pen_rests = self.active_paper_stroke.is_none() && self.drafts_dirty_at.is_none() && self.pending_paper_job.is_none();
        if pen_rests {
            if let Some((item, answer)) = self.outbox.arrived.take() {
                self.take_outbox_answer(&item, *answer, display);
                return true;
            }
        }
        self.send_next_from_outbox();
        painted
    }

    fn send_next_from_outbox(&mut self) {
        let now = Instant::now();
        if self.outbox_items.is_empty()
            || self.outbox.sending
            || self.outbox.arrived.is_some()
            || self.cfg.air_gap
            || self.sleeping
            || self.pending_paper_job.is_some()
            || self.outbox.next_try.is_some_and(|at| now < at)
        {
            return;
        }
        let Some(item) = self.outbox_items.iter().find(|i| self.outbox.refused.get(&i.id).is_none_or(|r| r.1 <= now)).cloned() else { return };
        let (cfg, session) = match &item.payload {
            OutboxKind::Paper { host, page_id, intent, .. } => {
                let cfg = self.cfg_for_host(host);
                let session = if is_builder_note(intent) {
                    cfg.active_builder_session().to_string()
                } else {
                    // Every page is a conversation of its own.
                    match self.paper_pages.iter().find(|p| p.id == *page_id) {
                        Some(page) => page.session_id.clone(),
                        None => cfg.active_notebook_session().to_string(),
                    }
                };
                (cfg, session)
            }
            OutboxKind::Art { .. } => (self.cfg.clone(), String::new()),
        };
        self.outbox.sending = true;
        let (tx, store) = (self.outbox.tx.clone(), self.store.clone());
        std::thread::spawn(move || {
            let msg = if BridgeClient::new().probe(&cfg).is_err() {
                OutboxMsg::NoLine
            } else {
                match deliver(&cfg, &store, &item, &session) {
                    Ok(answer) => OutboxMsg::Answered(item, Box::new(answer)),
                    Err(e) if is_connection_error(&e) => OutboxMsg::NoLine,
                    Err(e) => OutboxMsg::Refused(item, e),
                }
            };
            let _ = tx.send(msg);
        });
    }

    fn take_outbox_answer(&mut self, item: &OutboxItem, answer: Answer, display: &mut Display) {
        self.bridge_status = "Online".to_string();
        let mut said = "Your waiting note was answered. You find it under Chat.".to_string();
        let mut here = false;
        match &item.payload {
            OutboxKind::Paper { host, page_id, intent, .. } => {
                let session = answer.reply.session_id.clone();
                let cfg = self.cfg_for_host(host);
                if is_builder_note(intent) {
                    if !session.is_empty() && cfg.active_host == self.cfg.active_host {
                        self.cfg.set_active_builder_session(session);
                        self.save_cfg();
                    }
                    if let Some((title, revision, png)) = answer.page {
                        if let Ok(picture) = Canvas::decode_image(&png) {
                            self.store.save_cached_live(&title, &revision, Some(&png));
                            self.live_title = title;
                            self.live_revision = revision;
                            self.live_image = Some(picture);
                        }
                    }
                    said = format!("{} has your page edit.", cfg.active_host_label());
                } else if let Some(idx) = self.paper_pages.iter().position(|p| p.id == *page_id) {
                    self.answer_on_page(idx, &item.id, &cfg.active_host_label(), &answer, Self::paper_crect(display.width(), display.height()));
                    if !session.is_empty() && idx == self.paper_page_idx && cfg.active_host == self.cfg.active_host {
                        self.cfg.set_active_notebook_session(session);
                        self.save_cfg();
                    }
                    here = idx == self.paper_page_idx && self.screen == Screen::Paper;
                    said = format!("{} answered your note on page {}.", cfg.active_host_label(), idx + 1);
                    self.store.save_paper_pages(&mut self.paper_pages);
                }
            }
            OutboxKind::Art { .. } => said = "Your waiting picture is done. It is in the Gallery.".to_string(),
        }
        // Only now, with the answer on the disk, may the note go.
        self.store.remove_outbox_item(item);
        self.outbox_items = self.store.list_outbox();
        self.set_toast(said);
        if !self.sleeping {
            self.render(display, if here { Waveform::Gl16 } else { Waveform::Du });
        }
    }

    /// Writes an answer into its place. What is below moves down by whole lines when it needs more room.
    fn answer_on_page(&mut self, idx: usize, item_id: &str, host: &str, answer: &Answer, crect: Rect) {
        self.sync_current_paper_page();
        let bottom = self.page_bottom_world_y(&self.paper_pages[idx], crect);
        let kept = self.paper_pages[idx].replies.iter().find(|r| r.waiting == item_id).cloned();
        let top = kept.as_ref().map_or(bottom + 44, |r| r.start_y);
        let old_end = kept.as_ref().map_or(top, |r| self.reply_bottom_world_y(r, crect));
        let reply = PaperReply { text: clean_reply_for_paper(&answer.reply.text), start_y: top, host: host.to_string(), ..Default::default() };
        let mut end = if reply.text.trim().is_empty() { top } else { self.reply_bottom_world_y(&reply, crect) };
        let mut pictures = Vec::new();
        for (meta, png) in &answer.pictures {
            if let Some(picture) = self.build_paper_attachment_from_png(meta, png, end + 36, host, crect) {
                end = picture.start_y + picture.world_h;
                pictures.push(picture);
            }
        }
        let room = (end - old_end).max(0);
        let down = (room + LINE - 1) / LINE * LINE;
        let session = answer.reply.session_id.clone();
        self.edit_paper_page(idx, |page| {
            for stroke in page.strokes.iter_mut().filter(|s| s.points.iter().map(|p| p.1).min().is_some_and(|y| y >= top)) {
                stroke.points.iter_mut().for_each(|p| p.1 += down);
            }
            page.replies.iter_mut().filter(|r| r.start_y > top).for_each(|r| r.start_y += down);
            page.attachments.iter_mut().filter(|a| a.start_y > top).for_each(|a| a.start_y += down);
            match page.replies.iter_mut().find(|r| r.waiting == item_id) {
                Some(place) => *place = reply,
                None => page.replies.push(reply),
            }
            page.attachments.extend(pictures);
            if !session.is_empty() {
                page.session_id = session;
            }
        });
    }
}

/// The note never got there, or its answer never got back.
pub(super) fn is_connection_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    [
        "air-gap",
        "connect failed",
        "dns/resolve",
        "no address",
        "bridge url not configured",
        "write headers failed",
        "read status failed",
    ]
    .iter()
    .any(|sign| lower.contains(sign))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    /// A bridge that answers every note, and remembers what it was asked.
    fn small_bridge(answer: &'static str) -> (u16, Arc<Mutex<Vec<(String, String)>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        std::thread::spawn(move || {
            for socket in listener.incoming() {
                let mut socket = socket.unwrap();
                let mut raw = Vec::new();
                let mut part = [0u8; 65536];
                loop {
                    let n = socket.read(&mut part).unwrap_or(0);
                    raw.extend_from_slice(&part[..n]);
                    let text = String::from_utf8_lossy(&raw).into_owned();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else {
                        if n == 0 { break } else { continue }
                    };
                    let long = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap())).unwrap_or(0);
                    if body.len() >= long || n == 0 {
                        let first = head.lines().next().unwrap_or("").to_string();
                        let reply = if first.contains("/api/send") { answer } else { "{\"ok\":true,\"pages\":[]}" };
                        let agent = head.lines().find(|l| l.to_ascii_lowercase().starts_with("x-hermes-agent")).unwrap_or("").to_string();
                        seen.lock().unwrap().push((format!("{first} {agent}"), body.to_string()));
                        let _ = write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
                        break;
                    }
                }
            }
        });
        (port, asked)
    }

    fn shell(tag: &str, cfg: ShellConfig) -> (App, Display, PathBuf) {
        let dir = std::env::temp_dir().join(format!("hermes-outbox-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new(cfg, dir.join("config.json"));
        app.today_auto = false;
        app.screen = Screen::Paper;
        let mut display = Display::open_headless(crate::fb::DEFAULT_WIDTH, crate::fb::DEFAULT_HEIGHT);
        app.render(&mut display, Waveform::Gl16);
        (app, display, dir)
    }

    fn line(y: i32) -> Stroke {
        Stroke { points: vec![(200, y, 6), (600, y + 30, 6)], color: BLACK }
    }

    fn run_until(app: &mut App, display: &mut Display, done: impl Fn(&App) -> bool) {
        let started = Instant::now();
        while !done(app) {
            assert!(started.elapsed() < Duration::from_secs(20), "it never happened");
            app.drafts_dirty_at = None;
            app.tick_async(display);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    const LONG: &str = "{\"ok\":true,\"sessionId\":\"my3essvr-abc\",\"text\":\"One.\\n\\nTwo.\\n\\nThree.\\n\\nFour.\\n\\nFive.\"}";

    #[test]
    fn a_line_on_the_today_page_opens_a_talk_about_it_once() {
        let (port, asked) = small_bridge(LONG);
        let cfg = ShellConfig { active_host: "modesty".into(), onyx_bridge_url: format!("http://127.0.0.1:{port}"), notebook_session_id: "older-talk".into(), ..Default::default() };
        let (mut app, mut display, dir) = shell("talk", cfg);
        app.today = Some(crate::bridge::TodaySnapshot { date: String::new(), ..crate::bridge::TodaySnapshot::sample() });
        let today = app.today.clone().unwrap();
        let home = |app: &mut App, display: &mut Display| {
            app.screen = Screen::Home;
            app.last_tap_at = None; // the guard against double taps
            app.render(display, Waveform::Gl16);
            app.buttons.iter().filter_map(|b| matches!(&b.action, BtnAction::Discuss(..)).then(|| (b.rect, b.action.clone()))).collect::<Vec<_>>()
        };
        let rows = home(&mut app, &mut display);
        assert!(!today.priorities.is_empty() && !today.waiting.is_empty(), "the sample has both lists");
        assert_eq!(rows.len(), today.priorities.len().min(5) + today.waiting.len().min(4), "every line of both lists");
        let sends = |asked: &Arc<Mutex<Vec<(String, String)>>>| asked.lock().unwrap().iter().filter(|a| a.0.contains("/api/send")).map(|a| a.1.clone()).collect::<Vec<_>>();

        let pages = app.paper_pages.len();
        for (n, (row, action)) in [rows[0].clone(), rows[rows.len() - 1].clone()].into_iter().enumerate() {
            home(&mut app, &mut display);
            app.handle_tap(row.x + row.w / 2, row.y + row.h / 2, &mut display);
            run_until(&mut app, &mut display, |app| app.pending_paper_job.is_none());
            let BtnAction::Discuss(item, list) = action else { unreachable!() };
            assert!(app.screen == Screen::Paper);
            assert_eq!((app.paper_replies[0].host.as_str(), &app.paper_replies[0].text), ("You", &item));
            assert!(app.paper_replies[1].text.starts_with("One."), "the answer is under it");
            let sent = sends(&asked);
            assert_eq!(sent.len(), n + 1);
            assert!(sent[n].contains(&item) && sent[n].contains(list) && sent[n].contains("do not send, change, delete or decide"));
            assert!(!sent[n].contains("older-talk"), "a talk of its own");
        }
        assert_eq!(app.paper_pages.len(), pages + 2);

        home(&mut app, &mut display);
        app.handle_tap(rows[0].0.x + 20, rows[0].0.y + 20, &mut display);
        assert_eq!((app.paper_pages.len(), sends(&asked).len()), (pages + 2, 2), "tapped again it goes back to the same page");
        assert_eq!(app.paper_replies[0].text, today.priorities[0]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_talk_says_at_once_that_it_is_being_looked_up() {
        let (port, _) = small_bridge(LONG);
        let cfg = ShellConfig { active_host: "modesty".into(), onyx_bridge_url: format!("http://127.0.0.1:{port}"), ..Default::default() };
        let (mut app, mut display, dir) = shell("lookup", cfg);
        app.discuss("Water the plants".into(), "To do", &mut display);
        let dark = |display: &Display, app: &App| {
            let (_, y) = app.paper_view.world_to_screen(app.canvas_rect, 0, app.paper_replies[1].start_y);
            (y..y + 60).flat_map(|y| (100..900).map(move |x| (x, y))).filter(|(x, y)| display.panel.pixels[*y as usize * display.panel.width + *x as usize] == BLACK).count()
        };
        assert!(app.pending_paper_job.is_some() && app.paper_replies[1].text.is_empty());
        assert!(dark(&display, &app) > 2000, "large words where the answer will stand, already on the panel");
        run_until(&mut app, &mut display, |app| app.pending_paper_job.is_none());
        let after = display.panel.pixels.clone();
        app.render(&mut display, Waveform::Gl16);
        assert!(after == display.panel.pixels, "nothing of it stays behind");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_answer_that_comes_during_sleep_leaves_the_cover_alone() {
        let (port, _) = small_bridge(LONG);
        let cfg = ShellConfig { active_host: "modesty".into(), onyx_bridge_url: format!("http://127.0.0.1:{port}"), ..Default::default() };
        let (mut app, mut display, dir) = shell("asleep", cfg);
        app.discuss("Water the plants".into(), "To do", &mut display);
        app.sleeping = true;
        app.draw_sleep_cover(&mut display);
        let cover = display.panel.pixels.clone();
        run_until(&mut app, &mut display, |app| app.pending_paper_job.is_none());
        assert!(app.paper_replies[1].text.starts_with("One."), "the answer is kept");
        assert!(cover == display.panel.pixels, "the cover is still there");
        app.sleeping = false;
        app.render(&mut display, Waveform::Gl16);
        assert!(cover != display.panel.pixels);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_note_from_offline_is_answered_in_its_place_by_the_agent_it_was_for() {
        let (port, asked) = small_bridge(LONG);
        let cfg = ShellConfig {
            active_host: "modesty".into(),
            onyx_bridge_url: format!("http://127.0.0.1:{port}"),
            notebook_session_id: "first-talk".into(),
            air_gap: true,
            ..Default::default()
        };
        let (mut app, mut display, dir) = shell("place", cfg);
        app.paper_strokes.push(line(300));
        app.send_paper_ink(None, &mut display);
        assert_eq!(app.outbox_items.len(), 1);
        let place = app.paper_replies[0].clone();
        assert!(!place.waiting.is_empty() && place.start_y > 330);
        // The owner goes on writing right below, turns the page, and picks another agent before he is online.
        app.paper_strokes.push(line(place.start_y + 120));
        app.start_new_paper(&mut display);
        app.cfg.active_host = "primary".into();
        app.cfg.air_gap = false;
        app.sync_outbox(&mut display);
        run_until(&mut app, &mut display, |app| app.outbox_items.is_empty());

        let page = &app.store.load_paper_pages()[0];
        assert_eq!(page.replies.len(), 1);
        assert!(page.replies[0].text.starts_with("One.") && page.replies[0].waiting.is_empty());
        assert_eq!((page.replies[0].start_y, page.replies[0].host.as_str()), (place.start_y, "Modesty"));
        let end = app.reply_bottom_world_y(&page.replies[0], App::paper_crect(1860, 2480));
        assert_eq!(page.strokes[0], line(300), "what is above stays");
        assert!(page.strokes[1].points[0].1 > end, "what is below made room");
        assert_eq!((page.strokes[1].points[0].1 - place.start_y - 120) % LINE, 0, "and is still on its line");
        assert_eq!(page.session_id, "my3essvr-abc");
        let asked = asked.lock().unwrap();
        let (head, body) = asked.iter().find(|(head, _)| head.contains("/api/send")).unwrap();
        assert!(head.to_ascii_lowercase().contains("modesty"), "{head}");
        assert!(!body.contains("first-talk") && body.contains("sendId"), "{}", &body[..200.min(body.len())]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_note_that_finds_no_line_goes_out_later_under_the_same_name() {
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let cfg = ShellConfig { active_host: "modesty".into(), onyx_bridge_url: format!("http://127.0.0.1:{closed}"), ..Default::default() };
        let (mut app, mut display, dir) = shell("later", cfg);
        app.paper_strokes.push(line(300));
        app.send_paper_ink(None, &mut display);
        let name = app.pending_paper_job.as_ref().unwrap().send_id.clone();
        run_until(&mut app, &mut display, |app| app.pending_paper_job.is_none());
        assert_eq!((app.outbox_items.len(), app.paper_replies.len()), (1, 1));
        assert_eq!(app.paper_replies[0].waiting, app.outbox_items[0].id);

        let (port, asked) = small_bridge(LONG);
        app.cfg.onyx_bridge_url = format!("http://127.0.0.1:{port}");
        app.outbox.hurry(Duration::ZERO);
        run_until(&mut app, &mut display, |app| app.outbox_items.is_empty());
        assert!(app.paper_replies[0].text.starts_with("One."));
        assert!(asked.lock().unwrap().iter().any(|(_, body)| body.contains(&name)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_discarded_note_takes_its_place_with_it() {
        let (mut app, mut display, dir) = shell("discard", ShellConfig { air_gap: true, ..Default::default() });
        app.paper_strokes.push(line(300));
        app.send_paper_ink(None, &mut display);
        let id = app.outbox_items[0].id.clone();
        app.discard_outbox_item(&id);
        assert!(app.outbox_items.is_empty() && app.paper_replies.is_empty());
        assert_eq!(app.paper_strokes.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn changed_pages_are_copied_and_empty_ones_are_not() {
        copies_pages("copy", |cfg, url| cfg.onyx_bridge_url = url);
    }

    #[test]
    fn pages_are_copied_when_there_is_only_one_bridge() {
        copies_pages("copy-one", |cfg, url| cfg.bridge_url = url);
    }

    fn copies_pages(name: &str, set: fn(&mut ShellConfig, String)) {
        let (port, asked) = small_bridge(LONG);
        let mut cfg = ShellConfig::default();
        set(&mut cfg, format!("http://127.0.0.1:{port}"));
        let (mut app, mut display, dir) = shell(name, cfg);
        app.paper_strokes.push(line(300));
        app.start_new_paper(&mut display);
        app.pages.next_look = None;
        run_until(&mut app, &mut display, |app| app.copy_line_for_test() == "all copied to your computer");
        let puts: Vec<String> = asked.lock().unwrap().iter().filter(|(h, _)| h.starts_with("PUT")).map(|(h, _)| h.clone()).collect();
        assert_eq!(puts.len(), 1, "{puts:?}");
        assert!(puts[0].starts_with("PUT /api/paper/pages/page-1 "));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
