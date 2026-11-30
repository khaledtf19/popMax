# popmax-ui

GPUI views for PopMax: the launcher window, search/favorites/results list, theme
loading and the theme switcher.

This crate depends only on `popmax-core` and `gpui-kit`. It never imports Win32
APIs, registry crates, `webbrowser`, or filesystem path helpers. Platform
capabilities are injected once at startup with `init_platform(...)` and accessed
through the `Platform` ports from `popmax-core`.

Themes and the fallback icon are bundled here so a future WebAssembly shell can
use the same views without Windows assets on disk.
