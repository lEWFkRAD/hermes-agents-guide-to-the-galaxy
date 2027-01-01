# Archanum (`scribe-shell`)

Archanum is the native Rust e-ink workstation (`hermes-shell`) for the jailbroken Kindle Scribe. It works directly over Linux `/dev/fb0` and Wacom evdev input.

## Included Workstations

- **Home & Fleet Switcher** — Minimal e-ink launcher with bridge health telemetry, multi-host agent switcher (Hermes hosts, Modesty/Barbatos, and discovered fleet peers), and quick status banner. A tap on a to-do or on something that waits on you opens a talk about it.
- **Hermes Paper** — Flowing stylus notebook with ruled/blank modes, fast OCR-to-text, inline image/PDF/document cards, on-screen keyboard fallback, and continuous threads.
- **All pages** — Every page at a glance and a search in what is written on them.
- **The Desk** — Pages your agents build, with their drafts: mark up, ask, approve, and a sketch page to start one of your own.
- **Art** — Pencil, ink, brush, marker and shade, four proofs of a sketch, and circle-to-change on the finished picture.
- **Morning Newspaper & Executive Agenda** — Blackletter broadsheet digest (`The Hermes Morning Edition`) plus checkable daily agenda.
- **Hermes Sheets** — Interactive spreadsheet grid with formula evaluation, cell citations, accounting numpad, and local `.xlsx`/`.csv` file browser.
- **Reader & Manga** — Clean e-ink document/arXiv reader and CBZ/folder manga viewer.
- **Remote Desktop** — View and send clicks/keystrokes to configured workstations over the authenticated bridge.
- **Games** — Story Adventure, Draw and Guess, and sixteen more. Word lists: [src/games/WORDS.md](src/games/WORDS.md).
- **Fleet Ops** — Live host vitals (CPU, memory, disk, GPU telemetry), host reachability, and recent sessions.
- **Privacy & Security** — Optional PIN lock screen, sleep seal, palm rejection, and **Air-Gap mode** (offline local notebook operation with queued outbox).

## Build & Test (Linux)

`hermes-shell` uses Linux framebuffer/evdev (`libc::flock`, `AsRawFd`) and builds natively on Linux or cross-compiles to ARMv7 (`armv7-unknown-linux-gnueabihf` / `arm-unknown-linux-gnueabi`) for Kindle Scribe:

```bash
cd scribe-shell
cargo test --bin hermes-shell
```

## Look at every screen without a Kindle

```bash
cargo run --release -- --sim-shots /tmp/shots
```

## Deployment

Installing a finished build is described in [docs/ARCHANUM.md](../docs/ARCHANUM.md). From source, [scripts/deploy.sh](scripts/deploy.sh) builds the ARMv7 program and copies it over SSH or USB. [scripts/package.sh](scripts/package.sh) makes the ZIP for a release.

Fonts and their licences: [assets/FONTS.md](assets/FONTS.md).
