mod app;
mod bridge;
mod config;
mod fb;
mod font;
mod games;
mod http;
mod ink;
mod input;
mod keyboard;
mod remote;
mod storage;

use app::{App, ExitAction, FeedPost, Screen, Stroke};
use config::ShellConfig;
use fb::{Display, Waveform, BLACK, DEFAULT_HEIGHT, DEFAULT_WIDTH};
use input::{InputEvent, InputManager, PenTool};
use remote::{spawn_remote_server, RemoteCmd, RemoteState};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

/// Plays pen strokes and taps from a file, in real time, against a bridge, and saves what the panel
/// shows. For trying a whole flow without the tablet:
/// {"bridge": "http://127.0.0.1:18792", "key": "…", "host": "modesty", "steps": [{"tap": [x, y]}, {"pen": [[x, y, pressure], …]},
/// {"wait": ms}, {"until_idle": ms}, {"type": "text"}, {"open": "art"}, {"go": true}, {"shot": "name"}]}
fn run_sim_script(out_dir: &str, script: &str) -> Result<(), String> {
    use std::time::{Duration, Instant};
    let dir = PathBuf::from(out_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let script: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(script).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let text = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();
    let mut cfg = ShellConfig { bridge_url: text(&script["bridge"]), remote_key: text(&script["key"]), air_gap: script["bridge"].is_null(), ..Default::default() };
    if script["host"].is_string() {
        (cfg.active_host, cfg.onyx_bridge_url, cfg.onyx_remote_key) = (text(&script["host"]), cfg.bridge_url.clone(), cfg.remote_key.clone());
    }
    let mut display = Display::open_headless(DEFAULT_WIDTH, DEFAULT_HEIGHT);
    let mut app = App::new(cfg, dir.join("sim-config.json"));
    app.today_auto = false;
    app.render(&mut display, Waveform::Gc16Full);
    let turn = |app: &mut App, display: &mut Display| {
        app.flush_pending_pen(display);
        app.flush_idle_drafts();
        app.tick_async(display);
    };
    for step in script["steps"].as_array().ok_or("no steps")? {
        let started = Instant::now();
        let num = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0);
        if let Some(at) = step["tap"].as_array() {
            app.handle_event(InputEvent::FingerTap { x: num(&at[0]) as i32, y: num(&at[1]) as i32 }, &mut display);
            println!("tap {} {}: {:?}", at[0], at[1], started.elapsed());
            // Nobody taps faster, and the shell takes a faster second tap for a bounce.
            while started.elapsed() < Duration::from_millis(400) {
                turn(&mut app, &mut display);
                std::thread::sleep(Duration::from_millis(12));
            }
        } else if let Some(points) = step["pen"].as_array() {
            let tool = if step["end"] == "eraser" { PenTool::Eraser } else { PenTool::Pen };
            for (i, p) in points.iter().enumerate() {
                let (x, y, pressure) = (num(&p[0]) as i32, num(&p[1]) as i32, num(&p[2]) as f32);
                let ev = if i == 0 { InputEvent::PenDown { x, y, pressure, tool } } else { InputEvent::PenMove { x, y, pressure, tool } };
                app.handle_event(ev, &mut display);
                if i % 3 == 2 {
                    turn(&mut app, &mut display);
                }
            }
            if step["hold"].is_null() {
                app.handle_event(InputEvent::PenUp, &mut display);
            }
            turn(&mut app, &mut display);
        } else if step["wait"].is_number() || step["until_idle"].is_number() {
            let most = Duration::from_millis(num(&step["wait"]).max(num(&step["until_idle"])) as u64);
            let idle = |app: &App| app.art_idle() && app.pages_idle() && app.story_idle() && app.guess_idle();
            while started.elapsed() < most && !(step["until_idle"].is_number() && idle(&app)) {
                turn(&mut app, &mut display);
                std::thread::sleep(Duration::from_millis(12));
            }
            println!("waited {:?}, idle: {}, {}", started.elapsed(), idle(&app), app.pages_report());
        } else if step["type"].is_string() {
            let words = text(&step["type"]);
            let Some((kb, _)) = app.keyboard.as_mut() else { return Err("no keyboard to type on".to_string()) };
            kb.buffer = words;
            app.render(&mut display, Waveform::Du);
        } else if step["go"] == true {
            app.sim_yes(&mut display);
        } else if step["open"] == "art" {
            app.show_art(&mut display);
        } else if step["open"] == "paper" {
            app.screen = Screen::Paper;
            app.render(&mut display, Waveform::Gc16Full);
        } else if step["open"] == "story" {
            app.show_story(&mut display);
        } else if step["open"] == "games" {
            if let Some(seed) = step["seed"].as_u64() {
                app.games.reseed(seed);
            }
            app.screen = app::Screen::GamesHub;
            app.render(&mut display, Waveform::Gc16Full);
        } else if step["shot"].is_string() {
            let name = text(&step["shot"]);
            let panel = &display.panel;
            let stale = panel.pixels.iter().zip(&display.canvas.pixels).filter(|(a, b)| a != b).count();
            panel.save_png(&dir.join(format!("{name}.png")))?;
            println!("shot {name}: {stale} pixels differ from a fresh page");
        }
    }
    app.flush_all_drafts();
    Ok(())
}

fn run_sim_shots(out_dir: &str) -> Result<(), String> {
    let dir = PathBuf::from(out_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut cfg = ShellConfig::default();
    cfg.bridge_url = "http://100.64.0.10:8791".to_string();
    cfg.remote_key = "demo-key-placeholder".to_string();

    let mut display = Display::open_headless(DEFAULT_WIDTH, DEFAULT_HEIGHT);
    let mut app = App::new(cfg, dir.join("sim-config.json"));
    app.bridge_status = "Online".to_string();
    app.today_auto = false;
    app.today = Some(bridge::TodaySnapshot::sample());

    // 1. Home screen, once per wallpaper, then with no Today page yet
    app.screen = Screen::Home;
    for (idx, name) in ["01_home.png", "01b_home_modesty.png", "01c_home_ascii.png"].iter().enumerate() {
        app.wallpaper_idx = idx;
        app.render(&mut display, Waveform::Gc16Full);
        display.canvas.save_png(&dir.join(name))?;
    }
    app.today = None;
    app.wallpaper_idx = 0;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("01d_home_no_today.png"))?;
    app.today = Some(bridge::TodaySnapshot::sample());

    // 2. Paper screen with multi-turn back-and-forth (handwritten + typed YOU card + monospace ASCII + wrapped table)
    app.screen = Screen::Paper;
    app.paper_strokes.push(Stroke {
        color: BLACK,
        points: vec![
            (220, 200, 7), (270, 160, 8), (320, 205, 7), (380, 165, 8),
            (450, 195, 7), (520, 180, 7), (600, 190, 7),
        ],
    });
    app.paper_replies.push(storage::PaperReply {
        text: "# This week\nHere is what changed on the tablet:\n| Area | What Changed | Result |\n|---|---|---|\n| **Paper Streaming** | True OpenAI SSE -> NDJSON with tail-only `Waveform::Du` flushing and word boundaries | **Zero flicker** & live ink flow |\n| **Storage** | Per-page JSON under `drafts/paper-pages/` instead of 4.2 MB full rewrite | **280x faster** saves |\n```text\n  X | O |  \n ---+---+---\n    | X |  \n ---+---+---\n  O |   | X\n```\n> Tip: You can start handwriting your next turn while Modesty is still finishing.".to_string(),
        start_y: 250,
        host: "Modesty".to_string(),
        elapsed_ms: 2140,
        ..Default::default()
    });
    app.paper_replies.push(storage::PaperReply {
        text: "Nice! Now show me the next guess for Hangman.".to_string(),
        start_y: 1210,
        host: "You".to_string(),
        elapsed_ms: 0,
        ..Default::default()
    });
    app.paper_replies.push(storage::PaperReply {
        text: "Board's set — I'll take the first guess: **A**. Write `_ _ _  _ A _ _` below and tap **Send**.".to_string(),
        start_y: 1365,
        host: "Modesty".to_string(),
        elapsed_ms: 1380,
        ..Default::default()
    });
    app.status_log = vec![
        "> Sending handwritten note (5.8 KB) to Modesty…".to_string(),
        "> [ ○ ● ○ ]  Read \"hang man\" · Modesty writing · 18w  (1.2s)".to_string(),
    ];
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("02_paper.png"))?;
    app.status_log.clear();

    // 3. Paper screen with On-Screen Keyboard open via actual tap on the "Type" button (5th of 7 buttons)
    let type_x = 18 + 4 * ((DEFAULT_WIDTH as i32 - 36 - 84) / 7 + 14) + 60;
    app.handle_event(InputEvent::FingerTap { x: type_x, y: 185 }, &mut display);
    if let Some((ref mut kb, _)) = app.keyboard {
        kb.buffer = "Draft a calm morning note for Hermes".to_string();
    }
    app.render(&mut display, Waveform::Du);
    display.canvas.save_png(&dir.join("03_keyboard.png"))?;
    app.keyboard = None;

    // 4. Art Studio screen with brush strokes
    app.screen = Screen::Art;
    app.render(&mut display, Waveform::Gc16Full);
    for wave in [
        [(400, 800), (650, 520), (900, 800), (1150, 580), (1400, 800)],
        [(350, 900), (620, 930), (900, 905), (1180, 935), (1450, 900)],
    ] {
        let at = |i: usize| InputEvent::PenMove { x: wave[i].0, y: wave[i].1, pressure: 0.5, tool: PenTool::Pen };
        app.handle_event(InputEvent::PenDown { x: wave[0].0, y: wave[0].1, pressure: 0.4, tool: PenTool::Pen }, &mut display);
        (1..5).for_each(|i| app.handle_event(at(i), &mut display));
        app.handle_event(InputEvent::PenUp, &mut display);
    }
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("04_art_studio.png"))?;

    // 5. Settings screen
    app.screen = Screen::Settings;
    app.render(&mut display, Waveform::Gl16);
    display.canvas.save_png(&dir.join("05_settings.png"))?;

    // 6. Air-Gapped Home with queued offline outbox item
    app.cfg.air_gap = true;
    app.bridge_status = "Air-Gapped".to_string();
    let _ = app
        .store
        .enqueue_paper(storage::NoteToKeep { text: Some("Sketch architecture for offline e-ink OS"), ..Default::default() });
    app.outbox_items = app.store.list_outbox();
    app.screen = Screen::Home;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("06_airgap_home.png"))?;

    // 7. Power-button Sleep cover
    // enter_sleep moves on to the next wallpaper, so start one before the wanted one.
    for (idx, name) in ["07_sleep.png", "07b_sleep_modesty.png", "07c_sleep_ascii.png"].iter().enumerate() {
        app.wallpaper_idx = (idx + 2) % 3;
        app.enter_sleep(&mut display);
        display.canvas.save_png(&dir.join(name))?;
        app.sleeping = false;
    }
    app.today = None;
    app.wallpaper_idx = 0;
    app.enter_sleep(&mut display);
    display.canvas.save_png(&dir.join("07d_sleep_modesty_no_today.png"))?;
    app.sleeping = false;
    app.today = Some(bridge::TodaySnapshot::sample());
    app.cfg.air_gap = false;
    app.bridge_status = "Online".to_string();

    // 8. Dedicated Multi-Format Builder screen (dot-grid wireframe + Builder toolbar w/ Deploy)
    app.builder_pages = vec![
        bridge::BuilderPageSummary {
            id: "pg-demo-1".to_string(),
            title: "Executive Daily Brief".to_string(),
            format: "html".to_string(),
            page_count: 1,
            session_id: "sess-brief-1".to_string(),
            deploy_slug: "executive-daily-brief".to_string(),
            bytes: 4820,
            updated_at: "2026-11-29T14:50:00Z".to_string(),
        },
        bridge::BuilderPageSummary {
            id: "pg-demo-2".to_string(),
            title: "Q4 Client Engagement Letter".to_string(),
            format: "pdf".to_string(),
            page_count: 4,
            session_id: "sess-pdf-2".to_string(),
            deploy_slug: String::new(),
            bytes: 184200,
            updated_at: "2026-11-29T13:20:00Z".to_string(),
        },
        bridge::BuilderPageSummary {
            id: "pg-demo-3".to_string(),
            title: "Partner Memo Draft".to_string(),
            format: "docx".to_string(),
            page_count: 2,
            session_id: "sess-doc-3".to_string(),
            deploy_slug: String::new(),
            bytes: 42100,
            updated_at: "2026-11-29T12:15:00Z".to_string(),
        },
    ];
    app.builder_deployed = vec![
        bridge::DeployedArtifact {
            slug: "executive-daily-brief".to_string(),
            title: "Executive Daily Brief".to_string(),
            source_id: "pg-demo-1".to_string(),
            session_id: "sess-brief-1".to_string(),
            deploy_path: "/deployed/executive-daily-brief".to_string(),
            deployed_at: "2026-11-29T15:10:00Z".to_string(),
            bytes: 4820,
        },
    ];
    app.builder_active_page_id = Some("pg-demo-1".to_string());
    app.builder_tool = app::BuilderTool::Box;
    if let Some(hdr) = app::build_shape_stroke(app::BuilderTool::Box, 140, 210, 1720, 410) {
        app.builder_strokes.push(hdr);
    }
    if let Some(cols) = app::build_shape_stroke(app::BuilderTool::Split2, 140, 470, 1720, 1180) {
        app.builder_strokes.push(cols);
    }
    if let Some(div) = app::build_shape_stroke(app::BuilderTool::Line, 140, 1260, 1720, 1265) {
        app.builder_strokes.push(div);
    }
    if let Some(circ) = app::build_shape_stroke(app::BuilderTool::Circle, 1430, 520, 1650, 740) {
        app.builder_strokes.push(circ);
    }
    app.builder_labels.push(app::BuilderLabel { x: 180, y: 310, text: "MORNING DAILY BRIEF".into() });
    app.builder_labels.push(app::BuilderLabel { x: 180, y: 540, text: "STOCKS & METRICS".into() });
    app.builder_labels.push(app::BuilderLabel { x: 970, y: 540, text: "WEATHER".into() });
    app.screen = Screen::Builder;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("08_builder_blank.png"))?;

    // 9. Builder Pages drawer
    app.screen = Screen::BuilderPages;
    app.render(&mut display, Waveform::Gl16);
    display.canvas.save_png(&dir.join("09_builder_pages.png"))?;

    // 9b. The Desk, the Review view on a sample page, and a clear desk
    {
        let saved_strokes = std::mem::take(&mut app.builder_strokes);
        let saved_labels = std::mem::take(&mut app.builder_labels);
        let mut page = fb::Canvas::new(1860, 2600);
        page.clear(fb::WHITE);
        page.fill_rect(fb::Rect::new(110, 120, 1640, 12), BLACK);
        app.fonts.draw_serif(&mut page, 110, 170, "Quarter-end forecast", 104.0, font::SERIF_BOLD, BLACK, None);
        app.fonts.draw_serif(&mut page, 110, 310, "Second draft for Dana  ·  figures as of December 24", 40.0, font::SERIF_ITALIC, fb::DARK_GRAY, None);
        page.fill_rect(fb::Rect::new(110, 390, 1640, 3), BLACK);
        for (i, (label, value)) in [("Revenue", "$4.82M"), ("Gross margin", "61.4%"), ("Cash runway", "19 mo")].iter().enumerate() {
            let x = 110 + i as i32 * 560;
            page.fill_rounded_rect(fb::Rect::new(x, 450, 520, 300), 16, fb::WHITE, Some((4, BLACK)));
            app.fonts.draw_text(&mut page, x + 36, 480, label, 34.0, true, fb::DARK_GRAY, None);
            app.fonts.draw_serif(&mut page, x + 36, 560, value, 110.0, font::SERIF_BOLD, BLACK, None);
        }
        for row in 0..14 {
            let y = 860 + row * 96;
            page.fill_rect(fb::Rect::new(110, y, 1640, 2), fb::RULE_GRAY);
            page.fill_rect(fb::Rect::new(110, y + 36, 420 + (row * 53 % 260), 16), fb::DARK_GRAY);
            page.fill_rect(fb::Rect::new(1000, y + 36, 180, 16), fb::MID_GRAY);
            page.fill_rect(fb::Rect::new(1300, y + 36, 180, 16), fb::MID_GRAY);
            page.fill_rect(fb::Rect::new(1570, y + 36, 180, 16), BLACK);
        }
        app.live_image = Some(page);
        app.live_title = "Quarter-end forecast, second draft".to_string();
        let desk = bridge::DeskList::sample();
        app.desk_item = desk.items.first().cloned();
        app.desk_viewing = 3;
        app.desk = Some(desk);
        app.screen = Screen::Desk;
        app.render(&mut display, Waveform::Gc16Full);
        display.canvas.save_png(&dir.join("09b_desk.png"))?;

        app.builder_strokes.push(Stroke {
            color: BLACK,
            points: vec![(1180, 880, 8), (1330, 850, 9), (1560, 900, 8), (1620, 1010, 8), (1500, 1090, 9), (1260, 1080, 8), (1150, 990, 8), (1180, 880, 8)],
        });
        app.builder_strokes.push(Stroke {
            color: BLACK,
            points: vec![(1150, 1100, 7), (1040, 1230, 8), (980, 1330, 7)],
        });
        app.screen = Screen::Builder;
        app.render(&mut display, Waveform::Gc16Full);
        display.canvas.save_png(&dir.join("09c_review.png"))?;
        app.desk_viewing = 2;
        app.render(&mut display, Waveform::Gc16Full);
        display.canvas.save_png(&dir.join("09d_review_older_draft.png"))?;
        app.desk_viewing = 3;
        app.desk_more = true;
        app.render(&mut display, Waveform::Gc16Full);
        display.canvas.save_png(&dir.join("09e_review_all_tools.png"))?;
        app.desk_more = false;

        app.builder_strokes.clear();
        app.live_image = None;
        app.live_title.clear();
        app.desk_item = None;
        app.desk = Some(bridge::DeskList::default());
        app.screen = Screen::Desk;
        app.render(&mut display, Waveform::Gc16Full);
        display.canvas.save_png(&dir.join("09f_desk_clear.png"))?;
        app.desk = None;
        app.builder_strokes = saved_strokes;
        app.builder_labels = saved_labels;
    }

    // 10. Builder HTML Source inspector
    app.live_title = "Weekly Meal & Habit Dashboard".to_string();
    app.live_html_source = "<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\">\n  <title>Weekly Meal & Habit Dashboard</title>\n  <style>\n    body { font-family: Georgia, serif; margin: 2rem; color: #111; }\n    .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 1.5rem; }\n    .card { border: 2px solid #111; padding: 1rem; }\n  </style>\n</head>\n<body>\n  <h1>Weekly Plan</h1>\n  <div class=\"grid\">\n    <section class=\"card\"><h2>Meals</h2></section>\n    <section class=\"card\"><h2>Habits</h2></section>\n  </div>\n</body>\n</html>".to_string();
    app.screen = Screen::BuilderCode;
    app.render(&mut display, Waveform::Gl16);
    display.canvas.save_png(&dir.join("10_builder_code.png"))?;

    // 11. Executive Wake PIN Lock screen
    app.cfg.pin_code = "1234".to_string();
    app.screen = Screen::PinLock;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("11_pin_lock.png"))?;

    // 12. Fleet Host Selector Dropdown overlay on Home
    app.screen = Screen::Home;
    app.host_dropdown_open = true;
    app.render(&mut display, Waveform::Gl16);
    display.canvas.save_png(&dir.join("12_host_dropdown.png"))?;
    app.host_dropdown_open = false;

    // 13. Curated Newspaper screen
    app.screen = Screen::Newspaper;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("13_newspaper.png"))?;

    // 14. Dedicated Excel / Sheets screen with formulas & citations
    let mut cells = std::collections::HashMap::new();
    cells.insert("A1".into(), bridge::SheetCell { raw: "Line Item".into(), value: "Line Item".into(), citation: None });
    cells.insert("B1".into(), bridge::SheetCell { raw: "Q3 Actual".into(), value: "Q3 Actual".into(), citation: None });
    cells.insert("C1".into(), bridge::SheetCell { raw: "Q4 Forecast".into(), value: "Q4 Forecast".into(), citation: None });
    cells.insert("D1".into(), bridge::SheetCell { raw: "Variance".into(), value: "Variance".into(), citation: None });
    cells.insert("A2".into(), bridge::SheetCell { raw: "Advisory".into(), value: "Advisory".into(), citation: None });
    cells.insert("B2".into(), bridge::SheetCell {
        raw: "84000".into(),
        value: "84000".into(),
        citation: Some(bridge::CellCitation {
            source: "Q3 Firm Trial Balance p.4".into(),
            url: String::new(),
            note: "Verified recurring retainers".into(),
            verified_by: "Hermes".into(),
        }),
    });
    cells.insert("C2".into(), bridge::SheetCell { raw: "92000".into(), value: "92000".into(), citation: None });
    cells.insert("D2".into(), bridge::SheetCell { raw: "=C2-B2".into(), value: "8000".into(), citation: None });
    cells.insert("A3".into(), bridge::SheetCell { raw: "Tax & CPA".into(), value: "Tax & CPA".into(), citation: None });
    cells.insert("B3".into(), bridge::SheetCell { raw: "61500".into(), value: "61500".into(), citation: None });
    cells.insert("C3".into(), bridge::SheetCell { raw: "68000".into(), value: "68000".into(), citation: None });
    cells.insert("D3".into(), bridge::SheetCell { raw: "=C3-B3".into(), value: "6500".into(), citation: None });
    cells.insert("A4".into(), bridge::SheetCell { raw: "Net Total".into(), value: "Net Total".into(), citation: None });
    cells.insert("B4".into(), bridge::SheetCell { raw: "=SUM(B2:B3)".into(), value: "145500".into(), citation: None });
    cells.insert("C4".into(), bridge::SheetCell { raw: "=SUM(C2:C3)".into(), value: "160000".into(), citation: None });
    cells.insert("D4".into(), bridge::SheetCell { raw: "=C4-B4".into(), value: "14500".into(), citation: None });
    app.workbook = Some(bridge::Workbook {
        id: "wb-demo".into(),
        title: "Executive Firm Forecast".into(),
        session_id: "sheet-demo".into(),
        active_sheet: 0,
        sheets: vec![
            bridge::SheetTab { name: "Forecast".into(), cols: 6, rows: 16, cells },
            bridge::SheetTab { name: "Q3 Trial Bal".into(), cols: 6, rows: 16, cells: std::collections::HashMap::new() },
            bridge::SheetTab { name: "AJEs".into(), cols: 6, rows: 16, cells: std::collections::HashMap::new() },
            bridge::SheetTab { name: "Citations".into(), cols: 6, rows: 16, cells: std::collections::HashMap::new() },
        ],
    });
    app.sheet_selected_cell = "B2".into();
    app.screen = Screen::Sheets;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("14_sheets.png"))?;

    // 16. Sheets with Big Accounting Numpad open
    app.sheet_selected_cell = "C4".into();
    app.sheet_numpad_buf = "=SUM(C2:C3)".into();
    app.sheet_numpad_open = true;
    app.render(&mut display, Waveform::Du);
    display.canvas.save_png(&dir.join("16_sheets_numpad.png"))?;
    app.sheet_numpad_open = false;

    // 17. Local Excel File Browser
    app.sheet_files = vec![
        bridge::ExcelFileEntry {
            name: "workpaper.xlsx".into(),
            folder: "Home".into(),
            path: "/demo/workpaper.xlsx".into(),
            size: 48200,
            ext: "xlsx".into(),
            updated_at: "2026-11-29T18:00:00Z".into(),
        },
        bridge::ExcelFileEntry {
            name: "Q4_Trial_Balance.xlsx".into(),
            folder: "Documents/Spreadsheets".into(),
            path: "/demo/Q4_Trial_Balance.xlsx".into(),
            size: 134500,
            ext: "xlsx".into(),
            updated_at: "2026-11-28T15:30:00Z".into(),
        },
    ];
    app.screen = Screen::SheetFiles;
    app.render(&mut display, Waveform::Gl16);
    display.canvas.save_png(&dir.join("17_sheets_files.png"))?;

    // 15. Builder with slide-up Handwritten Prompt Pad open
    app.screen = Screen::Builder;
    app.builder_prompt_pad_open = true;
    app.builder_prompt_strokes.push(Stroke {
        color: BLACK,
        points: vec![
            (180, 140, 7), (260, 105, 8), (340, 145, 7), (430, 110, 8),
            (540, 142, 7), (650, 118, 8), (780, 138, 7),
        ],
    });
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("15_builder_handwrite_prompt.png"))?;
    app.builder_prompt_pad_open = false;

    // 16. X.com Feed
    app.screen = Screen::XFeed;
    app.feed_posts = vec![
        FeedPost { handle: "@jack · 2h".to_string(), text: "Building local-first tools. Hermes on the Scribe is coming along nicely — e-ink, keyless, no cloud.".to_string() },
        FeedPost { handle: "@workbench · 4h".to_string(), text: "Paper, Builder and now the X Feed all run offline first.".to_string() },
        FeedPost { handle: "@papertrail · 6h".to_string(), text: "Read the morning brief on paper today. Coffee count: 2.".to_string() },
        FeedPost { handle: "@modesty · 9h".to_string(), text: "New X Feed app is live on the home grid. Scroll with Up/Down or swipe.".to_string() },
    ];
    app.feed_loaded = true;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("16_xfeed.png"))?;

    // 17. Reader with Margin AI Drawer
    app.screen = Screen::Reader;
    app.reader_doc = Some(bridge::ReaderDoc {
        id: "rd-demo00000001".to_string(),
        title: "Attention Is All You Need (arXiv 1706.03762)".to_string(),
        name: "1706.03762.pdf".to_string(),
        path: "~/Downloads/1706.03762.pdf".to_string(),
        folder: "~/Downloads".to_string(),
        format: "pdf".to_string(),
        page_count: 15,
        last_page: 4,
    });
    app.reader_page = 4;
    app.reader_margin_reply = "Scaled Dot-Product Attention divides QK^T by sqrt(d_k) to prevent large dot products from pushing softmax into tiny-gradient saturation regions. Multi-Head Attention runs h parallel projections so the model attends to multiple subspaces at once.".to_string();
    app.reader_drawer_open = true;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("17_reader.png"))?;
    app.reader_drawer_open = false;

    // 18. Fleet Ops Mission Control
    app.screen = Screen::FleetOps;
    app.fleet_ops = Some(bridge::FleetOpsSnapshot {
        local_id: "workstation".to_string(),
        bridge_uptime_sec: 14200,
        session_count: 24,
        online_count: 3,
        total_count: 4,
        vitals: bridge::FleetOpsVitals {
            hostname: "workstation-linux".to_string(),
            platform: "linux x86_64".to_string(),
            cpu_count: 32,
            load1: 1.42,
            load5: 1.18,
            mem_used_gb: 28.4,
            mem_total_gb: 128.0,
            mem_pct: 22,
            uptime_sec: 86400 * 3 + 7200,
            disk: Some(bridge::FleetOpsDisk { total_gb: 2000.0, used_gb: 740.0, avail_gb: 1260.0, used_pct: 37 }),
            gpus: vec![bridge::FleetOpsGpu {
                name: "RTX PRO 6000".to_string(),
                util_pct: 64,
                mem_used_mb: 34816,
                mem_total_mb: 98304,
                temp_c: 58,
            }],
        },
        hosts: vec![
            bridge::FleetOpsHost { id: "primary".into(), label: "Primary Host".into(), machine: "workstation-linux".into(), is_local: true, reachable: true, status: "online".into(), latency_ms: 2 },
            bridge::FleetOpsHost { id: "desktop".into(), label: "Desktop Bridge".into(), machine: "desktop-win".into(), is_local: false, reachable: true, status: "online".into(), latency_ms: 14 },
            bridge::FleetOpsHost { id: "modesty".into(), label: "Modesty".into(), machine: "barbatos-tir".into(), is_local: false, reachable: true, status: "online".into(), latency_ms: 9 },
            bridge::FleetOpsHost { id: "mini".into(), label: "Mac Mini".into(), machine: "mac-mini".into(), is_local: false, reachable: false, status: "offline".into(), latency_ms: 2200 },
        ],
        recent_sessions: vec![
            bridge::FleetOpsSession { id: "s1".into(), title: "Hermes Scribe OS Release Build".into(), message_count: 18, updated_at: "now".into() },
            bridge::FleetOpsSession { id: "s2".into(), title: "RTX PRO 6000 Nightly Eval Sweep".into(), message_count: 9, updated_at: "1h ago".into() },
        ],
    });
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("18_fleet_ops.png"))?;

    // 19. Hermes Arcade Hub
    app.games.stats.wordle_won = 14;
    app.games.stats.wordle_streak = 7;
    app.games.stats.wordle_best_streak = 11;
    app.games.stats.best_2048 = 4096;
    app.games.stats.chess_won = 5;
    app.screen = Screen::GamesHub;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("19_games_hub.png"))?;

    // 20. Wordle mid-game
    app.screen = Screen::GamePlay;
    app.games.active = games::GameKind::Wordle;
    app.games.wordle.target = *b"SHORE";
    app.games.wordle.guesses.clear();
    app.games.wordle.current.clear();
    for ch in "CRANE".chars() {
        games::word_games::wordle_key(&mut app.games, ch);
    }
    games::word_games::wordle_enter(&mut app.games);
    for ch in "STONE".chars() {
        games::word_games::wordle_key(&mut app.games, ch);
    }
    games::word_games::wordle_enter(&mut app.games);
    for ch in "SHO".chars() {
        games::word_games::wordle_key(&mut app.games, ch);
    }
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("20_wordle.png"))?;

    // 21. Connections
    app.games.active = games::GameKind::Connections;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("21_connections.png"))?;

    // 22. Mini Crossword
    app.games.active = games::GameKind::Crossword;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("22_crossword.png"))?;

    // 23. Chess
    app.games.active = games::GameKind::Chess;
    games::board_games::chess_tap(&mut app.games, 6, 4); // select e2 pawn
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("23_chess.png"))?;

    // 24. Sudoku
    app.games.active = games::GameKind::Sudoku;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("24_sudoku.png"))?;

    // 25. 2048
    app.games.active = games::GameKind::Game2048;
    app.games.g2048.grid = [[2, 4, 16, 32], [8, 64, 128, 256], [4, 16, 512, 1024], [2, 0, 8, 2048]];
    app.games.g2048.score = 18420;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("25_2048.png"))?;

    // 26. Manga Library Series Shelf (loads real covers from ~/manga/covers if available!)
    app.manga_series = vec![
        bridge::MangaSeriesSummary { id: "ms-berserk".into(), title: "Berserk".into(), chapter_count: 150, read_count: 14, has_cover: true, last_chapter_id: "mc-b15".into(), last_chapter_label: "Ch. 15".into(), last_page: 8, started: true },
        bridge::MangaSeriesSummary { id: "ms-vagabond".into(), title: "Vagabond".into(), chapter_count: 112, read_count: 4, has_cover: true, last_chapter_id: "mc-v5".into(), last_chapter_label: "Ch. 5".into(), last_page: 1, started: true },
        bridge::MangaSeriesSummary { id: "ms-hxh".into(), title: "Hunter x Hunter".into(), chapter_count: 411, read_count: 0, has_cover: true, last_chapter_id: "mc-h1".into(), last_chapter_label: "Ch. 1".into(), last_page: 1, started: false },
        bridge::MangaSeriesSummary { id: "ms-trigun".into(), title: "Trigun Maximum".into(), chapter_count: 98, read_count: 0, has_cover: true, last_chapter_id: "mc-t1".into(), last_chapter_label: "Ch. 1".into(), last_page: 1, started: false },
        bridge::MangaSeriesSummary { id: "ms-kenshin".into(), title: "Rurouni Kenshin".into(), chapter_count: 39, read_count: 0, has_cover: true, last_chapter_id: "mc-k1".into(), last_chapter_label: "Ch. 1".into(), last_page: 1, started: false },
        bridge::MangaSeriesSummary { id: "ms-champloo".into(), title: "Samurai Champloo".into(), chapter_count: 10, read_count: 10, has_cover: true, last_chapter_id: "mc-c10".into(), last_chapter_label: "Ch. 10".into(), last_page: 1, started: true },
    ];
    for (id, file) in [
        ("ms-berserk", "Berserk.jpg"),
        ("ms-vagabond", "Vagabond.jpg"),
        ("ms-hxh", "Hunter x Hunter.jpg"),
        ("ms-trigun", "Trigun Maximum.jpg"),
        ("ms-kenshin", "Rurouni Kenshin.jpg"),
        ("ms-champloo", "Samurai Champloo.jpg"),
    ] {
        let cover = format!("{}/manga/covers/{file}", std::env::var("HOME").unwrap_or_default());
        if let Ok(bytes) = std::fs::read(cover) {
            if let Ok(img) = fb::Canvas::decode_image(&bytes) {
                app.manga_cover_cache.insert(id.to_string(), img);
            }
        }
    }
    app.screen = Screen::MangaSeries;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("26_manga_shelf.png"))?;

    // 27. Manga Series Chapters screen
    app.manga_active_series = Some(app.manga_series[0].clone());
    app.manga_chapters = (1..=18)
        .map(|n| bridge::MangaChapterSummary {
            id: format!("mc-b{n}"),
            series_id: "ms-berserk".into(),
            num: n as f64,
            label: format!("Ch. {n}"),
            kind: "dir".into(),
            page_count: 24,
            last_page: if n == 15 { 8 } else { 1 },
            completed: n < 15,
        })
        .collect();
    app.manga_chapters_page = 1;
    app.manga_chapters_total_pages = 7;
    app.screen = Screen::MangaChapters;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("27_manga_chapters.png"))?;

    // 28. Reader empty landing screen (Documents + Manga + arXiv)
    app.reader_doc = None;
    app.reader_image = None;
    app.reader_drawer_open = false;
    app.screen = Screen::Reader;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("28_reader_empty.png"))?;

    // 29. Reader Library (Documents / Manga segmented switcher)
    app.reader_files = vec![
        bridge::ReaderFileEntry {
            id: "rd-demo-1".into(),
            name: "1706.03762.pdf".into(),
            title: "Attention Is All You Need".into(),
            folder: "~/Downloads".into(),
            path: "/demo/1706.03762.pdf".into(),
            size: 2_215_400,
            format: "pdf".into(),
            page_count: 15,
            last_page: 4,
        },
        bridge::ReaderFileEntry {
            id: "rd-demo-2".into(),
            name: "command-brief.pdf".into(),
            title: "Command Brief".into(),
            folder: "~/Documents/Scribe-Briefs".into(),
            path: "/demo/command-brief.pdf".into(),
            size: 642_000,
            format: "pdf".into(),
            page_count: 8,
            last_page: 1,
        },
    ];
    app.screen = Screen::ReaderFiles;
    app.render(&mut display, Waveform::Gl16);
    display.canvas.save_png(&dir.join("29_reader_files.png"))?;

    println!("Rendered 29 simulator screenshots into {}", dir.display());
    Ok(())
}

fn sync_remote_snapshot(app: &App, display: &Display, shared: &Arc<Mutex<RemoteState>>) {
    if let Ok(mut s) = shared.lock() {
        s.width = display.canvas.width;
        s.height = display.canvas.height;
        s.last_pixels.clear();
        s.last_pixels.extend_from_slice(&display.canvas.pixels);
        s.status_json = app.status_json();
        s.air_gap = app.cfg.air_gap;
        s.auth_key = app.cfg.remote_key.clone();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--sim-script") {
        let done = match (args.get(pos + 1), args.get(pos + 2)) {
            (Some(out), Some(script)) => run_sim_script(out, script),
            _ => Err("usage: --sim-script OUT_DIR SCRIPT.json".to_string()),
        };
        if let Err(e) = done {
            eprintln!("sim-script failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    if let Some(pos) = args.iter().position(|a| a == "--sim-shots") {
        let out_dir = args.get(pos + 1).map(|s| s.as_str()).unwrap_or("/tmp/hermes-shell-shots");
        if let Err(e) = run_sim_shots(out_dir) {
            eprintln!("sim-shots failed: {e}");
            std::process::exit(1);
        }
        return;
    }

    let cfg_path = PathBuf::from(
        args.iter()
            .position(|a| a == "--config")
            .and_then(|i| args.get(i + 1))
            .map(|s| s.as_str())
            .unwrap_or("/mnt/us/hermes-shell/config.json"),
    );

    // Strict single-instance guard (flock) so launcher loops or restarts can NEVER run two shells
    // reading /dev/input/* simultaneously and sending duplicate requests!
    let _instance_lock = {
        use std::os::unix::io::AsRawFd;
        match std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .open("/tmp/hermes-shell.lock")
        {
            Ok(file) => {
                let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
                if rc != 0 {
                    eprintln!("hermes-shell: another instance is already running, exiting cleanly");
                    std::process::exit(0);
                }
                Some(file)
            }
            Err(_) => None,
        }
    };

    let cfg = ShellConfig::load_or_import(&cfg_path);
    let mut display = match Display::open_hardware() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("hermes-shell: hardware fb unavailable ({e}), exiting");
            std::process::exit(1);
        }
    };

    let mut input = InputManager::open(display.width(), display.height());
    let mut app = App::new(cfg, cfg_path);
    let remote_shared = Arc::new(Mutex::new(RemoteState::new(
        app.cfg.remote_key.clone(),
        app.cfg.air_gap,
    )));
    spawn_remote_server(app.cfg.remote_port, Arc::clone(&remote_shared));

    // Initial paint immediately, then probe bridge
    app.render(&mut display, Waveform::Gc16Full);
    app.probe_bridge_status();
    app.render(&mut display, Waveform::Du);
    sync_remote_snapshot(&app, &display, &remote_shared);

    let mut last_snap = std::time::Instant::now();
    let mut last_wall = std::time::SystemTime::now();
    let mut last_mono = std::time::Instant::now();
    loop {
        // Detect Linux hardware suspend/resume (CLOCK_REALTIME jumps while CLOCK_MONOTONIC freezes).
        // When the Kindle wakes from powerd sleep or magnetic cover, reset input state & reclaim /dev/fb0!
        let now_wall = std::time::SystemTime::now();
        let now_mono = std::time::Instant::now();
        let mono_ms = now_mono.duration_since(last_mono).as_millis() as i64;
        let wall_ms = now_wall
            .duration_since(last_wall)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        last_wall = now_wall;
        last_mono = now_mono;
        if wall_ms - mono_ms > 3000 {
            eprintln!("hermes-shell: hardware resume detected (wall_jump={}ms), reclaiming display & input", wall_ms - mono_ms);
            input.reset_after_resume();
            app.on_hardware_resume(&mut display);
            sync_remote_snapshot(&app, &display, &remote_shared);
            continue;
        }

        let events = input.poll_events(12);
        let mut needs_snapshot = false;
        let mut saw_pen_only = false;
        for ev in events {
            let is_move = matches!(ev, InputEvent::PenMove { .. });
            let is_pen = matches!(ev, InputEvent::PenDown { .. } | InputEvent::PenMove { .. } | InputEvent::PenUp);
            app.handle_event(ev, &mut display);
            if !is_move {
                needs_snapshot = true;
                saw_pen_only = is_pen;
            }
            if app.drop_input {
                break;
            }
        }
        app.flush_pending_pen(&mut display);
        app.flush_idle_drafts();
        if app.tick_async(&mut display) {
            needs_snapshot = true;
            saw_pen_only = false;
        }

        // Drain remote control commands (Tailscale debug/QA)
        let remote_cmds: Vec<RemoteCmd> = remote_shared
            .lock()
            .map(|mut s| std::mem::take(&mut s.queue))
            .unwrap_or_default();
        for cmd in remote_cmds {
            match cmd {
                RemoteCmd::Tap(x, y) => {
                    app.handle_event(InputEvent::FingerTap { x, y }, &mut display);
                    needs_snapshot = true;
                    saw_pen_only = false;
                }
                RemoteCmd::Refresh => {
                    app.render(&mut display, Waveform::Gc16Full);
                    needs_snapshot = true;
                    saw_pen_only = false;
                }
            }
        }

        if std::mem::take(&mut app.drop_input) {
            // Read, so that the devices' positions stay true, but not acted on.
            let _ = input.poll_events(0);
        }

        // Throttle raw pixel snapshot copies during rapid handwriting so pen lifts stay instant!
        if needs_snapshot && (!saw_pen_only || last_snap.elapsed().as_millis() >= 400) {
            sync_remote_snapshot(&app, &display, &remote_shared);
            last_snap = std::time::Instant::now();
        }

        match app.exit_action {
            ExitAction::None => {}
            ExitAction::LaunchKoreader => {
                app.flush_all_drafts();
                // Exit with code 42 so HermesOS.sh launches KOReader and returns here afterward
                std::process::exit(42);
            }
            ExitAction::ExitToKindle => {
                app.flush_all_drafts();
                std::process::exit(0);
            }
            ExitAction::Reboot => {
                app.flush_all_drafts();
                let _ = Command::new("lipc-set-prop")
                    .args(["com.lab126.powerd", "powerOff", "1"])
                    .status();
                std::process::exit(0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::BridgeClient;
    use crate::storage::{LocalStore, OutboxKind};

    #[test]
    fn offscreen_circles_and_lines_clip_safely_without_panic() {
        let mut c = fb::Canvas::new(400, 400);
        let clip = fb::Rect::new(20, 40, 360, 340);
        c.fill_circle_clipped(-100, 100, 12, BLACK, clip);
        c.fill_circle_clipped(10, 100, 18, BLACK, clip);
        c.fill_circle_clipped(500, 100, 12, BLACK, clip);
        c.fill_circle_clipped(100, -50, 12, BLACK, clip);
        c.fill_circle_clipped(100, 500, 12, BLACK, clip);
        c.draw_thick_line_clipped(-200, -200, 600, 600, 10, BLACK, clip);
    }

    #[test]
    fn canvas_view_zoom_and_pan_roundtrip() {
        let crect = fb::Rect::new(0, 240, 1860, 2240);
        let mut view = app::CanvasView::default();
        view.zoom_by(crect, 1.5);
        assert!((view.zoom - 1.5).abs() < 0.01);
        view.pan_by_screen(-150, -300);
        let (wx, wy) = view.screen_to_world(crect, 600, 900);
        let (sx, sy) = view.world_to_screen(crect, wx, wy);
        assert!((sx - 600).abs() <= 2 && (sy - 900).abs() <= 2);
        view.reset();
        assert_eq!(view.zoom, 1.0);
        assert_eq!(view.pan_x, 0.0);
        assert_eq!(view.pan_y, 0.0);
    }

    #[test]
    fn air_gap_blocks_bridge_network_calls() {
        let mut cfg = ShellConfig::default();
        cfg.bridge_url = "http://127.0.0.1:9".to_string();
        cfg.remote_key = "test-secret".to_string();
        cfg.air_gap = true;

        let mut client = BridgeClient::new();
        let err = client.probe(&cfg).unwrap_err();
        assert!(
            err.to_ascii_lowercase().contains("air-gap"),
            "expected air-gap block error, got: {err}"
        );
    }

    #[test]
    fn remote_ct_eq_constant_time_checks() {
        assert!(remote::ct_eq("abc123", "abc123"));
        assert!(!remote::ct_eq("abc123", "abc124"));
        assert!(!remote::ct_eq("abc123", "abc12"));
        assert!(!remote::ct_eq("", ""));
    }

    #[test]
    fn local_store_persists_drafts_and_outbox_across_restarts() {
        let dir = std::env::temp_dir().join(format!("hermes-shell-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = LocalStore::new(dir.clone());

        let sample = vec![Stroke {
            points: vec![(10, 20, 4), (30, 40, 5)],
            color: BLACK,
        }];
        store.save_strokes("paper", &sample);
        let loaded = store.load_strokes("paper");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].points.len(), 2);

        let fake_png = b"\x89PNG\r\n\x1a\nfake";
        let item = store
            .enqueue_paper(storage::NoteToKeep { text: Some("Offline note"), png: Some(fake_png), intent: Some("redline"), live_rev: "rev-1", ..Default::default() })
            .expect("enqueue paper");
        assert_eq!(store.outbox_count(), 1);

        let reopened = LocalStore::new(dir.clone());
        let listed = reopened.list_outbox();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, item.id);
        match &listed[0].payload {
            OutboxKind::Paper { png_file, .. } => {
                let blob = reopened
                    .read_outbox_blob(png_file.as_deref().unwrap())
                    .expect("png blob");
                assert_eq!(blob, fake_png);
            }
            _ => panic!("expected Paper outbox item"),
        }

        reopened.remove_outbox_item(&listed[0]);
        assert_eq!(reopened.outbox_count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize_public_host_info_hides_ips_and_urls() {
        assert_eq!(app::sanitize_public_host_info("100.64.0.21"), None);
        assert_eq!(app::sanitize_public_host_info("http://100.64.0.21:8642"), None);
        assert_eq!(app::sanitize_public_host_info("127.0.0.1:8791"), None);
        assert_eq!(app::sanitize_public_host_info("host.example.ts.net"), None);
        assert_eq!(app::sanitize_public_host_info("localhost"), None);
        assert_eq!(
            app::sanitize_public_host_info("workstation-linux"),
            Some("workstation-linux".to_string())
        );
    }

    #[test]
    fn builder_shape_tools_generate_clean_geometry() {
        let bx = app::build_shape_stroke(app::BuilderTool::Box, 100, 100, 400, 300).unwrap();
        assert_eq!(bx.points.len(), 5);
        assert_eq!(bx.points.first().unwrap().0, bx.points.last().unwrap().0);

        let split = app::build_shape_stroke(app::BuilderTool::Split2, 100, 100, 500, 300).unwrap();
        assert_eq!(split.points.len(), 7);
        assert_eq!(split.points[5].0, 300);

        let hline = app::build_shape_stroke(app::BuilderTool::Line, 100, 200, 500, 215).unwrap();
        assert_eq!(hline.points[0].1, hline.points[1].1);

        let circ = app::build_shape_stroke(app::BuilderTool::Circle, 100, 100, 300, 300).unwrap();
        assert_eq!(circ.points.len(), 37);
    }

    #[test]
    fn sheets_accounting_formatting_and_col_letters() {
        assert_eq!(app::col_index_to_letters(0), "A");
        assert_eq!(app::col_index_to_letters(25), "Z");
        assert_eq!(app::col_index_to_letters(26), "AA");
        assert_eq!(app::format_accounting_cell("145500"), ("145,500".to_string(), true));
        assert_eq!(app::format_accounting_cell("-12400.5"), ("(12,400.50)".to_string(), true));
        assert_eq!(app::format_accounting_cell("Advisory"), ("Advisory".to_string(), false));
    }

    #[test]
    fn inline_spans_preserve_bold_code_and_streaming_partial_bold() {
        let spans = app::parse_inline_spans("Guess: **A** via `cargo test`.");
        assert_eq!(
            spans,
            vec![
                (app::InlineStyle::Plain, "Guess: ".to_string()),
                (app::InlineStyle::Bold, "A".to_string()),
                (app::InlineStyle::Plain, " via ".to_string()),
                (app::InlineStyle::Code, "cargo test".to_string()),
                (app::InlineStyle::Plain, ".".to_string()),
            ]
        );
        // Unclosed mid-stream bold never leaks raw ** asterisks
        let streaming = app::parse_inline_spans("Next guess: **E");
        assert_eq!(
            streaming,
            vec![
                (app::InlineStyle::Plain, "Next guess: ".to_string()),
                (app::InlineStyle::Bold, "E".to_string()),
            ]
        );
    }

    #[test]
    fn rich_paper_blocks_group_quotes_code_and_tables() {
        let md = "> Line one\n> Line two\n\n```rust\nlet x = 1;\nlet y = 2;\n```\n| Col A | Col B |\n|---|---|\n| **1** | `two` |\n";
        let blocks = app::parse_rich_paper_blocks(md);
        assert_eq!(blocks.len(), 3);
        match &blocks[0] {
            app::RichPaperBlock::Quote(lines) => assert_eq!(lines.len(), 2),
            _ => panic!("expected grouped Quote"),
        }
        match &blocks[1] {
            app::RichPaperBlock::Code(lines) => assert_eq!(lines.len(), 2),
            _ => panic!("expected grouped Code"),
        }
        match &blocks[2] {
            app::RichPaperBlock::Table { headers, rows } => {
                assert_eq!(headers, &vec!["Col A".to_string(), "Col B".to_string()]);
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0], vec!["**1**".to_string(), "`two`".to_string()]);
            }
            _ => panic!("expected unified Table"),
        }
    }

    #[test]
    fn word_boundary_commit_avoids_mid_word_chopping() {
        let buf = "Hello world, stream";
        assert_eq!(app::find_word_boundary_commit_len(buf, 0, false), "Hello world, ".len());
        assert_eq!(app::find_word_boundary_commit_len(buf, 0, true), buf.len());
        assert_eq!(app::find_word_boundary_commit_len("PartialWord", 0, false), 0);
        assert_eq!(app::find_word_boundary_commit_len("PartialWord", 0, true), 11);
    }

    #[test]
    fn per_page_storage_migrates_legacy_and_saves_single_page() {
        let dir = std::env::temp_dir().join(format!("hermes-pages-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = LocalStore::new(dir.clone());
        let legacy_pages = vec![
            storage::PaperPage {
                session_id: "s1".into(),
                replies: vec![storage::PaperReply {
                    text: "Legacy reply".into(),
                    start_y: 120,
                    host: "Modesty".into(),
                    elapsed_ms: 1500,
                    ..Default::default()
                }],
                ..storage::PaperPage::blank(1)
            },
            storage::PaperPage { session_id: "s2".into(), ..storage::PaperPage::blank(2) },
        ];
        std::fs::write(
            dir.join("drafts/paper_pages.json"),
            serde_json::to_string(&legacy_pages).unwrap(),
        )
        .unwrap();

        let mut loaded = store.load_paper_pages();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].replies[0].text, "Legacy reply");

        loaded[1].replies.push(storage::PaperReply {
            text: "Fast single page save".into(),
            start_y: 140,
            host: "Modesty".into(),
            elapsed_ms: 900,
            ..Default::default()
        });
        loaded[1].touch();
        store.save_paper_pages(&mut loaded);

        let reloaded = store.load_paper_pages();
        assert_eq!(reloaded.len(), 2);
        assert_eq!(reloaded[0].replies[0].text, "Legacy reply");
        assert_eq!(reloaded[1].replies[0].text, "Fast single page save");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn http_request_stream_lines_decodes_chunked_ndjson() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::AtomicBool;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock stream server");
        let port = listener.local_addr().unwrap().port();
        let srv = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut req_buf = [0u8; 1024];
            let _ = sock.read(&mut req_buf);
            let resp_hdr = "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
            sock.write_all(resp_hdr.as_bytes()).unwrap();
            let c1 = "{\"type\":\"status\",\"text\":\"Thinking\"}\n{\"type\":\"delta\",\"text\":\"Hi ";
            let c2 = "there\"}\n{\"type\":\"done\",\"ok\":true,\"text\":\"Hi there\"}\n";
            sock.write_all(format!("{:x}\r\n{}\r\n", c1.len(), c1).as_bytes()).unwrap();
            sock.flush().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
            sock.write_all(format!("{:x}\r\n{}\r\n0\r\n\r\n", c2.len(), c2).as_bytes()).unwrap();
            sock.flush().unwrap();
        });

        let cancel = AtomicBool::new(false);
        let mut lines = Vec::new();
        let url = format!("http://127.0.0.1:{port}/api/send");
        let status = http::request_stream_lines("POST", &url, &[], Some(b"{}"), 5, &cancel, |ln| {
            lines.push(ln.to_string());
        })
        .expect("stream lines");
        srv.join().unwrap();

        assert_eq!(status, 200);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("\"status\""));
        assert!(lines[1].contains("Hi there"));
        assert!(lines[2].contains("\"done\""));
    }

    /// A shell without hardware, bridge or stored state.
    fn quiet_app(tag: &str) -> (App, Display, PathBuf) {
        let dir = std::env::temp_dir().join(format!("hermes-shell-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = ShellConfig::default();
        cfg.air_gap = true;
        let app = App::new(cfg, dir.join("config.json"));
        (app, Display::open_headless(DEFAULT_WIDTH, DEFAULT_HEIGHT), dir)
    }

    fn pen_line(app: &mut App, display: &mut Display, points: &[(i32, i32)]) {
        let tool = input::PenTool::Pen;
        for (i, &(x, y)) in points.iter().enumerate() {
            let ev = if i == 0 {
                InputEvent::PenDown { x, y, pressure: 0.5, tool }
            } else {
                InputEvent::PenMove { x, y, pressure: 0.5, tool }
            };
            app.handle_event(ev, display);
        }
        app.handle_event(InputEvent::PenUp, display);
    }

    fn demo_doc() -> bridge::ReaderDoc {
        bridge::ReaderDoc {
            id: "rd-test".to_string(),
            title: "Supply terms".to_string(),
            name: "terms.pdf".to_string(),
            path: "~/terms.pdf".to_string(),
            folder: "~".to_string(),
            format: "pdf".to_string(),
            page_count: 3,
            last_page: 1,
        }
    }

    #[test]
    fn a_pen_stroke_leaves_the_title_strip_as_a_fresh_page_would_show_it() {
        let (mut app, mut display, dir) = quiet_app("strip");
        let item = bridge::DeskItem {
            title: "Purchase order".to_string(),
            session_title: "Order for the Miller job".to_string(),
            version: 1,
            ..Default::default()
        };
        app.reader_doc = Some(demo_doc());
        let cases = [
            ("paper", Screen::Paper, false),
            ("reader", Screen::Reader, false),
            ("newspaper", Screen::Newspaper, false),
            ("sheets", Screen::Sheets, false),
            ("art", Screen::Art, false),
            ("sketch page", Screen::Builder, false),
            ("desk page", Screen::Builder, true),
        ];
        for (name, screen, on_desk) in cases {
            app.screen = screen;
            app.desk_item = on_desk.then(|| item.clone());
            app.render(&mut display, Waveform::Gc16Full);
            pen_line(&mut app, &mut display, &[(700, 1300), (760, 1340), (820, 1320)]);
            let strip = display.canvas.width * 128;
            let after_pen = display.canvas.pixels[..strip].to_vec();
            app.render(&mut display, Waveform::Gc16Full);
            let differ = after_pen.iter().zip(&display.canvas.pixels[..strip]).filter(|(a, b)| a != b).count();
            assert_eq!(differ, 0, "{name}: {differ} pixels of the title strip changed under the pen");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reader_ink_stays_on_its_line_when_the_margin_panel_opens_and_closes() {
        let (mut app, mut display, dir) = quiet_app("ink");
        // A page with one black mark; the pen draws through its middle.
        let mut page = fb::Canvas::new(1200, 1600);
        page.fill_rect(fb::Rect::new(0, 0, 1200, 1600), fb::WHITE);
        page.fill_rect(fb::Rect::new(300, 1000, 200, 40), 0x80);
        app.screen = Screen::Reader;
        app.reader_doc = Some(demo_doc());
        app.reader_image = Some(page);
        app.reader_margin_reply = "An answer.".to_string();
        app.render(&mut display, Waveform::Gc16Full);

        let bounds = |c: &fb::Canvas, want: fn(u8) -> bool| {
            let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, 0, 0);
            for y in 260..1700 {
                for x in 150..1500 {
                    if want(c.pixels[y as usize * c.width + x as usize]) {
                        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                    }
                }
            }
            (x0, y0, x1, y1)
        };
        let mark = |c: &fb::Canvas| bounds(c, |p| p == 0x80);
        let (x0, y0, x1, y1) = mark(&display.canvas);
        let mid = (y0 + y1) / 2;
        pen_line(&mut app, &mut display, &[(x0 + 20, mid), ((x0 + x1) / 2, mid), (x1 - 20, mid)]);

        for open in [true, false, true, false] {
            app.reader_drawer_open = open;
            app.render(&mut display, Waveform::Gc16Full);
            let (mx0, my0, mx1, my1) = mark(&display.canvas);
            // Ink is black; look only inside the mark so page text cannot interfere.
            let c = &display.canvas;
            let black = |x: i32, y: i32| c.pixels[y as usize * c.width + x as usize] == 0;
            let mid = (my0 + my1) / 2;
            for x in [mx0 + (mx1 - mx0) / 4, (mx0 + mx1) / 2, mx1 - (mx1 - mx0) / 4] {
                assert!(black(x, mid), "panel open: {open}, no ink on the mark at {x},{mid}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn margin_button_says_what_it_does() {
        let (mut app, _, dir) = quiet_app("margin");
        app.reader_doc = Some(demo_doc());
        app.reader_margin_reply = "An answer.".to_string();
        app.reader_drawer_open = true;
        assert_eq!(app.margin_button(), ("Hide AI", false));
        app.reader_strokes.push(Stroke { points: vec![(10, 10, 4), (60, 10, 4)], color: BLACK });
        assert_eq!(app.margin_button(), ("Margin AI", true), "with ink on the page the button asks");
        app.reader_drawer_open = false;
        assert_eq!(app.margin_button(), ("Margin AI", true));
        app.reader_strokes.clear();
        assert_eq!(app.margin_button(), ("Margin AI", false));
        app.reader_margin_reply.clear();
        assert_eq!(app.margin_button(), ("Margin AI", true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scrolling_message_shows_whole_words_and_every_word() {
        let text = "Modesty → Approved, I'll go ahead with the Northside Supply order as written and send you the delivery date as soon as they confirm it.";
        let words: Vec<&str> = text.split_whitespace().collect();
        let total = text.chars().count();
        let (window, step) = (66usize, 14usize);
        let mut seen = std::collections::BTreeSet::new();
        let mut offset = 0;
        loop {
            let shown = app::toast_window(text, offset, window);
            for w in shown.trim_matches('…').split_whitespace() {
                assert!(words.contains(&w), "cut word {w:?} in {shown:?}");
                seen.insert(w.to_string());
            }
            if offset >= total - window {
                break;
            }
            offset = (offset + step).min(total - window);
        }
        for w in words {
            assert!(seen.contains(w), "{w:?} was never shown");
        }
        assert_eq!(app::toast_window("Short.", 0, window), "Short.");
        // One endless word still shows something.
        assert!(app::toast_window(&"x".repeat(200), 40, window).chars().count() > 60);
    }

    #[test]
    fn modesty_is_written_out_at_every_wallpaper_height() {
        let (app, _, dir) = quiet_app("name");
        for room in [2000, 700, 560, 520, 400, 200] {
            let size = app.size_to_fit("Modesty", 128.0, font::SERIF_BOLD, room);
            assert!(app.fonts.measure_serif("Modesty", size, font::SERIF_BOLD) <= room, "{room}: too wide at {size}");
        }
        assert_eq!(app.size_to_fit("Modesty", 128.0, font::SERIF_BOLD, 2000), 128.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_mostly_white_page_makes_a_small_picture() {
        let (mut app, mut display, dir) = quiet_app("png");
        app.screen = Screen::Reader;
        app.reader_doc = Some(demo_doc());
        app.reader_margin_reply = "An answer about the page, long enough to fill a line or two of the panel below it.".repeat(8);
        app.reader_drawer_open = true;
        app.render(&mut display, Waveform::Gc16Full);
        let png = display.canvas.encode_png().unwrap();
        assert!(png.len() < 600_000, "{} bytes", png.len());
        let back = fb::Canvas::decode_image(&png).unwrap();
        assert!(back.pixels == display.canvas.pixels, "the picture must survive unchanged");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Opens Paper with one written page and returns the store it saves to.
    fn paper_app(tag: &str) -> (App, Display, PathBuf, LocalStore) {
        let (mut app, mut display, dir) = quiet_app(tag);
        app.screen = Screen::Paper;
        app.render(&mut display, Waveform::Gl16);
        let store = LocalStore::new(dir.clone());
        (app, display, dir, store)
    }

    fn tap(app: &mut App, display: &mut Display, x: i32, y: i32) {
        std::thread::sleep(std::time::Duration::from_millis(350));
        app.handle_event(InputEvent::FingerTap { x, y }, display);
    }

    #[test]
    fn writing_right_before_turning_the_page_reaches_the_disk() {
        let (mut app, mut display, dir, store) = paper_app("turn");
        let (next_x, prev_x, strip_y) = (DEFAULT_WIDTH as i32 - 140, DEFAULT_WIDTH as i32 - 380, 60);
        pen_line(&mut app, &mut display, &[(400, 600), (600, 640)]);
        app.flush_all_drafts();
        // A second line, and off to a new page before the pause that saves it.
        pen_line(&mut app, &mut display, &[(400, 900), (600, 940)]);
        tap(&mut app, &mut display, next_x, strip_y);
        assert_eq!(store.load_paper_pages()[0].strokes.len(), 2, "line written just before Next");

        // The same on the way back to an older page.
        pen_line(&mut app, &mut display, &[(400, 600), (600, 640)]);
        tap(&mut app, &mut display, prev_x, strip_y);
        app.flush_all_drafts();
        let pages = store.load_paper_pages();
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[1].strokes.len(), 1, "line written just before Prev");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_page_never_takes_the_place_of_one_that_could_not_be_read() {
        let (mut app, mut display, dir, _) = paper_app("ids");
        let next_x = DEFAULT_WIDTH as i32 - 140;
        for _ in 0..2 {
            pen_line(&mut app, &mut display, &[(400, 600), (600, 640)]);
            tap(&mut app, &mut display, next_x, 60);
        }
        pen_line(&mut app, &mut display, &[(400, 600), (600, 640)]);
        app.flush_all_drafts();
        let pages_dir = dir.join("drafts/paper-pages");
        std::fs::write(pages_dir.join("page-2.json"), "{\"id\":\"page-2\",\"strokes\":[[").unwrap();
        let kept = std::fs::read_to_string(pages_dir.join("page-3.json")).unwrap();

        let mut cfg = ShellConfig::default();
        cfg.air_gap = true;
        let mut again = App::new(cfg, dir.join("config.json"));
        again.screen = Screen::Paper;
        again.render(&mut display, Waveform::Gl16);
        tap(&mut again, &mut display, next_x, 60);
        pen_line(&mut again, &mut display, &[(100, 1200), (600, 1240)]);
        again.flush_all_drafts();
        assert_eq!(std::fs::read_to_string(pages_dir.join("page-3.json")).unwrap(), kept);
        assert!(std::fs::read_to_string(pages_dir.join("page-2.json")).unwrap().contains("[["), "the damaged file stays for repair");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
