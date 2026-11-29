mod app;
mod bridge;
mod config;
mod fb;
mod font;
mod http;
mod input;
mod keyboard;
mod remote;
mod storage;

use app::{App, ExitAction, Screen, Stroke};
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

    // 2. Paper screen with two stacked handwritten exchanges (old reply stays intact!)
    app.screen = Screen::Paper;
    app.paper_strokes.push(Stroke {
        color: BLACK,
        points: vec![
            (220, 260, 7), (270, 220, 8), (320, 265, 7), (380, 225, 8),
            (450, 255, 7), (520, 240, 7), (600, 250, 7),
        ],
    });
    app.paper_replies.push(storage::PaperReply {
        text: "Hi Jeff — I'm right here on the page with you. Onyx Linux tools are enabled too.".to_string(),
        start_y: 360,
        host: "Shatner".to_string(),
    });
    app.paper_strokes.push(Stroke {
        color: BLACK,
        points: vec![
            (220, 700, 7), (310, 665, 8), (410, 705, 7), (520, 675, 8), (640, 695, 7),
        ],
    });
    app.paper_replies.push(storage::PaperReply {
        text: "Got it — previous replies stay right above as we keep writing down the sheet!".to_string(),
        start_y: 790,
        host: "Shatner".to_string(),
    });
    app.render(&mut display, Waveform::Gc16Full);
    display.canvas.save_png(&dir.join("02_paper.png"))?;

    // 3. Paper screen with On-Screen Keyboard open via actual tap on the "Type" button (5th of 6 buttons)
    let type_x = 18 + 4 * ((DEFAULT_WIDTH as i32 - 36 - 70) / 6 + 14) + 80;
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

    // 8. Dedicated HTML Builder screen (dot-grid wireframe + Builder toolbar)
    app.builder_pages = vec![
        bridge::BuilderPageSummary {
            id: "pg-demo-1".to_string(),
            title: "Weekly Meal & Habit Dashboard".to_string(),
            bytes: 4820,
            updated_at: "2026-11-29T14:50:00Z".to_string(),
        },
        bridge::BuilderPageSummary {
            id: "pg-demo-2".to_string(),
            title: "Anatidae, No. 1".to_string(),
            bytes: 6140,
            updated_at: "2026-11-29T13:20:00Z".to_string(),
        },
    ];
    app.builder_active_page_id = Some("pg-demo-1".to_string());
    app.builder_strokes.push(Stroke {
        color: BLACK,
        points: vec![
            (180, 260, 5), (1680, 260, 5), (1680, 440, 5), (180, 440, 5), (180, 260, 5),
        ],
    });
    app.builder_strokes.push(Stroke {
        color: BLACK,
        points: vec![
            (180, 520, 5), (900, 520, 5), (900, 1180, 5), (180, 1180, 5), (180, 520, 5),
        ],
    });
    app.builder_strokes.push(Stroke {
        color: BLACK,
        points: vec![
            (960, 520, 5), (1680, 520, 5), (1680, 1180, 5), (960, 1180, 5), (960, 520, 5),
        ],
    });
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

    println!("Rendered 10 simulator screenshots into {}", dir.display());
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
    loop {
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
}
