//! The Desk: every page an agent built, waiting for the owner's pen.
//!
//! The Desk screen lists the pages; the Review view puts one of them under
//! the pen. Both read `/api/review` on the bridge from a background thread,
//! and every verdict is sent from one too, so no tap waits on the network.
use super::*;
use crate::bridge::{DeskItem, DeskList};
use crate::font::{SERIF, SERIF_BOLD, SERIF_ITALIC};
use std::time::Duration;

const DESK_CACHE: &str = "cached_desk.json";
const DESK_RECHECK_SECS: u64 = 20;

pub(super) enum DeskMsg {
    List(Result<DeskList, String>),
    Approved { sender: String, result: Result<String, String> },
}

pub(super) fn load_desk_cache(store: &LocalStore) -> Option<DeskList> {
    serde_json::from_str(&store.load_text(DESK_CACHE)?).ok()
}

fn draw_tick(canvas: &mut Canvas, cx: i32, cy: i32, size: i32, thick: i32, color: u8) {
    canvas.draw_thick_line(cx - size, cy, cx - size / 3, cy + size * 2 / 3, thick, color);
    canvas.draw_thick_line(cx - size / 3, cy + size * 2 / 3, cx + size, cy - size * 2 / 3, thick, color);
}

impl App {
    // ---- Data ---------------------------------------------------------

    pub(super) fn kick_desk_refresh(&mut self, force: bool) {
        if !self.today_auto || self.cfg.air_gap {
            return;
        }
        if !force {
            if self.desk_fetching {
                return;
            }
            if let Some(next) = self.desk_next_check {
                if Instant::now() < next {
                    return;
                }
            }
        }
        self.desk_next_check = Some(Instant::now() + Duration::from_secs(DESK_RECHECK_SECS));
        self.desk_fetching = true;
        let cfg = self.cfg.clone();
        let base = self.bridge.cached_base();
        let tx = self.desk_tx.clone();
        std::thread::spawn(move || {
            let mut client = BridgeClient::with_cached_base(base);
            let _ = tx.send(DeskMsg::List(client.desk_list(&cfg)));
        });
    }

    /// Takes a fresh list and lines the easel up with it.
    fn take_desk_list(&mut self, list: DeskList) {
        let current = list
            .items
            .iter()
            .find(|i| !list.current_id.is_empty() && i.id == list.current_id)
            .cloned();
        let same_draft = matches!(
            (&self.desk_item, &current),
            (Some(old), Some(new)) if old.id == new.id && old.version == new.version
        );
        if !same_draft || self.desk_viewing == 0 {
            self.desk_viewing = current.as_ref().map(|c| c.version).unwrap_or(0);
        }
        if current.is_none() {
            self.desk_more = false;
        }
        self.desk_item = current;
        if let Ok(js) = serde_json::to_string(&list) {
            self.store.save_text(DESK_CACHE, &js);
        }
        self.desk = Some(list);
    }

    /// Takes finished background work. Returns true when it repainted.
    pub(super) fn poll_desk(&mut self, display: &mut Display) -> bool {
        if self.screen == Screen::Desk && !self.sleeping {
            self.kick_desk_refresh(false);
        }
        let mut painted = false;
        while let Ok(msg) = self.desk_rx.try_recv() {
            match msg {
                DeskMsg::List(res) => {
                    self.desk_fetching = false;
                    let Ok(list) = res else { continue };
                    let changed = self.desk.as_ref() != Some(&list);
                    self.take_desk_list(list);
                    if changed && self.screen == Screen::Desk && !self.sleeping {
                        self.render(display, Waveform::Gl16);
                        painted = true;
                    }
                }
                DeskMsg::Approved { sender, result } => {
                    match result {
                        Ok(text) if text.trim().is_empty() => self.set_toast(format!("{sender} has your approval.")),
                        Ok(text) => self.set_toast(format!("{sender} → {}", text.trim())),
                        Err(e) => self.set_toast(format!("Approval not delivered: {e}")),
                    }
                    self.kick_desk_refresh(true);
                    if matches!(self.screen, Screen::Desk | Screen::Builder | Screen::Home) && !self.sleeping {
                        self.render(display, Waveform::Du);
                        painted = true;
                    }
                }
            }
        }
        painted
    }

    fn has_builder_ink(&self) -> bool {
        !self.builder_strokes.is_empty() || !self.builder_labels.is_empty()
    }

    /// The page to turn to after this one: new pages first, then seen ones.
    fn next_desk_item(&self) -> Option<DeskItem> {
        let desk = self.desk.as_ref()?;
        let current = self.desk_item.as_ref().map(|i| i.id.as_str()).unwrap_or("");
        let waiting = |i: &&DeskItem| !i.is_answered() && i.id != current;
        desk.items
            .iter()
            .filter(waiting)
            .find(|i| i.is_new())
            .or_else(|| desk.items.iter().find(waiting))
            .cloned()
    }

    fn set_local_desk_state(&mut self, id: &str, state: &str, verdict: &str) {
        if let Some(desk) = self.desk.as_mut() {
            for item in desk.items.iter_mut().filter(|i| i.id == id) {
                item.state = state.to_string();
                item.verdict = verdict.to_string();
            }
            desk.unread = desk.items.iter().filter(|i| i.is_new()).count();
            desk.open = desk.items.iter().filter(|i| !i.is_answered()).count();
        }
        if let Some(item) = self.desk_item.as_mut().filter(|i| i.id == id) {
            item.state = state.to_string();
            item.verdict = verdict.to_string();
        }
        if state == "answered" {
            if let Some(today) = self.today.as_mut() {
                today.reviews.retain(|r| r.id != id);
            }
        }
    }

    // ---- Actions ------------------------------------------------------

    pub(super) fn open_desk(&mut self, display: &mut Display) {
        self.screen = Screen::Desk;
        self.kick_desk_refresh(true);
        self.render(display, Waveform::Gc16Full);
    }

    pub(super) fn open_review(&mut self, id: &str, display: &mut Display) {
        self.open_review_version(id, None, display);
    }

    /// Puts a desk page (its newest draft, or a kept older one) under the pen.
    pub(super) fn open_review_version(&mut self, id: &str, version: Option<u32>, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Go online to open pages from the agent.");
            self.render(display, Waveform::Du);
            return;
        }
        if self.has_builder_ink() {
            self.set_toast("Send or clear your ink on the current page first.");
            self.render(display, Waveform::Du);
            return;
        }
        self.draw_busy_banner(display, "Opening the page…");
        match self.bridge.review_open(&self.cfg, id, version) {
            Ok(opened) => {
                self.live_revision = opened.page.revision.clone();
                self.live_title = opened.page.title.clone();
                self.live_origin = opened.page.origin.clone().filter(|o| o.is_present());
                if let Some(today) = self.today.as_mut() {
                    for r in today.reviews.iter_mut().filter(|r| r.id == id) {
                        r.state = "seen".to_string();
                    }
                }
                self.take_desk_list(opened.list);
                if opened.viewing > 0 {
                    self.desk_viewing = opened.viewing;
                }
                self.desk_more = false;
                self.builder_view.reset();
                self.sync_builder_render_and_source(display);
                self.screen = Screen::Builder;
                self.render(display, Waveform::Gc16Full);
            }
            Err(e) => {
                self.set_toast(format!("Could not open the page: {e}"));
                self.render(display, Waveform::Gl16);
            }
        }
    }

    pub(super) fn desk_next(&mut self, display: &mut Display) {
        match self.next_desk_item() {
            Some(item) => self.open_review(&item.id, display),
            None => self.open_desk(display),
        }
    }

    /// Approves the page on the easel. The agent is told in the background.
    pub(super) fn desk_approve(&mut self, display: &mut Display) {
        let Some(item) = self.desk_item.clone() else {
            return;
        };
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Go online to send your approval.");
            self.render(display, Waveform::Du);
            return;
        }
        if self.has_builder_ink() {
            self.set_toast("Your markup is still on the page. Send it, or undo it to approve the page as it stands.");
            self.render(display, Waveform::Du);
            return;
        }
        let sender = item.sender();
        let note = if self.desk_viewing > 0 && self.desk_viewing < item.version {
            format!("Approved: version {} of \"{}\". Go ahead with that one.", self.desk_viewing, item.title)
        } else {
            format!("Approved: \"{}\" as it stands. Go ahead.", item.title)
        };
        let origin = self.live_origin.clone().filter(|o| o.is_present());
        let rev = self.live_revision.clone();
        let sess = self.cfg.active_builder_session().to_string();
        let cfg = self.cfg.clone();
        let base = self.bridge.cached_base();
        let tx = self.desk_tx.clone();
        let id = item.id.clone();
        let thread_sender = sender.clone();
        std::thread::spawn(move || {
            let mut client = BridgeClient::with_cached_base(base);
            let result = client.review_verdict(&cfg, &id, "approved").and_then(|_| match origin {
                Some(origin) => client
                    .send_note_with_origin(&cfg, &sess, Some(&note), None, Some("page-reply"), &rev, Some(&origin), "")
                    .map(|reply| reply.text),
                None => Ok(String::new()),
            });
            let _ = tx.send(DeskMsg::Approved { sender: thread_sender, result });
        });
        self.set_local_desk_state(&item.id, "answered", "approved");
        self.set_toast(format!("Approved · telling {sender}"));
        self.screen = Screen::Desk;
        self.render(display, Waveform::Gc16Full);
    }

    /// Takes a page off the desk for good.
    pub(super) fn desk_dismiss(&mut self, id: &str, display: &mut Display) {
        if self.cfg.air_gap {
            self.set_toast("Air-Gap ON · Go online to put pages away.");
            self.render(display, Waveform::Du);
            return;
        }
        if let Some(desk) = self.desk.as_mut() {
            desk.items.retain(|i| i.id != id);
            desk.unread = desk.items.iter().filter(|i| i.is_new()).count();
            desk.open = desk.items.iter().filter(|i| !i.is_answered()).count();
        }
        if self.desk_item.as_ref().is_some_and(|i| i.id == id) {
            self.desk_item = None;
            self.desk_more = false;
        }
        if let Some(today) = self.today.as_mut() {
            today.reviews.retain(|r| r.id != id);
        }
        let cfg = self.cfg.clone();
        let base = self.bridge.cached_base();
        let tx = self.desk_tx.clone();
        let id = id.to_string();
        self.desk_fetching = true;
        std::thread::spawn(move || {
            let mut client = BridgeClient::with_cached_base(base);
            let _ = tx.send(DeskMsg::List(client.review_dismiss(&cfg, &id)));
        });
        self.render(display, Waveform::Gl16);
    }

    /// The owner's ink or note went back to the agent.
    pub(super) fn desk_note_replied(&mut self) {
        if let Some(item) = self.desk_item.clone() {
            if !item.is_answered() {
                self.set_local_desk_state(&item.id, "answered", "replied");
            }
        }
        self.kick_desk_refresh(true);
    }

    // ---- The Desk -----------------------------------------------------

    pub(super) fn draw_desk(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        canvas.fill_rect(Rect::new(0, 0, w, h), WHITE);
        self.draw_panel(canvas, Rect::new(0, 0, w, 392));
        let pad = 84;
        let inner = w - pad * 2;
        let desk = self.desk.clone().unwrap_or_default();
        let answered = desk.items.iter().filter(|i| i.is_answered()).count();

        // Masthead
        self.draw_button(canvas, Rect::new(pad, 48, 200, 78), "< Home", false, BtnAction::GoHome);
        let library = self.builder_pages.len() + self.builder_deployed.len();
        let lib_lbl = if library == 0 { "Library".to_string() } else { format!("Library ({library})") };
        self.draw_button(canvas, Rect::new(w - pad - 250, 48, 250, 78), &lib_lbl, false, BtnAction::BuilderOpenPages);
        self.fonts.draw_embossed(canvas, pad - 4, 168, "The Desk", 112.0, SERIF_BOLD, None);
        let waiting = desk.open.saturating_sub(desk.unread);
        let status = if desk.items.is_empty() { "Nothing waiting" } else { "Pages from your agents" };
        self.fonts.draw_label(canvas, pad, 318, status, 23.0, DARK_GRAY, Some(inner - 660));
        // Readouts: one segmented meter per pile.
        let meters = [("NEW", desk.unread), ("WAITING", waiting), ("DONE", answered)];
        for (i, (name, count)) in meters.into_iter().enumerate() {
            let mx = w - pad - 600 + i as i32 * 208;
            let glass = Rect::new(mx, 176, 184, 168);
            canvas.fill_rounded_rect(glass, 12, WHITE, Some((2, KEY_EDGE)));
            self.fonts.draw_label(canvas, mx + 18, 190, name, 20.0, DARK_GRAY, None);
            self.fonts.draw_serif(canvas, mx + 16, 216, &format!("{count:02}"), 76.0, SERIF_BOLD, BLACK, None);
            for seg in 0..8 {
                let lit = (seg as usize) < count.min(8);
                canvas.fill_rect(Rect::new(mx + 18 + seg * 19, 312, 14, 16), if lit { BLACK } else { RULE_GRAY });
            }
        }

        // The easel: the page under the pen right now.
        let card = Rect::new(pad, 436, inner, 404);
        canvas.fill_rounded_rect(Rect::new(card.x, card.y + 8, card.w, card.h), 18, MID_GRAY, Some((2, KEY_EDGE)));
        canvas.fill_rounded_rect(card, 18, WHITE, Some((3, KEY_EDGE)));
        let thumb = Rect::new(card.x + 28, card.y + 28, 262, card.h - 56);
        canvas.fill_rect(thumb, LIGHT_BG);
        if let Some(img) = self.live_image.as_ref() {
            // The top of the page, at the frame's width.
            let top_h = (img.width as i32 * thumb.h / thumb.w).min(img.height as i32);
            let top = img.crop(Rect::new(0, 0, img.width as i32, top_h));
            canvas.blit_fit_gray(&top, thumb, false);
        }
        canvas.stroke_rect(thumb, 2, BLACK);
        let tx = thumb.x + thumb.w + 48;
        let tw = card.x + card.w - tx - 40;
        let easel = self.desk_item.clone();
        let ink = self.builder_strokes.len() + self.builder_labels.len();
        let ink_note = match ink {
            0 => "no markup yet".to_string(),
            1 => "1 markup in ink".to_string(),
            n => format!("{n} markups in ink"),
        };
        match (&easel, self.live_image.is_some()) {
            (Some(item), _) => {
                self.fonts.draw_label(canvas, tx, card.y + 34, "ON THE EASEL", 23.0, DARK_GRAY, Some(tw));
                let ty = self.draw_serif_block(canvas, tx, card.y + 84, tw, &item.title, 56.0, SERIF_BOLD, BLACK, 70, 2);
                let from = if item.session_title.is_empty() {
                    format!("From {}", item.sender())
                } else {
                    format!("From {}  ·  {}", item.sender(), item.session_title)
                };
                let from = self.fit_serif(&from, 34.0, SERIF_ITALIC, tw);
                self.fonts.draw_serif(canvas, tx, ty + 10, &from, 34.0, SERIF_ITALIC, DARK_GRAY, None);
                let draft = if item.version > 1 {
                    format!("Version {} of {}  ·  {}", self.desk_viewing.max(1), item.version, ink_note)
                } else {
                    format!("First draft  ·  {ink_note}")
                };
                self.fonts.draw_text(canvas, tx, card.y + card.h - 78, &draft, 27.0, false, DARK_GRAY, Some(tw - 390));
                let label = if item.is_answered() { "Open again" } else { "Continue review" };
                self.draw_button(canvas, Rect::new(card.x + card.w - 400, card.y + card.h - 124, 360, 92), label, true, BtnAction::BuilderBackToCanvas);
                self.buttons.push(HitButton { rect: card, action: BtnAction::BuilderBackToCanvas });
            }
            (None, true) => {
                self.fonts.draw_label(canvas, tx, card.y + 34, "ON THE EASEL  ·  YOUR OWN PAGE", 23.0, DARK_GRAY, Some(tw));
                let title = if self.live_title.is_empty() { "Untitled page".to_string() } else { self.live_title.clone() };
                self.draw_serif_block(canvas, tx, card.y + 84, tw, &title, 56.0, SERIF_BOLD, BLACK, 70, 2);
                self.fonts.draw_text(canvas, tx, card.y + card.h - 78, &ink_note, 27.0, false, DARK_GRAY, Some(tw - 390));
                self.draw_button(canvas, Rect::new(card.x + card.w - 400, card.y + card.h - 124, 360, 92), "Keep working", true, BtnAction::BuilderBackToCanvas);
                self.buttons.push(HitButton { rect: card, action: BtnAction::BuilderBackToCanvas });
            }
            (None, false) => {
                self.fonts.draw_label(canvas, tx, card.y + 34, "ON THE EASEL", 23.0, DARK_GRAY, Some(tw));
                self.fonts.draw_serif(canvas, tx, card.y + 96, "Nothing yet.", 56.0, SERIF_ITALIC, DARK_GRAY, Some(tw));
                self.draw_serif_block(canvas, tx, card.y + 180, tw, "Pick a page below, or sketch one of your own for an agent to build.", 34.0, SERIF, DARK_GRAY, 46, 2);
                self.draw_button(canvas, Rect::new(card.x + card.w - 400, card.y + card.h - 124, 360, 92), "Blank sketch", true, BtnAction::BuilderNewPage);
            }
        }

        // The pages, newest first within each pile.
        let dock_top = h - 196;
        let limit = dock_top - 30;
        let mut y = card.y + card.h + 64;
        let easel_id = easel.as_ref().map(|i| i.id.clone()).unwrap_or_default();
        let piles: [(&str, Vec<DeskItem>); 3] = [
            ("NEW", desk.items.iter().filter(|i| i.is_new()).cloned().collect()),
            ("WAITING ON YOU", desk.items.iter().filter(|i| !i.is_new() && !i.is_answered()).cloned().collect()),
            ("ANSWERED", desk.items.iter().filter(|i| i.is_answered()).cloned().collect()),
        ];
        let row_h = 128;
        if desk.items.is_empty() {
            self.fonts.draw_serif(canvas, pad, y + 30, "The desk is clear.", 60.0, SERIF_ITALIC, DARK_GRAY, Some(inner));
            let note = if self.cfg.air_gap {
                "Air-gapped. Go online to see what your agents have built."
            } else {
                "Whatever your agents build next will land here, ready for your pen."
            };
            self.draw_serif_block(canvas, pad, y + 130, inner, note, 36.0, SERIF, DARK_GRAY, 50, 2);
        }
        for (label, items) in piles {
            if items.is_empty() || y + 62 + row_h > limit {
                continue;
            }
            y = self.draw_section_label(canvas, pad, y, inner, label);
            let mut shown = 0;
            for item in &items {
                if y + row_h > limit {
                    break;
                }
                self.draw_desk_row(canvas, pad, y, inner, row_h, item, item.id == easel_id);
                y += row_h;
                shown += 1;
            }
            if shown < items.len() {
                let more = format!("and {} more", items.len() - shown);
                self.fonts.draw_serif(canvas, pad + 56, y + 4, &more, 30.0, SERIF_ITALIC, DARK_GRAY, None);
                y += 44;
            }
            y += 34;
        }

        // Dock
        self.draw_panel(canvas, Rect::new(0, dock_top, w, h - dock_top));
        let follow = if self.cfg.follow_agent { "Follow agent: On" } else { "Follow agent: Off" };
        let dock: [(&str, BtnAction); 4] = [
            ("Blank sketch", BtnAction::BuilderNewPage),
            ("Library", BtnAction::BuilderOpenPages),
            (follow, BtnAction::ToggleFollowAgent),
            ("Refresh", BtnAction::DeskRefresh),
        ];
        let gap = 24;
        let bw = (inner - gap * 3) / 4;
        for (i, (lbl, act)) in dock.into_iter().enumerate() {
            self.draw_button(canvas, Rect::new(pad + i as i32 * (bw + gap), dock_top + 40, bw, 96), lbl, false, act);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_desk_row(&mut self, canvas: &mut Canvas, x: i32, y: i32, w: i32, row_h: i32, item: &DeskItem, on_easel: bool) {
        let right = x + w;
        // Marker: a dot for new, a ring for seen, a tick once answered.
        let (mx, my) = (x + 18, y + 34);
        if item.is_answered() {
            draw_tick(canvas, mx, my, 14, 6, BLACK);
        } else {
            canvas.fill_circle(mx, my, 12, BLACK);
            if !item.is_new() {
                canvas.fill_circle(mx, my, 8, WHITE);
            }
        }
        // Right side: put-away, then the verdict stamp or the draft number.
        let away = Rect::new(right - 176, y + 18, 176, 68);
        self.draw_key(canvas, away, "Put away", 24.0, false);
        self.buttons.push(HitButton { rect: away, action: BtnAction::DeskDismiss(item.id.clone()) });
        let mut text_right = away.x - 32;
        let stamp = if item.is_answered() { item.verdict_label().to_uppercase() } else if item.version > 1 { format!("V{}", item.version) } else { String::new() };
        if !stamp.is_empty() {
            let sw = self.fonts.measure_label(&stamp, 21.0) + 40;
            let pill = Rect::new(text_right - sw, y + 28, sw, 48);
            let approved = item.verdict == "approved";
            canvas.fill_rounded_rect(pill, 8, if approved { BLACK } else { WHITE }, Some((3, BLACK)));
            self.fonts.draw_label(canvas, pill.x + 20, pill.y + 11, &stamp, 21.0, if approved { WHITE } else { BLACK }, None);
            text_right = pill.x - 28;
        }
        let tx = x + 56;
        let tw = text_right - tx;
        let style = if item.is_new() { SERIF_BOLD } else { SERIF };
        let color = if item.is_answered() { DARK_GRAY } else { BLACK };
        let title = self.fit_serif(&item.title, 42.0, style, tw);
        self.fonts.draw_serif(canvas, tx, y + 4, &title, 42.0, style, color, None);
        let mut meta = item.sender();
        if !item.session_title.is_empty() {
            meta.push_str(&format!("  ·  {}", item.session_title));
        }
        if !item.time.is_empty() {
            meta.push_str(&format!("  ·  {}", item.time));
        }
        if on_easel {
            meta.push_str("  ·  on the easel");
        } else if item.is_new() && item.version > 1 {
            meta.push_str("  ·  new version");
        }
        self.fonts.draw_mono_text(canvas, tx, y + 66, &meta, 22.0, DARK_GRAY, Some(tw));
        canvas.fill_rect(Rect::new(x, y + row_h - 14, w, 2), RULE_GRAY);
        self.buttons.push(HitButton {
            rect: Rect::new(x, y - 6, away.x - 20 - x, row_h - 12),
            action: BtnAction::OpenReview(item.id.clone()),
        });
    }

    // ---- Review view --------------------------------------------------

    /// Left and right edge of the title on a desk page.
    pub(super) fn review_strip_span(&self, w: i32) -> (i32, i32) {
        (250, if self.next_desk_item().is_some() { w - 296 } else { w - 44 })
    }

    /// Title, sender and ink count of the desk page under the pen.
    pub(super) fn draw_review_strip_text(&self, canvas: &mut Canvas, w: i32) {
        let Some(item) = self.desk_item.as_ref() else {
            return;
        };
        let (tx, right) = self.review_strip_span(w);
        let tw = right - tx;
        let title = self.fit_serif(&item.title, 46.0, SERIF_BOLD, tw);
        self.fonts.draw_embossed(canvas, tx, 12, &title, 46.0, SERIF_BOLD, None);
        let mut sub = format!("From {}", item.sender());
        if !item.session_title.is_empty() {
            sub.push_str(&format!("  ·  {}", item.session_title));
        }
        sub.push_str(&match self.builder_strokes.len() + self.builder_labels.len() {
            0 => "  ·  no markup yet".to_string(),
            1 => "  ·  1 markup".to_string(),
            n => format!("  ·  {n} markups"),
        });
        self.fonts.draw_mono_text(canvas, tx, 78, &sub, 22.0, DARK_GRAY, Some(tw));
    }

    /// One desk page under the pen: read it, mark it, give a verdict.
    pub(super) fn draw_review(&mut self, canvas: &mut Canvas, w: i32, h: i32) {
        let Some(item) = self.desk_item.clone() else {
            return;
        };
        let header_h = 128;
        self.draw_panel(canvas, Rect::new(0, 0, w, header_h));
        self.draw_button(canvas, Rect::new(28, 22, 190, 82), "< Desk", false, BtnAction::OpenDesk);
        if let Some(next) = self.next_desk_item() {
            let lbl = if next.is_new() { "Next new >" } else { "Next >" };
            self.draw_button(canvas, Rect::new(w - 268, 22, 240, 82), lbl, false, BtnAction::DeskNext);
        }
        self.draw_review_strip_text(canvas, w);
        let ink = self.builder_strokes.len() + self.builder_labels.len();

        // One row of verdicts: approve it, ask about it, or send the ink back.
        let bar_h = 104;
        let bar_y = header_h + 6;
        canvas.fill_rect(Rect::new(0, header_h, w, bar_h), PANEL);
        let pad_x = 18;
        let gap = 12;
        let unit = (w - pad_x * 2 - gap * 6) / 7;
        let erasing = self.builder_tool == BuilderTool::Erase;
        let (tool_lbl, tool_next) = if erasing { ("Pen", BuilderTool::Pen) } else { ("Erase", BuilderTool::Erase) };
        let send_lbl = if ink > 0 { "Send markup" } else { "Send" };
        let specs: [(&str, i32, bool, BtnAction); 6] = [
            ("Approve", 1, false, BtnAction::DeskApprove),
            ("Ask", 1, false, BtnAction::BuilderPrompt),
            ("Undo", 1, false, BtnAction::BuilderUndo),
            (tool_lbl, 1, false, BtnAction::BuilderSelectTool(tool_next)),
            ("More", 1, false, BtnAction::DeskToggleMore),
            (send_lbl, 2, true, BtnAction::BuilderApply),
        ];
        let mut bx = pad_x;
        for (lbl, units, primary, act) in specs {
            let bw = unit * units + gap * (units - 1);
            let r = Rect::new(bx, bar_y, bw, bar_h - 14);
            if lbl == "Approve" {
                let r = self.draw_key_blank(canvas, r, false);
                let tw = self.fonts.measure_width(lbl, 30.0, true);
                let start = r.x + (r.w - tw - 48) / 2;
                draw_tick(canvas, start + 16, r.y + r.h / 2 - 2, 15, 7, BLACK);
                self.fonts.draw_centered(canvas, start + 48 + tw / 2, r.y + r.h / 2, lbl, 30.0, true, BLACK, None);
                self.buttons.push(HitButton { rect: Rect::new(r.x, r.y, r.w, bar_h - 14), action: act });
            } else {
                self.draw_button(canvas, r, lbl, primary, act);
            }
            bx += bw + gap;
        }

        // Drafts strip: every kept version one tap away.
        let strip_y = bar_y + bar_h - 2;
        let strip_h = 74;
        canvas.fill_rect(Rect::new(0, strip_y - 4, w, strip_h + 6), LIGHT_BG);
        let mid = strip_y + strip_h / 2 - 2;
        let viewing = if self.desk_viewing == 0 { item.version } else { self.desk_viewing };
        let mut cx = pad_x + 10;
        canvas.fill_rect(Rect::new(cx, mid - 7, 14, 14), BLACK);
        cx += 30 + self.fonts.draw_label(canvas, cx + 30, mid - 15, "DRAFTS", 23.0, DARK_GRAY, None) + 26;
        for n in item.oldest_kept()..=item.version {
            let chip = Rect::new(cx, strip_y + 6, 96, strip_h - 18);
            let active = n == viewing;
            let (fill, fg) = if active { (BLACK, WHITE) } else { (WHITE, BLACK) };
            canvas.fill_rounded_rect(chip, 8, fill, Some((if active { 3 } else { 2 }, KEY_EDGE)));
            let vl = format!("V{n}");
            let vw = self.fonts.measure_label(&vl, 23.0);
            self.fonts.draw_label(canvas, chip.x + (chip.w - vw) / 2, chip.y + chip.h / 2 - 15, &vl, 23.0, fg, None);
            if !active {
                self.buttons.push(HitButton { rect: chip, action: BtnAction::DeskVersion(n) });
            }
            cx += chip.w + 12;
        }
        let state = if viewing < item.version {
            format!("An older draft  ·  the newest is v{}", item.version)
        } else if item.is_answered() {
            format!("{}  ·  open for more", item.verdict_label())
        } else {
            "Awaiting your verdict".to_string()
        };
        let sw = self.fonts.measure_label(&state, 22.0);
        self.fonts.draw_label(canvas, w - pad_x - 14 - sw, mid - 14, &state, 22.0, DARK_GRAY, None);

        let div_y = strip_y + strip_h + 2;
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
}
