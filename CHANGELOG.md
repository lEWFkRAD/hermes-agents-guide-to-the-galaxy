# Changelog

All notable changes to Hermes Notebook, Scribe OS, KOReader plugins, and the Kindle Scribe Hermes adapter are documented here. The project follows Semantic Versioning for repository tags.

## [0.2.0] - Unreleased

## Delivery recovery and device revocation

Live Page sends are persisted as uncertain before dispatch. A timeout or bridge restart never silently releases them for replay, even with a new send ID or resend flag. Completed replies still replay from the cache. Ink remains visible; check Hermes history before explicitly beginning new work after an uncertain delivery. This protects Live Page sends; older notebook send paths do not yet provide the same durable delivery contract.

`DIARY_DEVICE_KEYS` is an optional private JSON array of `{id,key,revoked}` entries (maximum 32). Generate independent random keys of at least 32 characters. Use `/remote/<device-key>` bookmarks. Set one entry's `revoked` to true and restart the owned bridge to revoke that device without rotating the others. Device keys must differ from each other and from legacy credentials. Legacy shared keys remain valid until separately removed. All device keys grant the same notebook access; none grants the private Live Page publisher capability. Never commit keys.

Physical acceptance remains pending for stock Kindle sleep/wake, airplane-mode reconnect, browser reload, lost server response, and ink restoration. Desktop synthetic tests do not certify Kindle storage or e-ink behavior.

### Added

- **Archanum, the named release of the native Scribe OS** — new Today home and live sleep screen, one look on every screen, and an [install guide](docs/ARCHANUM.md).
- **Pages (`lib/paper-pages.mjs`)** — an overview of all pages, a search in the handwriting, a copy on the bridge, and offline notes that are answered in their place.
- **The Desk (`lib/review-desk.mjs`)** — pages from agents are kept with their drafts and wait for a verdict. It replaces the Builder screen.
- **Art (`lib/art-proofs.mjs`, `scribe-shell/src/ink.rs`)** — real drawing tools, four proofs of a sketch, and changing only what is circled.
- **Story Adventure (`lib/story*.mjs`)** — illustrated stories with choices, drawn answers and dice.
- **More games** — Spelling Bee, Word Search, Hangman, Checkers, Reversi, Dots and Boxes, Battleship, Solitaire, and Draw and Guess.
- **Streaming answers on Paper** — words appear while the agent is still writing.
- **Talk about a line of the Today page** — a tap on a line under To do or Waiting on you opens a paper page of its own. The agent looks the line up, says what is open and asks one question. The same line tapped again goes back to that page.
- **Multi-Page Site Review Studio & CLI (`/review`, `lib/site-review.mjs`, `public/review.*`, `scripts/scribe-review/`)** — Capture every route of a website via Playwright into Kindle Scribe-proportioned (`1488x1984`) e-ink markup sheets and a bookmarked write-on PDF; annotate across pages with auto-saved per-page ink; submit crimson redline composites, optional vision OCR readings, and `EDITS.md` + `edits.json` bundles straight back to the target workspace.
- **Native Rust Scribe OS (`scribe-shell/`)** — Direct Linux `/dev/fb0` e-ink workstation featuring Paper, Builder, Art Studio, Morning Newspaper, Executive Daily Agenda, Sheets, Reader, Manga, Remote Desktop, Games, Fleet Ops, PIN lock, palm rejection, and Air-Gap mode.
- **KOReader Lua Plugin Suite (`koreader/`)** — Native `hermes-deck`, `notebook`, and `artstudio` plugins with offline Lua regression tests.
- **Workstation Bridge Modules (`lib/`)** — Added `paper-attachments`, `art-studio`, `builder-pages`, `artifact-renderer`, `live-page-render`, `newspaper`, `sheets-store`, `reader-store`, `manga-store`, `remote-desktop`, `games-ai`, `fleet-hosts`, `fleet-ops`, and `site-review`.
- **Private Journal Mode & Live Page URL Capture** — Added non-destructive mental-health reflection journal mode (`intent: "journal"`, Daily Check-In template) and `/api/live-page/url` webpage capture with origin metadata.
- **Configurable Environment Controls** — Added `DIARY_OCR_VOCAB`, `DIARY_WEATHER_LAT`, `DIARY_WEATHER_LON`, `DIARY_WEATHER_CITY`, `DIARY_EXCEL_DIRS`, `DIARY_FLEET_LOCAL_ID`, `DIARY_FLEET_LOCAL_LABEL`, and `DIARY_PYTHON_BIN` so personal/regional settings stay strictly out of source code.
- **Release & CI Infrastructure** — Locked Node validation, exact Python dev pins, merge-gating DCO/audit/package CI workflows, whole-product + root-layout plugin archives with SHA-256 checksums, multi-profile ownership locks, and verified `npm run migrate:profile` migration.

### Changed

- **Changing a circled spot (`lib/art-proofs.mjs`)** — the picture service is told which finished picture it edits, its style, and the size and place of the new part. A circle and words written with a drawing tool count as a note and are taken out of the picture again.
- An answer that arrives while the Kindle sleeps no longer covers the sleep screen.
- The handwriting font for quotes is now Courgette (SIL OFL). Licence texts for all bundled fonts and word lists ship with the source.
- Page copies go to the primary bridge when no second one is set up.
- Overhauled `README.md`, `scribe-shell/README.md`, `docs/USER_GUIDE.md`, and `site/index.html` to document all current surfaces, studios, environment variables, and Site Review workflows.
- Kindle plugin resolves the active profile through the public
  `hermes_constants` helpers instead of `hermes_cli.profiles`, declares
  `requires_hermes: ">=0.23"` and bounded `python_dependencies: ["aiohttp>=3.9,<4"]`,
  uses Hermes 1.0 PM guidance (`hermes pm repair`), publishes BasePlatformAdapter
  connected/disconnected lifecycle status for live gateway reconciliation, and
  ships its own README with a disclosure section for the Hermes plugin catalog.
- Resolved `HERMES_HOME` and Windows `%LOCALAPPDATA%\hermes` consistently across
  `lib/fleet-hosts.mjs` and `integrations/live-page/live_page_mcp.py`.
- Aligned repository, plugin manifest, and runtime version metadata at `0.2.0`.
- Migrated the plugin's credential prompt to Hermes's `password: true` manifest contract.

### Security

- Removed hardcoded personal hostnames, local vault directories, city coordinates, firm OCR vocabulary, and tracked session plan artifacts from public source code; replaced with explicit environment variables.
- Protected `/api/review/*` behind the unified credential policy (`requestAuth.protectedRequestOk`), restricted packet publishing (`PUT /api/review/packets`) to loopback + `x-diary-live-write`, and authorized `/remote/<key>/review` bookmarks using exact timing-safe credential checks.
- Hardened archive hygiene and the release path against mutable dependencies and unreviewed tags.
- Removed shared HKCU credential reloading from the Windows bridge wrapper so one profile cannot overwrite another profile's adapter identity.
- Restricted retention deletion to bounded counts of receipt-owned backup generations, preserving unrelated directories under custom backup roots.
- Required an explicit browser credential for every API/image request and removed peer IP, Host, Origin, and forwarding headers from authorization.

## [0.1.0] - 2026-07-11

- First public Kindle Scribe notebook bridge and Hermes platform-plugin baseline.

[0.2.0]: https://github.com/lEWFkRAD/hermes-agents-guide-to-the-galaxy/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/lEWFkRAD/hermes-agents-guide-to-the-galaxy/releases/tag/v0.1.0
