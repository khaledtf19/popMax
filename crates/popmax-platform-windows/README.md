# popmax-platform-windows

Windows implementation of the ports defined in `popmax-core`.

Contains the code that cannot run in a browser or on other platforms:

- Start Menu `.lnk`, `shell:AppsFolder` (MSIX/UWP/built-in apps), and registry app scanning
- Win32 and Shell (`IShellItemImageFactory`) icon extraction and caching
- global hotkey (`Alt+Space`) registration
- system tray icon and menu
- login-item ("Run" key) management
- config/favorites file I/O under `%LOCALAPPDATA%`
- process/URL launching and window show/hide
- single-instance mutex

The UI depends only on `popmax_core::ports`; `WindowsPlatform` implements those
traits here. Replacing this crate with a Web/other-platform implementation
should not require changing the UI views.
