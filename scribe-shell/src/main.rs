mod app;
mod bridge;
mod config;
mod fb;
mod font;
mod games;
mod http;
mod input;
mod keyboard;
mod remote;
mod storage;

use app::{App, ExitAction, FeedPost, Screen, Stroke};
use config::ShellConfig;
use fb::{Display, Waveform, BLACK, DEFAULT_HEIGHT, DEFAULT_WIDTH, MID_GRAY};
use input::{InputEvent, InputManager};
use remote::{spawn_remote_server, RemoteCmd, RemoteState};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

fn run_sim_shots(out_dir: &str) -> Result<(), String> {
    let dir = PathBuf::from(out_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut cfg = ShellConfig::default();
    cfg.bridge_url = "http://100.64.0.10:8791".to_string();
    cfg.remote_key = "demo-key-placeholder".to_string();

    let mut display = Display::open_headless(DEFAULT_WIDTH, DEFAULT_HEIGHT);
    let mut app = App::new(cfg, dir.join("sim-config.json"));
    app.bridge_status = "Online".to_string();

    // 1. Home screen
    app.screen = Screen::Home;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("01_home.png"))?;

    // 2. Paper screen with Rich Text Format reply + live light-gray terminal status ticker at bottom
    app.screen = Screen::Paper;
    app.paper_strokes.push(Stroke {
        color: BLACK,
        points: vec![
            (220, 260, 7), (270, 220, 8), (320, 265, 7), (380, 225, 8),
            (450, 255, 7), (520, 240, 7), (600, 250, 7),
        ],
    });
    app.paper_replies.push(storage::PaperReply {
        text: "# Q4 Project Readiness\n## Key Findings\n- **Host Tools:** Enabled & verified via live command execution.\n- **Checklist:** 3 deliverables ready for review.\n> Note: Previous replies remain intact as you write down the sheet.\n`status: primary online · load 0.42`\nWrite a follow-up anywhere below and tap Send.".to_string(),
        start_y: 350,
        host: "Primary Host".to_string(),
    });
    app.status_log = vec![
        "> Sending handwritten note (5.8 KB) to Primary Host…".to_string(),
        "> [ ○ ● ○ ]  Primary Host running tools & drafting rich reply…  (2.4s)".to_string(),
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
    app.art_strokes.push(Stroke {
        color: BLACK,
        points: vec![(400, 700, 8), (650, 420, 9), (900, 700, 8), (1150, 480, 8), (1400, 700, 8)],
    });
    app.art_strokes.push(Stroke {
        color: MID_GRAY,
        points: vec![(350, 760, 22), (900, 790, 22), (1450, 760, 22)],
    });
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
        .enqueue_paper(Some("Sketch architecture for offline e-ink OS"), None, None, "");
    app.outbox_items = app.store.list_outbox();
    app.screen = Screen::Home;
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("06_airgap_home.png"))?;

    // 7. Power-button Sleep cover
    app.enter_sleep(&mut display);
    display.canvas.save_png(&dir.join("07_sleep.png"))?;
    app.sleeping = false;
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
        FeedPost { handle: "@onyxlinux · 4h".to_string(), text: "RTX PRO 6000 fleet is warm. Paper, Builder and now the X Feed all run offline first.".to_string() },
        FeedPost { handle: "@darbey · 6h".to_string(), text: "The girls finally settled in with the morning brief. Coffee count: 2.".to_string() },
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
        local_id: "onyx".to_string(),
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
        ("ms-berserk", "/home/jeffrey-watts/manga/covers/Berserk.jpg"),
        ("ms-vagabond", "/home/jeffrey-watts/manga/covers/Vagabond.jpg"),
        ("ms-hxh", "/home/jeffrey-watts/manga/covers/Hunter x Hunter.jpg"),
        ("ms-trigun", "/home/jeffrey-watts/manga/covers/Trigun Maximum.jpg"),
        ("ms-kenshin", "/home/jeffrey-watts/manga/covers/Rurouni Kenshin.jpg"),
        ("ms-champloo", "/home/jeffrey-watts/manga/covers/Samurai Champloo.jpg"),
    ] {
        if let Ok(bytes) = std::fs::read(file) {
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

    println!("Rendered 27 simulator screenshots into {}", dir.display());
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
        }
        app.flush_pending_pen(&mut display);
        app.flush_idle_drafts();
        app.tick_async(&mut display);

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
            .enqueue_paper(Some("Offline note"), Some(fake_png), Some("redline"), "rev-1")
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
}
