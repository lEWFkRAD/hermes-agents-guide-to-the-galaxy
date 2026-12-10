# Hermes Scribe OS (`scribe-shell`)

Native Rust e-ink workstation binary (`hermes-shell`) targeting jailbroken Kindle Scribe hardware directly over Linux `/dev/fb0` and Wacom evdev input.

## Included Workstations

- **Home & Fleet Switcher** — Minimal e-ink launcher with bridge health telemetry, multi-host agent switcher (Hermes hosts, Modesty/Barbatos, and discovered fleet peers), and quick status banner.
- **Hermes Paper** — Flowing stylus notebook with ruled/blank modes, fast OCR-to-text, inline image/PDF/document cards, on-screen keyboard fallback, and continuous threads.
- **Builder** — Interactive e-ink wireframe/HTML studio with geometric shape tools (box, 2-column split, line, circle), handwritten prompt pad, multi-format artifact viewer (HTML/PDF/DOCX/XLSX), and one-tap deploy.
- **Art Studio** — Multi-brush e-ink canvas with hardware eraser support, sketch-to-image generation, pen-over-art editing, and gallery history.
- **Morning Newspaper & Executive Agenda** — Blackletter broadsheet digest (`The Hermes Morning Edition`) plus checkable daily agenda.
- **Hermes Sheets** — Interactive spreadsheet grid with formula evaluation, cell citations, accounting numpad, and local `.xlsx`/`.csv` file browser.
- **Reader & Manga** — Clean e-ink document/arXiv reader and CBZ/folder manga viewer.
- **Remote Desktop** — View and send clicks/keystrokes to configured workstations over the authenticated bridge.
- **Games** — AI-generated Connections and Mini Crossword puzzles rendered for e-ink.
- **Fleet Ops** — Live host vitals (CPU, memory, disk, GPU telemetry), host reachability, and recent sessions.
- **Privacy & Security** — Optional PIN lock screen, sleep seal, palm rejection, and **Air-Gap mode** (offline local notebook operation with queued outbox).

## Build & Test (Linux)

`hermes-shell` uses Linux framebuffer/evdev (`libc::flock`, `AsRawFd`) and builds natively on Linux or cross-compiles to ARMv7 (`armv7-unknown-linux-gnueabihf` / `arm-unknown-linux-gnueabi`) for Kindle Scribe:

```bash
cd scribe-shell
cargo test --bin hermes-shell
```

## Deployment

Use [scripts/deploy.sh](scripts/deploy.sh) and [scripts/HermesOS.sh](scripts/HermesOS.sh) to install the compiled binary and assets onto a jailbroken Kindle Scribe, then configure your Primary Bridge URL and Remote Key right inside the on-device Settings screen (stored locally on the Scribe, never hardcoded in source).
