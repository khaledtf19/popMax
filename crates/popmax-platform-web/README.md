# popmax-platform-web

Browser implementation of the ports in `popmax-core`.

A browser has no Start Menu, Win32 icon extraction, tray, global hotkey or
process launching, so this crate:

- provides a seeded app list (Claude Code, ChatGPT, Zed, Zen, Discord, Google Chrome, Obsidian)
- treats icon extraction as a no-op (the UI draws a placeholder tile)
- opens URLs through `window.open`
- keeps config/favorites in memory
- makes tray, startup and window show/hide no-ops

Together with `popmax-web`, this lets the same `popmax-ui` views compile for
`wasm32-unknown-unknown`.
