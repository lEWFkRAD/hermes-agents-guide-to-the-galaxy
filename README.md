<!-- project-home:start -->
[Documentation](https://github.com/lEWFkRAD/hermes-agents-guide-to-the-galaxy/blob/main/docs/USER_GUIDE.md)

A handwriting-first e-ink workstation and companion for Hermes Agent — spanning stock Kindle Scribe browser, native Rust Scribe OS, KOReader plugins, and two-way website redlining.

<!-- project-home:end -->

# Hermes Agents Guide to the Galaxy

![The Archanum Release: a new OS for your Kindle Scribe](docs/assets/archanum-release.jpg)

## Archanum, for Hermes and Modesty

Archanum turns a jailbroken Kindle Scribe into a pen-and-paper desk for your own agents. Write to it and it writes back. It runs with [Hermes Agent](https://github.com/NousResearch/hermes-agent) and with [Modesty](https://github.com/lEWFkRAD/modesty), and you switch between them on the Home screen.

![Eight screens of Archanum](docs/assets/archanum-screens.png)

- **Paper.** Write a question by hand and the answer lands under it. Notes written offline wait and are answered in their place.
- **All pages.** Every page at a glance, and a search through your own handwriting.
- **Art.** Draw it badly and get four proofs: ink, pencil, woodcut, manga. Circle a spot, write what should be there, and only that spot changes.
- **Story Adventure.** A book with pictures that listens: choose, write or draw what you do, and roll the die.
- **18 games**, from chess and sudoku to Draw and Guess.
- **The Desk.** Pages your agents build wait here for your pen: mark up, ask, approve.
- **Today and the sleep screen** show your day while the Kindle rests. Tap a to-do, or something that waits on you, and talk it over with your agent.

**[Install Archanum](docs/ARCHANUM.md)** · [Download for Kindle Scribe](https://github.com/lEWFkRAD/hermes-agents-guide-to-the-galaxy/releases)

The screens above are real, with example content. Archanum is not affiliated with or endorsed by Amazon. Kindle is a trademark of Amazon.com, Inc. or its affiliates.

## The whole project

![Hermes Notebook across handwriting-first tablets](docs/assets/hermes-notebook-hero.png)

> **New to the project?** Start with the [Hermes Notebook user guide](docs/USER_GUIDE.md). It explains everyday Kindle use first and keeps installation, security, architecture, and maintenance in a technical section at the back.

**Hermes Notebook** turns a Kindle Scribe (and stylus tablets) into a calm, handwriting-first companion and full e-ink workstation for [Hermes Agent](https://github.com/NousResearch/hermes-agent). Write naturally in ink, mark up living documents or entire websites, manage multi-host agent fleets, and route every note into the same Hermes sessions, memory, skills, and tools used across your other channels.

[![CI](https://github.com/lEWFkRAD/hermes-agents-guide-to-the-galaxy/actions/workflows/ci.yml/badge.svg)](https://github.com/lEWFkRAD/hermes-agents-guide-to-the-galaxy/actions/workflows/ci.yml)

Community contributions, including reviewed AI-assisted contributions, are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md).
This project is available under the [MIT License](LICENSE). Release history is tracked in [CHANGELOG.md](CHANGELOG.md); maintainers follow the tag-gated process in [RELEASING.md](RELEASING.md).

Run `npm run validate` before contributing. Security-sensitive bugs must be reported privately as described in [SECURITY.md](SECURITY.md).

---

## Surfaces & Platform Status

| Surface | Path | Status | What it provides |
| --- | --- | --- | --- |
| **Kindle Scribe (Stock Browser)** | [`public/`](public/) | **Live** | Zero-jailbreak Chrome 80 / Silk client: Live Page, Redline, Journey, Private Journal Mode, and Multi-Page **Site Review Studio** (`/review`) |
| **Archanum (native Scribe OS)** | [`scribe-shell/`](scribe-shell/) | **Active (jailbroken Scribe)** | Direct `/dev/fb0` e-ink framebuffer shell with Wacom pen/palm rejection, Paper, Builder, Art Studio, Morning Newspaper, Sheets, Reader, Manga, Remote Desktop, Games, Fleet Ops, PIN lock, and Air-Gap mode |
| **KOReader Lua Suite** | [`koreader/`](koreader/) | **Active (jailbroken Scribe)** | Native `hermes-deck`, `notebook`, and `artstudio` KOReader plugins with offline Lua tests |
| **Notebook Bridge** | [`server.mjs`](server.mjs) + [`lib/`](lib/) | **Live** | Zero-npm-dependency Node.js bridge with strict credential boundaries, multi-profile ownership locks, multi-pass Vision OCR, and 19 modular studio backends |
| **Hermes Platform Plugin** | [`kindle-plugin/`](kindle-plugin/) | **Live** | Localhost-only (`127.0.0.1:8793`) Hermes Gateway adapter with attested profile health checks |
| **Site Review CLI** | [`scripts/scribe-review/`](scripts/scribe-review/) | **Live** | Capture any website via Playwright into 3:4 e-ink sheets + bookmarked PDF, publish to `/review`, and pull crimson redlines back into your repo |
| **BOOX / Android Stylus** | [Hermes PR #61687](https://github.com/NousResearch/hermes-agent/pull/61687) | **Tester build** | Native Android APK with on-device ML Kit handwriting recognition and offline ink persistence |
| **iPadOS + Apple Pencil** | — | **Planned** | Supported by the gateway metadata contract; native client not yet shipped |

---

## Workstation Studios

- **Hermes Paper (`lib/paper-attachments.mjs`)** — Flowing handwritten notebook with fast multi-pass Vision OCR, inline Markdown/images/PDF/DOCX/XLSX previews, and continuous session memory.
- **Live Page, Redline & Journey (`lib/live-page*.mjs`)** — Sandboxed, scriptless living HTML workspace with DOM-anchored pen marks, non-destructive **Redline** suggestions, revision replay (**Journey**), and **Private Journal Mode**.
- **Multi-Page Site Review Studio (`lib/site-review.mjs`, `public/review.*`, `scripts/scribe-review/`)** — Capture every route of a website into 3:4 e-ink sheets with source-file headers and dot-grid margin pads; flip and redline across pages on your Scribe; tap **Send Edits Back** to composite crimson redlines (`annotated/sheet-NNN-redline.png`), run optional vision OCR, and write `EDITS.md` + `edits.json` straight back into the project workspace.
- **Builder & Multi-Format Artifacts (`lib/builder-pages.mjs`, `lib/artifact-renderer.mjs`, `lib/live-page-render.mjs`)** — Build, version, deploy (`/deployed/<slug>`), and import HTML, PDF, DOCX, XLSX, and image artifacts rasterized at 300 PPI e-ink resolution.
- **Art Studio (`lib/art-studio.mjs`)** — Sketch-to-image generation and iterative pen-over-artwork editing with version gallery history.
- **Morning Newspaper & Executive Agenda (`lib/newspaper.mjs`)** — Blackletter broadsheet digest (`The Hermes Morning Edition`) with configurable RSS topics, local NWS weather (`DIARY_WEATHER_LAT`/`LON`), and daily checkable agendas.
- **Hermes Sheets (`lib/sheets-store.mjs`)** — Formula spreadsheet studio (`SUM`, `AVERAGE`, cell citations, `.xlsx` export, and local spreadsheet browsing via `DIARY_EXCEL_DIRS`).
- **Reader, Manga, Remote Desktop, Games & Fleet Ops (`lib/reader-store.mjs`, `lib/manga-store.mjs`, `lib/remote-desktop.mjs`, `lib/games-ai.mjs`, `lib/fleet-*.mjs`)** — Document/arXiv reader, CBZ/folder manga library, e-ink remote desktop viewer/controller, AI-generated Connections & Mini Crossword puzzles, and multi-host agent fleet routing (including Modesty/Barbatos hosts).

---

## Architecture

```text
Kindle Scribe Browser (/live, /review)
Archanum, the native Scribe OS (scribe-shell)
KOReader Plugins (hermes-deck / notebook / artstudio)
BOOX / Android Stylus App
        |
        v  (explicit credential: DIARY_AUTH_TOKEN, DIARY_REMOTE_KEY, or DIARY_DEVICE_KEYS)
Notebook Bridge (server.mjs :8791)
  ├── Vision OCR & cleanup (multi-pass / direct vision endpoint)
  ├── Studio stores (Live Page, Site Review, Paper, Builder, Art, Newspaper, Sheets, Reader, Manga, Fleet)
  └── Localhost-only Hermes Kindle Adapter (127.0.0.1:8793)
        |
        v
Hermes Gateway, sessions, memory, skills, and tools
```

The e-ink device never sees a Hermes model API key or adapter secret. Browser and device credentials remain strictly separate from profile-owned adapter tokens, and publishing writes (`PUT /api/live-page`, `PUT /api/art/current`, `PUT /api/review/packets`) require a separate local loopback write token (`live-page-write.token`).

---

## Quickstart

### Supported baseline

- **Node.js:** 20 or 22 (zero npm runtime dependencies).
- **Host:** Windows 11 is the real-device reference environment; the Node bridge and test suites also run on Linux/macOS.
- **Hermes Agent:** compatibility is merge-gated against exact upstream commit `fdcae6debac4ad33adc449a4263433b389b563ef`. See [docs/HERMES_INTEGRATION.md](docs/HERMES_INTEGRATION.md).
- **Python (optional for adapter & capture/compositing):** Python 3.10+ (`Pillow` for crisp PNG redline compositing; `playwright` + `pymupdf` for `scripts/scribe-review/capture_site.py`).

Validate a fresh clone before configuring a device:

```powershell
npm ci --ignore-scripts
npm run validate
$env:DIARY_AUTH_TOKEN = [Guid]::NewGuid().ToString('N')
npm start
Invoke-RestMethod http://127.0.0.1:8791/api/config -Headers @{ "X-Diary-Auth" = $env:DIARY_AUTH_TOKEN }
```

## Run it

### 1. Install the Hermes platform plugin

Install and enable `kindle-plugin` into Hermes's persistent user-plugin directory (preserved across Hermes upgrades):

```powershell
hermes plugins install lEWFkRAD/hermes-agents-guide-to-the-galaxy/kindle-plugin --enable
hermes gateway restart
$headers = @{ "X-Kindle-Token" = $env:KINDLE_INGEST_TOKEN }
Invoke-RestMethod http://127.0.0.1:8793/health -Headers $headers
```

The installer prompts for `KINDLE_INGEST_TOKEN` and saves it in Hermes's local environment file. Set `KINDLE_ALLOWED_USERS` to the stable identity submitted by the bridge (for example, `kindle`). Keep `KINDLE_ALLOW_ALL_USERS` unset.

### 2. Start the Notebook bridge

Generate a browser credential, then launch `server.mjs`:

```powershell
$bytes = New-Object byte[] 32
$rng = [Security.Cryptography.RandomNumberGenerator]::Create()
$rng.GetBytes($bytes)
$rng.Dispose()
$env:DIARY_AUTH_TOKEN = [Convert]::ToBase64String($bytes).TrimEnd('=').Replace('+','-').Replace('/','_')
npm start
```

Open `http://<host-lan-ip>:8791/?k=<DIARY_AUTH_TOKEN>` once in the Scribe browser to pair via cookie, or configure `DIARY_REMOTE_KEY` and bookmark `/remote/<key>` (Live Page) and `/remote/<key>/review` (Site Review Studio).

### 3. Send any website to your Kindle Scribe for redlining

```bash
node scripts/scribe-review/send-site-to-scribe.mjs \
  --url https://example.com \
  --source ./my-site-repo \
  --title "My Website"
```

Open **Review** on your Kindle Scribe, mark up any sheets, tap **Send Edits -> Send All Edits Back**, and pull the structured edit brief back into your terminal:

```bash
node scripts/scribe-review/pull-scribe-edits.mjs --dir ./my-site-repo/scribe-reviews
```

See [scripts/scribe-review/README.md](scripts/scribe-review/README.md) for details.

---

## Configuration Reference

Either `DIARY_AUTH_TOKEN` or `DIARY_REMOTE_KEY` (or `DIARY_DEVICE_KEYS`) is required at startup.

| Variable | Default | Purpose |
| --- | --- | --- |
| `DIARY_PORT` | `8791` | Port the bridge listens on |
| `DIARY_HOST` | `0.0.0.0` | Bind address |
| `HERMES_HOME` | *(unset)* | Selected Hermes profile home. When set, Notebook data and backups default under `<HERMES_HOME>/notebook`. |
| `HERMES_PROFILE_NAME` | *(inferred)* | Optional assertion for the selected profile (`default` or named profile ID). |
| `HERMES_CONFIG` | `<HERMES_HOME>/config.yaml` | Explicit config path; must match the selected profile unless the dev override is enabled. |
| `DIARY_DATA_DIR` | profile `notebook/data` or checkout `data` | Active notebook state directory. |
| `DIARY_BACKUP_DIR` | profile `notebook/backups` or checkout `backups` | Backup destination; must not overlap the active data directory. |
| `DIARY_DEV_ALLOW_PROFILE_PATH_OVERRIDE` | `false` | Development-only escape hatch for external data/config paths (rejected in production). |
| `DIARY_AUTH_TOKEN` | *(required unless remote/device key set)* | LAN browser credential for `/api/*`, `/img/*`, and `/deployed/*`. |
| `DIARY_REMOTE_KEY` | *(required unless auth/device key set)* | Permanent bearer key for remote bookmarks (`/remote/<key>`, `/remote/<key>/live`, `/remote/<key>/review`). |
| `DIARY_DEVICE_KEYS` | `[]` | Optional JSON array of up to 32 independently revocable `{id,key,revoked}` device keys (minimum 32 chars each). |
| `DIARY_LIVE_WRITE_TOKEN` | *(generated locally)* | Optional override for the loopback-only publisher token (`live-page-write.token`) used by Live Page, Art Studio, and Site Review publishing. |
| `HERMES_ENDPOINT` | `http://127.0.0.1:8642/v1/chat/completions` | Upstream Hermes OpenAI-compatible gateway |
| `DIARY_TEXT_MODEL` | `hermes-agent` | Upstream text model name |
| `DIARY_VISION_ENDPOINT` | `http://127.0.0.1:8005/v1/chat/completions` | Vision model endpoint used for handwriting & redline OCR |
| `DIARY_VISION_MODEL` | `qwen3vl-8b` | Vision model name |
| `DIARY_VISION_TOKEN` | *(unset)* | Optional bearer token for the vision endpoint |
| `DIARY_DIRECT_OCR_ENDPOINT` | *(unset)* | Optional fast single-pass vision OCR endpoint (used by Paper and Site Review redline OCR) |
| `DIARY_DIRECT_OCR_MODEL` | `DIARY_VISION_MODEL` | Model name for direct OCR |
| `DIARY_DIRECT_OCR_TOKEN` | `DIARY_VISION_TOKEN` | Optional bearer token for direct OCR |
| `DIARY_OCR_CLEANUP_ENDPOINT` | `http://127.0.0.1:8020/v1/chat/completions` | Optional text model endpoint for OCR cleanup and reconciliation |
| `DIARY_OCR_CLEANUP_MODEL` | `qwen3.6-27b-nvfp4` | OCR cleanup model name |
| `DIARY_OCR_VOCAB` | *(unset)* | Optional comma-separated custom proper nouns / domain terms hinted to handwriting OCR |
| `KINDLE_ADAPTER_URL` | `http://127.0.0.1:8793/ingest` | Hermes Kindle platform ingest endpoint |
| `KINDLE_INGEST_HOST` | `127.0.0.1` | Adapter listener host (literal IPv4/IPv6 loopback only) |
| `KINDLE_INGEST_PORT` | `8793` | Adapter listener port (distinct per concurrent profile) |
| `KINDLE_INGEST_TOKEN` | *(required)* | Profile-scoped shared secret for adapter health and ingest |
| `KINDLE_INSECURE` | `false` | Explicit tokenless loopback development mode |
| `KINDLE_USER` | `kindle` | Stable Hermes user identity for the device |
| `KINDLE_REPLY_TIMEOUT` | `240` | Plain-decimal seconds (`0.01`–`300`) used in cross-runtime owner identity |
| `DIARY_CHAT_TIMEOUT_MS` | `120000` | Timeout for ordinary model and OCR requests |
| `DIARY_STREAM_TIMEOUT_MS` | `300000` | Timeout for streaming responses |
| `DIARY_ADAPTER_TIMEOUT_MS` | `KINDLE_REPLY_TIMEOUT * 1000 + 5000` | Outer timeout for Kindle adapter requests |
| `DIARY_WARM_TIMEOUT_MS` | `15000` | Timeout for background warm-up pings |
| `DIARY_FLEET_LOCAL_ID` | `primary` | Local host identifier shown in the Fleet host list |
| `DIARY_FLEET_LOCAL_LABEL` | `Primary Host` | Display label for the local host in Fleet UI |
| `DIARY_WEATHER_LAT` / `DIARY_WEATHER_LON` | *(unset)* | Optional coordinates for live NWS weather in the Executive Daily Agenda |
| `DIARY_WEATHER_CITY` | `Local Forecast` | Display label for weather header in the Executive Daily Agenda |
| `DIARY_EXCEL_DIRS` | *(unset)* | Optional comma/semicolon-separated extra local directories scanned by Hermes Sheets |
| `DIARY_PICTURES_URL` | `http://127.0.0.1:8127` | Picture service for Art and Story Adventure (OpenAI-style `/v1/images/generations` and `/v1/images/edits`) |
| `DIARY_NOVEL_OS_HOME` | `~/mcp-book-writing` | Folder that holds `Novel-OS/` and its `.venv/`, the library behind Story Adventure |
| `DIARY_NOVEL_OS_DATA` | *(unset)* | Optional separate data folder for that library |
| `DIARY_STORY_WORLD_STYLES` | `{}` | Optional JSON with a picture style per book: `{"<book id>":{"picture":"…","ink":"…"}}` |
| `DIARY_PYTHON_BIN` | `python` / `python3` | Optional Python binary override for Pillow redline compositing and artifact rendering |

---

## Key HTTP Endpoints

| Route | Purpose |
| --- | --- |
| `GET /live`, `GET /remote/<key>/live` | Stock Kindle Scribe Live Page, Redline, Journey, and Journal shell |
| `GET /review`, `GET /remote/<key>/review` | Multi-Page Site Review & Redline Studio |
| `POST /api/send` | Submit handwriting or text note (`stream: true`, `intent: redline\|journal\|build\|meeting-actions`) |
| `GET/PUT /api/live-page`, `/api/live-page/ink`, `/api/live-page/journey` | Revisioned Live Page content, synced strokes, and timeline replay |
| `POST /api/live-page/url` | Capture a live webpage into Live Page with origin metadata |
| `GET/PUT /api/review/packets`, `/api/review/packets/:id/pages/:page/ink`, `POST .../submit` | Site Review packet publishing (loopback write token), per-page ink persistence, PDF download, and crimson redline return submission |
| `/api/paper/*` | Hermes Paper inline attachments & e-ink renders |
| `/api/builder/*`, `/deployed/:slug` | Multi-format Build Artifacts (HTML/PDF/DOCX/XLSX) and deployed pages |
| `/api/art/*` | Proofs of a sketch, changing one circled spot, and the gallery |
| `/api/paper/pages` | Copies of the tablet's pages and the words read on them, for the search |
| `/api/today`, `/api/review/*` | The Today page, and the Desk with its verdicts |
| `/api/story/*`, `/api/games/*` | Story Adventure, and the games that need a player at the other end |
| `/api/newspaper/*`, `/api/newspaper/morning-brief` | Morning Newspaper broadsheet & Executive Daily Agenda |
| `/api/sheets/*` | Formula workbooks, cell citations, local `.xlsx` browsing, and export |
| `/api/reader/*`, `/api/manga/*`, `/api/desktop/*`, `/api/fleet/*` | Reader, Manga, Remote Desktop, and Fleet Ops backends |
| `GET /api/sessions`, `POST /api/channel/reset`, `POST /api/maintenance/archive` | Thread history, explicit session rotation, and image archiving |

---

## Multiple Hermes Profiles & Ownership Locks

The plugin resolves profile identity and secrets at adapter-construction time, then revalidates the selected profile's `.env` before dispatch and before returning a reply. Caller-supplied `user` or `profile` fields cannot select a different Hermes profile.

For each concurrently enabled profile, assign a distinct `KINDLE_INGEST_PORT` and `DIARY_PORT`, and launch a separate bridge with matching `HERMES_HOME`, token, user, and adapter coordinates. Before initializing state, each bridge acquires `.hermes-notebook-owner` inside its canonical data root so a live root has one process owner and shutdown releases ownership only after requests and persistence queues quiesce.

### Upgrading checkout-local v0.1 state

Version `0.2` refuses to start a selected profile while legacy checkout `data/` or `backups/` contain unmigrated state. Stop every bridge using the checkout, back up independently, export the destination profile's `HERMES_HOME`, and run `npm run migrate:profile`.

---

## Always-On Setup, Remote Access & Backups

- **Windows helpers:** `run-diary.cmd`, `launch-hidden.vbs`, `Hermes-Diary.task.xml`, and `Hermes-Diary-Archive.task.xml` are **single-profile convenience templates** — do not reuse their fixed task names for concurrent profiles, and never place adapter tokens in task XML or arguments.
- **Away from the LAN (Tailscale Funnel):** Read [SECURITY.md](SECURITY.md#deployment-threat-model) first. Configure `DIARY_REMOTE_KEY` (or per-device `DIARY_DEVICE_KEYS`), restart the bridge, and expose `http://127.0.0.1:8791` over HTTPS Funnel. Bookmark `https://<node>/remote/<key>` (and `/remote/<key>/review` for Site Review). Treat the full bookmark as a password.
- **Verified Backups:** Run `npm run backup` to produce atomic, SHA-256-manifested generations (default retention: 14 via `DIARY_BACKUP_KEEP`).
- **Delivery recovery & device revocation:** Live Page sends are claimed durably before dispatch so timeouts or restarts never silently replay uncertain sends; per-device `DIARY_DEVICE_KEYS` entries can be revoked independently without rotating other devices.

---

## Subproject Guides

- [docs/USER_GUIDE.md](docs/USER_GUIDE.md) — Plain-language everyday guide + technical reference
- [docs/ARCHANUM.md](docs/ARCHANUM.md) — Install and set up Archanum on a Kindle Scribe
- [scribe-shell/README.md](scribe-shell/README.md) — Building Archanum (`hermes-shell`) from source
- [koreader/README.md](koreader/README.md) — Native KOReader Lua plugins (`hermes-deck`, `notebook`, `artstudio`)
- [scripts/scribe-review/README.md](scripts/scribe-review/README.md) — Two-way Website-to-Kindle-Scribe capture & redline CLI
- [kindle-plugin/README.md](kindle-plugin/README.md) — Hermes platform adapter documentation
- [docs/HERMES_INTEGRATION.md](docs/HERMES_INTEGRATION.md) — Upstream Hermes commit pin and upgrade policy
