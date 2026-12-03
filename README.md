<div align="center">
  <img src="assets/PopMaxLogo.svg" alt="PopMax logo" width="88" height="88" />
  <h1>PopMax</h1>
  <p>
    <strong>A fast, keyboard-first Windows application launcher built with Rust and GPUI.</strong><br />
    Press <code>Alt+Space</code> anywhere to fuzzy-search your Start Menu, run web searches with <code>!bangs</code>, pin daily apps, and switch across 21 built-in theme packs.
  </p>
  <p>
    <a href="https://popmax.khaledtf19.workers.dev"><strong>Website &amp; Live Demo</strong></a>
    &nbsp;·&nbsp;
    <a href="https://github.com/khaledtf19/popMax/releases/latest"><strong>Download for Windows</strong></a>
    &nbsp;·&nbsp;
    <a href="#keyboard-shortcuts">Shortcuts</a>
    &nbsp;·&nbsp;
    <a href="#build-from-source">Build from Source</a>
  </p>
  <br />
  <img src="website/public/popmax-screenshot.png" alt="PopMax precision command palette showing search, compact favorites strip, and Start Menu apps" width="680" />
</div>

---

## Why PopMax?

PopMax is a native Windows command palette designed to stay instant, local-only, and out of your way:

- **Native Rust + GPUI speed** — GPU-accelerated UI built on Zed's [GPUI](https://github.com/zed-industries/zed) toolkit, with zero Electron or WebView overhead.
- **Instant fuzzy search** — filters your Start Menu shortcuts as you type inside a smooth, virtualized list.
- **Bang web shortcuts (`!`)** — type `!` to browse all 9 built-in bangs inline, or type `!g rust async`, `!y lofi`, or `!gh popmax` to jump straight to a web search. No matching apps? Press Enter for a one-click Google fallback search.
- **Compact favorites strip (`^1`–`^6`)** — pin up to 6 go-to apps with `Ctrl+D` and launch them anytime with `Ctrl+1` through `Ctrl+6`.
- **Live-preview theme switcher (`Ctrl+T`)** — includes 21 curated theme packs (Tokyo Night, Catppuccin, Gruvbox, Everforest, Ayu, Solarized, Matrix, and more). Arrow through themes to preview live; press `Enter` to save or `Esc` to roll back.
- **Quiet tray app** — single-instance background utility with an optional start-on-login toggle in the system tray menu.
- **Fast startup with smart caching** — extracts Windows app icons in parallel (`rayon`) and fingerprints Start Menu + Registry state so subsequent startups skip full rescans unless your installed apps change.

---

## Install

### Option 1: Windows Installer (Recommended)

1. Download **`PopMax-Setup.exe`** from the [latest GitHub release](https://github.com/khaledtf19/popMax/releases/latest).
2. Run the installer — it installs per-user into `%LOCALAPPDATA%\Programs\PopMax` (no admin rights or UAC prompt required) and creates a desktop shortcut.
3. Launch PopMax; its icon appears in the Windows system tray.
4. Press **`Alt+Space`** from anywhere to open the launcher.

> Requires Windows 10 or Windows 11 (64-bit).

### Option 2: Build from Source

Requires a recent [Rust toolchain](https://rustup.rs/). The first build compiles GPUI and `gpui-component` from Git, so it takes a few minutes; incremental builds after that are fast.

```powershell
git clone https://github.com/khaledtf19/popMax.git
cd popMax
cargo run --release
```

---

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Alt+Space` | Summon or hide PopMax from anywhere |
| `Type` | Fuzzy-filter apps, commands, or `!bangs` |
| `↑` / `↓` | Move selection or live-preview themes |
| `Enter` | Launch selected app, run bang search, or apply theme |
| `Ctrl+D` | Pin or unpin the selected app |
| `Ctrl+1` .. `Ctrl+6` | Instant-launch pinned favorite #1–#6 |
| `Ctrl+T` | Toggle live Theme Switcher mode |
| `Ctrl+K` | Focus the search bar |
| `Esc` | Cancel theme preview or hide PopMax |

---

## Bang Shortcuts

Type `!` to browse all shortcuts inside PopMax, or type a prefix followed by a space and your query:

```text
!g rust async await        → Google
!y lofi focus beats        → YouTube
!gh gpui windows launcher  → GitHub
```

| Bang | Site |
| --- | --- |
| `!g` | Google |
| `!y` | YouTube |
| `!w` | Wikipedia |
| `!gh` | GitHub |
| `!r` | Reddit |
| `!a` | Amazon |
| `!s` | Stack Overflow |
| `!m` | MDN |
| `!x` | X / Twitter |

---

## Configuration & Local Data

PopMax stores all data locally under `%LOCALAPPDATA%\PopMax\`:

- `config.json` — active theme name (defaults to **Tokyo Night**)
- `favorites.json` — your pinned favorites
- `icons\` — cached PNG app icons extracted from Windows shortcuts
- `scan_cache.json` — cached Start Menu app index

**How the scan cache works:** scanning Start Menu `.lnk` files is the main startup cost, so PopMax fingerprints the `.lnk` file list (path, modified time, size) and the Windows `Uninstall` registry roots. Whenever you install, uninstall, or edit an app shortcut, the fingerprint changes and triggers a fresh scan automatically. Deleting `scan_cache.json` is always safe and simply forces a fresh scan on next launch.

---

## Project Structure

PopMax is organized as a Rust workspace that separates core logic, GPUI views, and platform integrations:

```text
PopMax/
├── src/                              # Windows binary entry point & platform wiring
├── crates/
│   ├── popmax-core/                  # Platform-agnostic search, bangs, favorites, selection, config & ports
│   ├── popmax-ui/                    # GPUI views (command palette, favorites strip, virtual list, 21 theme packs)
│   ├── popmax-platform-windows/      # Win32 tray, global hotkey, autostart, Start Menu scanner & icon extraction
│   ├── popmax-platform-web/          # Browser platform port implementation
│   └── popmax-web/                   # Experimental GPUI-to-WASM shell
├── website/                          # Astro landing page & interactive launcher demo (deployed on Cloudflare Workers)
├── assets/                           # Brand SVG logo, multi-size Windows .ico, and audio
├── res/                              # Windows resource script (embeds PopMaxIcon.ico via build.rs)
└── installer/                        # Inno Setup Windows installer script (PopMax.iss)
```

---

## Development

```powershell
cargo check                              # Fast type check
cargo build                              # Debug build
cargo build --release                    # Optimized release build
cargo test --workspace                   # Run unit tests across all crates
cargo fmt                                # Format Rust code
cargo clippy --all-targets --all-features
```

To run the landing page locally:

```powershell
cd website
pnpm install
pnpm dev
```

---

## Built With

- **[Rust 2024](https://www.rust-lang.org/)** — memory-safe native performance
- **[GPUI](https://github.com/zed-industries/zed)** & **[gpui-component](https://github.com/longbridge/gpui-component)** — GPU-accelerated UI framework and widgets
- **[windows-rs](https://crates.io/crates/windows)** — official Win32 API bindings (`Shell_NotifyIconW`, `ExtractIconExW`, `RegisterHotKey`, `CreateMutexW`)
- **[rayon](https://crates.io/crates/rayon)** — parallel icon extraction
- **[Inno Setup](https://jrsoftware.org/isinfo.php)** — per-user Windows installer
- **[Astro](https://astro.build/)** & **[Cloudflare Workers](https://workers.cloudflare.com/)** — project website

## License

MIT — see [LICENSE](LICENSE) for details.
