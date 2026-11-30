# KOReader Client for Kindle Scribe

Native KOReader plugins (`v2026.07.1`) for using Hermes directly on a jailbroken Kindle Scribe.

## Plugins

- **`plugins/hermes-deck.koplugin`**: Minimal e-ink home screen with **New Paper**, **Current Page**, **Art Studio**, **Continue Reading**, **Books & Library**, and **Chat History**. Secondary controls (Bridge Settings, connection test, stock KOReader browser, reboot) live in the top-left menu.
- **`plugins/notebook.koplugin`**: Paper-first Hermes client combining:
  - Ruled or blank e-ink paper with direct Wacom stylus writing and eraser support (`Input:registerStylusCallback`)
  - Live HTML page rendering (`ScrollHtmlWidget`) directly underneath your stylus ink so you can read, scroll with your finger, and mark up HTML pages with your pen
  - **Send** (handwritten notes & chat replies), **Edit Page** (redline markup over HTML pages), **Type** (keyboard notes), **Chat** (full conversation history), and **New Paper** (fresh blank sheet + new thread)
  - In-app **Bridge Settings** stored in KOReader's `settings.reader.lua` (no hardcoded credentials in source)
- **`plugins/artstudio.koplugin`**: Dedicated e-ink Art Studio:
  - Draw sketches with 5 brushes (`Fine`, `Med`, `Bold`, `Shade`, `White`) and hardware eraser tip
  - Send sketches or prompts (**Make Art**) to Hermes to generate artwork with your configured image models (Imagination Studio / FLUX / Qwen-Image / ComfyUI)
  - Generated artwork displays directly on the canvas so you can sketch edits right on top of it and send back (**Edit Art**), with version **Gallery** support

## Testing & Deployment

Run the offline Lua test suite:

```bash
bash koreader/test/run.sh
```

Deploy to a plugged-in Kindle Scribe (backs up existing plugins first, runs tests, then copies via `gio copy`):

```bash
bash koreader/deploy.sh
```
