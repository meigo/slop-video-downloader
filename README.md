# Slop Video Downloader

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

Desktop app that turns a local video or a public **YouTube**, **Vimeo**, or **X (Twitter)** video URL into a short, browser-friendly **H.264 + AAC MP4** clip (or AAC **M4A** audio).

Open a file or paste a URL → preview in-app → set in/out on a timeline → export a trimmed clip (default max height 1080p, audio on, save under `~/Movies/Slop Refs`).

![Slop Video Downloader — URL bar, player, export panel, and timeline](docs/screenshot.png)

**Stack:** Tauri 2 + SvelteKit + TypeScript, with **FFmpeg**, **ffprobe**, and optionally **yt-dlp** as external tools on your `PATH`.

**Platforms:** macOS (Apple Silicon and Intel) and Windows (64-bit), both on the
[releases page](https://github.com/meigo/slop-video-downloader/releases). The Windows builds
are produced by CI and pass their tests there, but have not been exercised by the author on
a real Windows machine — please report anything broken.

The builds are not signed with an Apple Developer ID, so macOS blocks the first launch. After dragging the app to Applications, run `xattr -cr "/Applications/Slop Video Downloader.app"` in Terminal, or open it once and click **Open Anyway** in **System Settings → Privacy & Security**. Right-click → Open does not work for unsigned apps.

## Features

- Open a file with **⌘/Ctrl + O** or drag it into the window
- YouTube / Vimeo / X URL paste + metadata fetch
- Local previews with an in-session download cache
- Timeline in/out with drag handles, **To In** / **To Out**, **Play selection**, and keyboard shortcuts
- Full-video play or selection loop
- Export **video** (H.264 MP4) or **audio only** (AAC M4A)
- Dependency check for `yt-dlp` / `ffmpeg` with install hints
- macOS-first (Finder reveal on export)

## Requirements

| Tool | Notes |
|------|--------|
| **Node.js** | For frontend tooling (`npm`) |
| **Rust** | Stable toolchain (`rustc` / `cargo`) for the Tauri backend |
| **yt-dlp** | Required for online sources only |
| **ffprobe** | Local media inspection, normally installed with FFmpeg |
| **ffmpeg** | Trim / mux / transcode to clean H.264+AAC MP4 |

On macOS with Homebrew:

```bash
brew install yt-dlp ffmpeg
```

On Windows:

```
winget install yt-dlp.yt-dlp
winget install Gyan.FFmpeg
```

The installer is unsigned, so SmartScreen may warn — choose **More info → Run anyway**.

Also install a recent Node LTS and the [Rust toolchain](https://rustup.rs/). Tauri 2 may need additional platform system libraries — see the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

**Supported sources**

- Local MP4, MOV, M4V, MKV, WebM, AVI and MPEG files with a video track. If the player cannot decode the file, FFmpeg creates a temporary H.264 preview. Exports always read the original.

- **YouTube**, **Vimeo**, and **X (Twitter)** posts that contain video.
- Other sites are rejected until allowlisted.
- **Vimeo** and **X** use Chrome cookies (`--cookies-from-browser chrome`): log into the site in Chrome, open the video/post, then Fetch. On macOS, allow Keychain access if prompted. On Windows, Chrome cookie import is broken (Chrome 127+ app-bound encryption), so Vimeo and X are not currently usable on Windows in this app.
- Text-only / image-only X posts fail (no video stream).
- If section download isn’t supported for a site, export may **download more of the media** before trimming.

**YouTube** usually works without cookies.

**Notes**

- Install FFmpeg with ffprobe on your `PATH`. Add yt-dlp for online sources. These tools are installed separately.
- **Not bundling ffmpeg is deliberate.** An ffmpeg build that can encode H.264 normally links libx264, which is GPL, so shipping one in this MIT-licensed installer would pull GPL obligations (and an H.264 encoder) along with it. Requiring a user-installed ffmpeg keeps that out of the picture — please keep it that way.
- Keep yt-dlp updated when a site stops working.

## Development

```bash
npm install
npm run tauri dev
```

Other useful scripts:

| Command | Purpose |
|---------|---------|
| `npm run dev` | Vite/SvelteKit only (no Tauri shell) |
| `npm run build` | Production frontend build |
| `npm run check` | `svelte-check` / TypeScript |
| `npm run tauri build` | Package the desktop app |

## Tests

Frontend (Vitest):

```bash
npm test
```

Rust backend:

```bash
cd src-tauri && cargo test
```

With FFmpeg and ffprobe installed, run `cargo test -- --include-ignored` from `src-tauri` to test waveform generation, local file handling and constant- and variable-rate video trims on generated media.

## Usage

1. Launch the app (`npm run tauri dev` or a built binary).
2. Click **Open file** or drop a video into the window for local editing.
3. For an online video, paste a YouTube, Vimeo, or X URL and click **Fetch**.
4. Wait for metadata and a local preview. The filmstrip appears first, followed by the waveform if audio is available.
5. Set **in** and **out** on the timeline (drag handles, **Set In** / **Set Out**, or keys **I** / **O**). Use **To In** / **To Out** to jump the playhead; **Play selection** loops the range.
   Use **Fit selection** to zoom around the trim points or **Fit all** to see the entire video. Zoom with **−** / **+**, the slider, or Ctrl/⌘ + scroll over the ruler. Pan with the lower slider, horizontal scroll, Shift + drag, or middle-button drag. Turn off **Follow** to keep the view fixed during playback. Click the time readout to center the playhead. Zooming and panning leave the export range unchanged.
   The filmstrip samples the visible range when the preview can seek. Edit **In** and **Out** in seconds or HH:MM:SS.mmm and press Enter. Use ↑ and ↓ in either field to move it by one frame.
6. Optionally choose **export type** (video MP4 or audio-only M4A), video preset and audio inclusion, and output folder (defaults: 1080, audio on, `~/Movies/Slop Refs`).
7. Click **Export clip** / **Export audio**. Use **Cancel export** to stop a download or encode. On success the file is revealed in Finder (macOS) / equivalent opener elsewhere.

The panel previews the filename and approximate output size. Existing names receive a numeric suffix. Video estimates vary with content because encoding uses constant quality.

**Saved selections**

The toolbar groups selection playback, trim points, time, editing, snapping and zoom. Hover over an icon for its action and shortcut. The magnet toggles **Snap** and the crosshair toggles **Follow**. Hover over the timeline to preview a frame without moving the playhead. **Snap** aligns trim points with the playhead and saved edges, and with frames at high zoom. Hold Shift while dragging a handle or range to bypass snapping.

Drag the highlighted waveform to move both trim points together. For silent videos, drag the bottom of the selected filmstrip. Drag either edge to adjust one trim point.

Click the bookmark or press **B** to save the current range. The **Selections** strip appears with the first bookmark and disappears when you remove the last one. Click a saved range to load it, or remove it with **×**. Edits affect only the current selection. Use the pencil to name a selection. **Export all** numbers files in list order and uses the clip name or the source title. **Export clip** exports the current selection using the source title.

Batch progress appears on each clip. Skip a queued clip, or cancel the batch to stop the current export and leave completed files in place. Retry a failed or cancelled clip individually.

The app stores the last ten source URLs or file paths with their selections, zoom and export settings on this device. Reopen the same file or fetch the same URL to restore the edit. If the source ID or duration changes, the app starts a fresh edit.

For a capped online video export, the app uses the local preview if ffprobe confirms sufficient height and any requested audio. Otherwise it downloads from the source. Audio-only and source-resolution exports always use the source.

**Export types**

- **Video (MP4)** — H.264 + optional AAC. Small, Compact and Reference cap the height at 480p, 720p and 1080p respectively. Source resolution keeps the original dimensions with even-pixel padding if needed. All presets re-encode.
- **Audio only (M4A)** — AAC soundtrack for the same in/out range.

The current session caches up to three preview files with a combined budget of 1 GiB. The active file can exceed that budget. Evicted downloads and failed preview jobs are cleaned up, and the cache is cleared on normal window close. The app remembers the last non-maximized window size.

Keyboard (when focus is not in an input):

- **⌘/Ctrl + O** — open a local video
- **?** — shortcuts reference
- **B** — save the current selection
- **⌘/Ctrl + Z** — undo a trim, move, or clip list edit
- **⌘/Ctrl + Shift + Z** — redo

- **Space** — play / pause  
- **←** / **→** — skip back / forward **5s** (same as the transport buttons)  
- **Shift+←** / **Shift+→** — skip **10s**  
- **I** — set in point to playhead  
- **O** — set out point to playhead  
- **,** / **.** — pause and step one frame backward / forward using the reported frame rate (30 fps fallback, approximate for variable frame rates)
- **+** / **−** — zoom in / out
- **F** / **0** — fit selection / fit all

Skip steps are fixed seconds (not a fraction of duration) so short reference clips and long videos both feel predictable — the usual web-player pattern (e.g. YouTube).

## Project layout

```
src/                 Svelte UI (URL bar, player, timeline, export panel)
src-tauri/           Rust commands (deps, metadata, preview, export, settings)
docs/                Screenshot and design notes (superpowers/)
```

## Copyright and usage

Slop Video Downloader is a clipping tool for YouTube, Vimeo, and X. It fetches what those sites
serve to your own session and trims it locally; it grants you no rights to the media itself.
Whether a given video may be downloaded, and what you may do with the clip afterwards, depends on
the copyright in the work, the licence the uploader chose, and the terms of the site you got it
from. Publicly visible is not the same as freely reusable. That call is yours.

The app accepts only YouTube, Vimeo, and X URLs and rejects everything else. yt-dlp refuses
DRM-protected streams, and nothing here tries to work around that.

**Vimeo and X use your logged-in Chrome session** (`--cookies-from-browser chrome`). Downloading
can breach a site’s terms of service even where copyright law would permit the copy, and the usual
consequence is losing the account you are signed into rather than a copyright claim — so decide
whether that is a risk you want to take with that account.

## License

[MIT](LICENSE)
