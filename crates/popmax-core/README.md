# popmax-core

Platform-independent building blocks for PopMax.

This crate owns:

- the item/command data model (`Item`, `Kind`, `RunCommand`)
- bang parsing and URL building
- fuzzy search over item names
- favorite collection rules (including the six-item limit)
- selection transitions (wrapping next/previous)
- the config data shape and JSON conversion

It must **not** depend on:

- GPUI or gpui-kit
- Windows APIs, `winreg`, `lnk`, or `webbrowser`
- `std::process::Command`
- filesystem paths or environment variables

File I/O, process launching, tray/hotkey handling, and app discovery belong to
platform crates that adapt those capabilities to these types. This boundary is
what will eventually let the same UI compile for both Windows and WebAssembly.
