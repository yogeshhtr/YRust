# topbar

The taskbar replacement. `main.rs` holds types, shared state, the window procedure and `main`; `fly.rs` is the flyouts (Start, Wi-Fi, volume, calendar). Do not start the bar to try a change unless asked: it hides the Windows taskbar. Test with `scripts\check.ps1 -p topbar`.

| File under `src/` | What |
|---|---|
| `activate.rs`, `activate/wheel.rs` | bringing a window to the front, opening and closing apps; the mouse wheel over an app's button. |
| `elevate.rs` | "Run as administrator": through a copy of the bar with normal rights (`--runas`), so Windows always asks |
| `alt_order.rs` | Alt+Tab order for the switcher |
| `anim.rs` | easing, hover and press animation, the bar sliding in and out. |
| `app_icon.rs` | The app-icon size rule, kept free of Windows calls so it can be tested on any host. |
| `appmenu.rs` | the right click menu of a button and moving the bar between monitors. |
| `apps.rs` | programs, shortcuts, package ids and their icons. |
| `buttons.rs` | the window list, the buttons, their order, layout and hit testing. |
| `buttons/moved.rs` | a window moved to another display changes bars ("only this monitor's windows") |
| `clip.rs` | Win+Shift+S: interactive snip overlay (Region/Window/Full), inline annotations (Pen/Box/Arrow/Blur), Pin, Edit, Save, Copy. Win+Shift+R opens it on Video: the selection is recorded by `rec.rs`. `topbar --clip [video]` opens it without a bar. |
| `clip/ui.rs` | Pure layout, hit-testing, and geometry for the snip overlay (host-tested). |
| `clock.rs` | clock texts, their settings, and the Discord badge. |
| `discord.rs` | Discord's unread count, read from its window title ("(3) Discord \| Friends"). Under Explorer the app's own ove |
| `emoji.rs` | Win+. / Win+; without Explorer (#581): borderless Windows 11 Fluent emoji & symbol picker. Captures the foregr |
| `emoji_data.rs` | Generated from Unicode emoji-test.txt (fully-qualified, base emojis). |
| `events.rs` | window events and the keyboard hook helpers. |
| `file_manager.rs` | The old File Explorer shortcut and the default Rust shortcut are aliases only while Rust Explorer handles fold |
| `fit.rs` | how long the bar must be to fit its buttons (pure, tested) |
| `fly.rs` | Own flyouts instead of the stock Windows ones: Start (search + all apps + power), Wi-Fi, volume, battery (+ br |
| `fly/appicons.rs` | loading icons of the Start list in the background. |
| `fly/calendar.rs` | the month grid and reminders. |
| `fly/draw.rs` | drawing the flyouts. |
| `fly/menus.rs` | context menus and the output device list. |
| `fly/radio.rs` | Wi-Fi networks, the radio and brightness. |
| `fly/radio/saved.rs` | the networks that can be named when Windows' location switch is off: the current and the saved ones |
| `fly/start.rs` | Start: the app list, groups, search scoring and pins. |
| `fly/start_pins_ui.rs` | Start pinned-page layout, drag-and-drop, open group overlay, and inline group rename. |
| `fly/tiles.rs` | the quick settings tiles, sliders and the media card. |
| `fullscreen.rs` | getting out of the way of full screen windows. |
| `gesture.rs` | three-finger touchpad swipes: which gesture a stream of contacts is, and whether Windows' setting leaves it to the bar (pure, tested). |
| `geometry.rs` | where the bar and its parts go: sides, floating mode, DPI scaling and widths. |
| `grouping.rs` | Which taskbar buttons windows share. One button per app, but a generic host process (Store apps in Application |
| `daily.rs` | Bing's picture of the day as the wallpaper, off by default; the wallpaper from before is kept and put back |
| `grow.rs` | the macOS style's icons growing under the pointer: a clear click-through window owned by the dock, only while the pointer is on it |
| `hist.rs` | Win+V without Explorer (#171): the bar listens to the clipboard and keeps the last texts copied; Win+V lists t |
| `icon_contrast.rs` | readable variants of tray and app icons |
| `island.rs` | the Dynamic Island, a pill (or a notch hanging from the top edge) in the middle of the top of the primary scre |
| `island/pages.rs` | the open island's other pages and the strip that switches them; typing in it |
| `island/todo.rs` | the tasks (`%APPDATA%\YRust\todo.txt`); one with a time is a reminder too |
| `island/files.rs` | the file shelf (`%APPDATA%\YRust\shelf.txt`): dropped with WM_DROPFILES (the bar is elevated, OLE drops do not reach it), carried out with OLE |
| `island/weather.rs`, `lyrics.rs` | Open-Meteo for a typed place; LRCLIB's timed lyrics (setting, off) |
| `island/screentime.rs` | seconds in front per app and day (`%APPDATA%\YRust\screentime.txt`), only once switched on |
| `island/privacy.rs` | which app uses the camera or the microphone, from Windows' ConsentStore key |
| `net.rs`, `json.rs` | https requests through Windows' curl.exe, on a worker thread; a small JSON reader |
| `lang.rs` | the keyboard layout button |
| `launch.rs` | starting our other programs and media keys. |
| `link.rs` | Which network icon the bar shows: the connection in use, not just any adapter that happens to be connected. Pu |
| `notif.rs` | The notifications under the calendar (#126): Windows keeps them, UserNotificationListener reads and dismisses |
| `options.rs` | the settings files and use counters. |
| `paint.rs` | drawing the bar. |
| `pinmatch.rs` | Which pin a window belongs to: the rule that puts a window on a pinned button, kept apart from the Win32 code |
| `pins.rs` | pinned apps: load, pin, unpin, drop a file on the bar. |
| `placement.rs` | the work area and how windows fit around the bar. |
| `popups.rs` | the small flyout popup and the hover tooltips. |
| `power.rs` | the power button, its menus and the keys in front of the pins. |
| `preview_material.rs` | Per-pixel background for the two window preview popups. A normal DWM window, rather than a layered window, kee |
| `quick.rs` | the quick settings states and switches |
| `rec.rs` | screen recording: the session, its frame and the small window with the time and Stop. Recording tests need an unlocked desktop: `cargo test -p topbar --bin topbar recording_ -- --ignored --test-threads 1` |
| `rec/gpu.rs` | the pictures through Desktop Duplication, all on the graphics card (a 4K screen is too slow through GDI, the fallback in `rec.rs`) |
| `rec/mp4.rs` | the MP4 file through Media Foundation (its DLLs are loaded by hand: "N" editions have none) |
| `rec/plan.rs` | sizes, bit rate, clock, filling silence, where the small window goes (pure, tested) |
| `rec/sound.rs` | what the computer plays (WASAPI loopback) |
| `rem.rs` | Reminders of the calendar flyout: added for a day with "HH:MM text", kept in `%APPDATA%\topbar-reminders.txt` |
| `run.rs` | the keyboard hook and the Win-key shortcuts |
| `second.rs` | a bar on every other monitor (#124), like Windows 11's: Start, the same pins and windows, the clock, and the t |
| `settings.rs` | the bar's settings window (the gear, "Bar settings" in the bar's right-click menu): sections on the left, the |
| `shot.rs` | PrtSc screenshots without Explorer |
| `slider.rs` | The quick-panel sliders' arithmetic, on its own so the rules can be tested without Windows. / The brightness a |
| `snap.rs` | snapping, sticking and tiling windows. |
| `snip.rs` | which capture hotkey the bar takes for itself |
| `start_pins.rs` | Start menu Pinned Start Apps and Pinned Groups: pure data model, persistence, and drop-zone math (tested on the host). |
| `status.rs` | volume, battery, network and other status readings |
| `switcher.rs` | the Alt+Tab grid. |
| `profiles.rs` | the profiles of Brave, Edge and other Chromium browsers for the right click menu of their button. |
| `taskbar.rs` | hiding the stock Windows taskbar and bringing it back. |
| `thumbs.rs` | window cards with live DWM previews: the Alt+Tab grid and the previews above an app button (#92), and the whole window behind them while the pointer rests on one. |
| `touchpad.rs` | the precision touchpad's contacts through Raw Input, put together into frames for `gesture.rs`; acts on a recognized swipe. |
| `tray.rs` | the tray host and its icons |
| `tray/drawn.rs` | what the bars draw of the tray (only that repaints them), and the end of an icon |
| `tray_icon.rs` | The rule for a tray icon update (NIF_ICON), kept free of Windows types so it can be tested on any host. |
| `shared.rs` | shared helpers. Start threads with its `spawn` / `spawn_one`: `std::thread::spawn` ends the bar when Windows is out of memory. |
| `surface.rs` | the picture and fonts an open flyout keeps between its frames. |
| `widgets/net.rs` | the network speed: adapter counters read on a worker. |
| `widgets.rs` | the built-in processor, memory, graphics and network widgets (#205) |
| `tools.rs` | always on top, paste as plain text, keep awake, scratchpad, next window of the same program, Win + drag, low-memory warning |
| `when.rs` | "call mum friday 6pm" into words and a time (pure, tested; from PixelPerch: `NOTICES.md`) |
| `island/desk.rs` | the widgets on the desktop: layered windows kept right above the window with the desktop's icons (`misplaced`, `lift`), drawn only when what they show changes; places in `%APPDATA%\YRust\widgets.txt` |
| `island/desk/spots.rs`, `more.rs` | where a widget goes: its place belongs to a screen's device path, so it comes back when the screen does (pure, tested); the player, batteries, drives, world clocks, photos |
| `feeds.rs`, `ics.rs` | calendars by their secret iCal address (Bar settings > Clock), under the month; `ics.rs` reads the format (pure, tested; from PixelPerch). The address is a key: never log or show it, it is stored sealed (DPAPI) |
| `pin_groups.rs` | groups on the bar: a folder of shortcuts in `%APPDATA%\YRust\Groups`, pinned; click = menu, drop = add, right click on an app = move to a group |
| `wmi.rs` | WMI over COM: what used to be a PowerShell `Get-CimInstance` (~0.5 s and a new process per call). / Connects t |
| `workarea.rs` | The strip the bar reserves on a monitor: pure geometry, kept apart from the Win32 code so it also compiles and |
