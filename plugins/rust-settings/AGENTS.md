# rust-settings

Settings app: Win+I and the bar menus open it instead of Windows Settings (so it works without Explorer). Test with
`scripts\check.ps1 -p rust-settings`; look at it with `scripts\shot-window.ps1 rust-settings out.png`.
It changes real system state (display mode, volume, Wi-Fi, services): run it only for a safe look, not to try risky pages.

The window is `main.rs` (types, state, entry) plus feature modules that use documented Win32 or WinRT calls only: no `reg.exe`, no
shell, no strings run as commands.

| File under `src/` | What |
|---|---|
| `rows.rs` | the rows of every page |
| `draw.rs` | drawing the window |
| `handlers.rs`, `input.rs` | window-procedure arms; clicks, navigation, running commands |
| `labels.rs`, `prompts.rs` | current values as text; text prompt and Wi-Fi dialogs |
| `sys.rs` | registry reads and writes |
| `display.rs` | resolution, refresh rate, orientation, scale, HDR, night light |
| `audio.rs` | volume, mute, device lists (uses `yrust-common` feature `audio`) |
| `net.rs`, `wifi.rs`, `hotspot.rs`, `bt.rs` | adapters, WLAN API, mobile hotspot, Bluetooth and airplane mode |
| `power.rs` | battery, power plan, drive space |
| `security.rs`, `wu.rs` | Security Center and Defender; Windows Update Agent |
| `live.rs` | video wallpapers from the Wallpaper Engine Workshop (played by `plugins/rs-wallpaper`) |
| `walls.rs` | Personalization page → Browse free wallpapers: a gallery with built-in previews (`data/wallpapers.*`); a click downloads the picture from its GitHub project at a fixed commit. Add pictures with `scripts/wallpapers.py`; only licences that let anyone share them (`data/WALLPAPERS.md`) |
| `bloat.rs` | Apps page → Preinstalled apps: the list of removable apps, removing for this user (no admin) or everyone (`--bloat`, one UAC prompt). Only apps of its table can go; never test a removal on a real PC without asking |
| `ext.rs`, `menu.rs` | proxy, VPN, disk cleanup; the right-click menu extensions |

A page that has no own implementation opens Windows' Settings page (`common::settings`), which works only while Explorer is the shell.
