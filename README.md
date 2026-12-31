<p align="center"><img src="assets/logo.svg" alt="YRust" width="120"></p>

<h1 align="center">YRust</h1>

<p align="center"><b>A lighter, faster Windows, with its own feel.</b><br>The taskbar, File Explorer, file search, Task Manager and Settings as small native programs written in Rust.</p>

<p align="center">
  <a href="https://github.com/yogeshhtr/YRust/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/yogeshhtr/YRust/build.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=build" alt="Build"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge" alt="Windows 10 | 11">
  <img src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-555?style=for-the-badge" alt="License">
</p>

YRust is made by [Yogesh SN](https://yogeshsn.com.np). It is a fork of [WinRust](https://github.com/HuhDept/WinRust), which wrote most of what is here. See [Credits](#credits).

**Found a bug?** Email [yogeshsn1012@gmail.com](mailto:yogeshsn1012@gmail.com?subject=%5BYRust%5D%20Problem) with your Windows version and what you did, or search for `report` in YRust.

> [!WARNING]
> **YRust is in development and has no release yet.** It replaces parts of Windows: it can turn off Windows Search, hide the taskbar and take over from Explorer. The exe is not code-signed, so SmartScreen will warn you. Create a restore point, and try it on a spare PC or a virtual machine first. Do not install it next to WinRust: both replace the same parts of Windows.

## What YRust adds

| Feature | What it does | Where |
|---|---|---|
| **Quick look** | Press Space on a file to see it without opening its program: pictures, a video's frame, text and code, the text of PDF and Office files, what is in a ZIP or a folder. The arrow keys go on to the next file. It keeps nothing in memory once closed. | YRust Explorer |
| **Memory saver** | Programs you have not used for 5 minutes give up their memory first when RAM runs short, so the one in use stays quick | Bar settings → Tools |
| **Low-memory warning** | Says when memory runs low and which program uses the most | Bar settings → Tools |
| **YRust window for uploads** | Browsers, other apps and YRust's own programs pick files in a YRust window, several at once. Off by default: they use the Windows file window | YRust Settings → Default apps |
| **Switch user** | A button in place of Hibernate on the bar and in Start, and an item in Win+X, that opens the sign-in screen on the next account while your programs keep running. Shows when the PC has another account | Bar settings → Buttons on the bar |
| **Island** | A pill at the top of the screen (bar settings → Dynamic Island): music, clock, timer, a to-do list ("pay rent friday 6pm" also reminds you), notes, a shelf that holds files while you go to another folder, the weather for a town you type, how long you use each app (counted on this PC only, once you start it), the lyrics of the song that plays (off until switched on) and a sign when an app uses the camera or microphone |
| **Nepali date** | The Bikram Sambat date under the time and in the calendar, in English letters or Nepali script. Works offline; dates after 2083 BS are estimates | Bar settings → Clock |
| **Desktop widgets** | Clock (with the Nepali date), month, what is coming up, weather, to-do, notes, the PC's load, now playing, batteries, drives, world clocks, photos and screen time, on the desktop under your windows. Each keeps to its own screen and can be locked in place. Drag to move, right-click to hide | Bar settings → Desktop widgets |
| **Your calendars** | Google, Outlook and other calendars by their secret iCal link: events under the month, and the island tells you ten minutes before one. The link stays on this PC, locked to your Windows account | Bar settings → Clock |
| **Groups on the bar** | Several pinned apps behind one button. Right-click a pinned app → Move to a group; drop more apps on the button; the × in its menu puts one back on the bar | |
| **Rename many files** | Select several files and press F2: replace a piece of text in all the names, or give them one name with numbers. Ctrl+Z undoes it | YRust Explorer |
| **Other programs in the right-click menu** | "Open Git Bash here", "Play with VLC" and the like are in YRust's own menu. The few entries that need the program's DLL are in Windows' menu: Shift + right-click | YRust Explorer |
| **Resize pictures** | Right-click pictures → Resize pictures. Makes smaller copies, the originals stay | YRust Explorer |
| **Convert to…** | Right-click pictures, sound or films → Convert to… Makes new files beside the originals: JPG, PNG, TIFF, BMP, MP3, M4A, FLAC, WAV, MP4, a smaller MP4 | YRust Explorer |
| **App remover** | Press Win+J (or Win+X → Remove preinstalled apps) for the apps that came with Windows or the PC. Pick the ones to remove, for you or for every user; the Microsoft Store has them if you want one back. "Ads, tracking and AI" in the same place stops the suggestions, the data sent to Microsoft and Copilot, Recall and the like: one switch each, and "Put everything back" undoes them | Settings → Apps |
| **Free wallpapers** | Right-click the desktop → Change wallpaper…, or Settings → Personalization → Browse free wallpapers. 114 pictures from open-source projects with their authors; a click downloads that one and sets it, for your account only | Settings |
| **Picture of the day** | Bar settings → Tools. Bing's daily picture as the wallpaper; your own comes back when you switch it off | Bar |
| **What is using this?** | Right-click a file or folder to see which programs hold it, and go to them or close them | YRust Explorer |
| **Drag windows from anywhere** | Hold Win and drag to move a window, with the right button to size it | Bar settings → Tools |
| **Find the pointer** | Pressing Ctrl shows where the pointer is (a setting of Windows itself) | Bar settings → Tools |
| **Next window of the same program** | Alt+` | |
| **Keep on top** | Win+Ctrl+T keeps a window above the others | |
| **Scratchpad window** | Win+Ctrl+J puts a window away, the same keys bring it back | |
| **Paste as plain text** | Win+Ctrl+Alt+V. Only the text stays on the clipboard | |
| **Keep awake** | The PC, or the PC and its screen, does not sleep | Bar settings → Tools |

Except for quick look and the shortcuts, all of these are off until you turn them on. The shortcuts can be changed in YRust Shortcuts. If Microsoft PowerToys is installed too, some of its shortcuts may clash.

**The Mac theme** (Bar settings → Theme → Mac): one slim dock in the middle of the bottom edge, app icons that grow under the pointer, a grid of favourites in Start. Its own settings stand under the themes while it is on. It is new and marked BETA.

**What YRust leaves out** to stay small: the mod store with its script engine, the 3D glass engine of the Oxid style (its dock is here as the **Mac** theme), and every language but English. The programs inside the installer are compressed.

## See it

These pictures are from WinRust, before the fork: names and details differ a little.

<p align="center"><img src="docs/screenshots/taskbar.webp" alt="The desktop with a dark bar, app icons, CPU and memory widgets" width="100%"></p>
<p align="center"><img src="docs/screenshots/explorer.webp" alt="The file manager with tabs, Quick Access and drives" width="100%"></p>
<p align="center"><img src="docs/screenshots/task-manager.webp" alt="The Task Manager's Performance page" width="100%"></p>

## Install

1. Open the [build page](https://github.com/yogeshhtr/YRust/actions/workflows/build.yml?query=branch%3Amain+is%3Asuccess), pick the newest build with a green tick and download **YRust** under **Artifacts** (**YRust-arm64** for ARM PCs). You need to be signed in to GitHub.
2. Unpack the ZIP and run `YRust.exe` as administrator.
3. Pick **Recommended** and press **Install**: disk analysis, the photo viewer and Settings, which replace nothing in Windows. **Choose yourself** has the rest.

To try the bar first, choose **Try for 15 minutes without installing**: it runs from a temporary folder, then the Windows taskbar comes back.

Some antivirus programs may flag `YRust.exe`: it is not signed, unpacks programs from inside itself and starts them at sign-in, as a shell replacement has to. All the source is here, and every push is built in the open.

## Remove

- **Remove YRust** on the installer's first page undoes everything: Windows Search, the taskbar, Explorer and the services come back.
- Without the installer (for example, antivirus deleted it): **Settings → Apps → Installed apps → YRust → Uninstall** does the same as Remove YRust.
- One plugin at a time: `plugin-launcher uninstall <plugin>` (see [Command line](#command-line)).
- **If the screen is left without a taskbar or desktop:** press Ctrl+Alt+Del → Task Manager → Run new task → `explorer.exe`, then run the installer and press Remove YRust.

On uninstall, `rust-explorer` restores the service startup values and the svchost grouping threshold saved before installation. Services whose startup settings were changed also return to the running or stopped state recorded before the change. Older installs can only restore the values they saved.

## What gets installed

<details>
<summary><b>Show all components and what they change in Windows</b></summary>

| Plugin | What you get | What it changes in Windows |
|---|---|---|
| **rust-search** | File search over all NTFS drives, Alt+Space. Win+S and Win+Q open the search too. Instant rows above the files: a calculator (`2+2*2`, Enter copies), Windows tools and settings by name, `kill <name>` ends a program, `yt cats` searches YouTube in your browser (also `gh`, `wiki`, `maps` and `web`). When nothing is found it offers a web search; nothing is sent until you pick it. To keep folders out of the results, list them in `%APPDATA%\YRust\search-exclude.txt`, one per line: `D:\Builds` (that folder and everything in it), `W:` (the whole drive) or `node_modules` (files or folders with that name anywhere); the next search uses the file. To stop indexing a drive, disable its `rs-search-<letter>` task in Task Scheduler (admin): reinstalling and updating keep it disabled. Search inside files with `text:phrase *.rs C:\folder` (extensions and folder are optional; default: your user profile): reads plain text, PDF and Office documents, recently changed files first. There is no background indexing: the first search reads the files and can take minutes (antivirus scans each one as it is opened), later ones take seconds. What it learned is kept in `%LOCALAPPDATA%\rs-search\content.bin` (a few hundred MB for hundreds of thousands of files). | Disables the Windows Search service, blocks SearchHost.exe, hides the taskbar search box |
| **rtaskmgr-win32** | Task Manager (Ctrl+Shift+Esc opens it) | `taskmgr.exe` is redirected to it (the system file is untouched). Also installs the **rs-du** disk cleaner. The **Speed** page has opt-in, reversible switches: Game / Work profiles (stop background services, close launchers or sync apps, start them again; while Game is on, background programs that keep a CPU core busy get efficiency mode), clear the memory standby cache (now, or automatically while topbar runs), block the Windows Start menu, widgets and Phone Link processes, one weekly `winget upgrade` instead of third-party updaters, Defender exclusions for build caches and game libraries, faster NTFS (no last-access times, no 8.3 names), an ad-blocking hosts file, less background work (Store apps kept out of the background, no peer-to-peer update sharing, no startup delay), and turning off virtualization-based security / memory integrity (faster games, weaker kernel protection; asks first), and **Lean Brave browser** (see Browser below). **Startup** also lists logon/boot tasks and third-party auto-start services, with how much each slowed the last boots (Windows' own boot log). **What's slow** shows driver time (DPC/interrupts), hung windows, slow disk and boot times. Uninstall turns all of it back |
| **topbar** | A Windows 11-style bar: windows, clock, volume, menus. Pop-up notifications without Explorer; Search, Task View and the gear can be hidden; a wide search field, text size and a touch keyboard button. New options: the app row centered; each bar showing only its monitor's windows; previews on click for several windows; PrtSc capturing a region; no Alt+Tab hover. A click on a notification shows its full text, and the network list has a VPN button. Since v0.8.7: snap preview while dragging, Win+arrows without Explorer, virtual desktops from the Task View button, apps' jump lists, files dropped on an app's button open in it, VPN tile and volume mixer in quick settings, a calendar under the island's date, a question before lock, sleep or shut down, optional Recycle Bin button and GPU widget, tray icon size and icon spacing. Win+Shift+S opens a toolbar: take an area, a window or the full screen, as a screenshot or a video; Win+Shift+R starts and ends a recording (MP4 with the computer's sound, in `Videos\Screen Recordings`). | Hides the stock taskbar. Also installs **reshell** (hotkeys: Win+Ctrl+1/2/3 and Win+\` switch desktops (Win+1..9 open the bar's app buttons), Win+D shows the desktop, Win+I opens Settings, Win+E the file manager; brings the taskbar back if the bar dies), **rs-du**, and a block in your PowerShell profile (`zoxide`, `grep`=rg, `ll`=eza, `cat`=bat; does nothing if they are missing). The gear (or **Bar settings** in the bar's right-click menu) opens a settings window with sections on the left: Theme and colors (the style, any colour of the bar and the YRust windows, the bar's opacity), Saved looks (save your own looks and switch between them), Position and size (bottom / top / left / right edge, auto-hide, bar, icon and text size), Buttons on the bar (centered or at the left end like Windows 10, Start in the far left corner, which buttons show), Windows and notifications (snapping, tiling, a bar on every monitor, Alt+Tab), Clock (the Nepali date and the seconds), Tools (keep the PC awake; Win+Ctrl+T keeps a window on top, Win+Ctrl+Alt+V pastes as plain text) and Reset; changes apply at once, the keyboard works too (arrows, Enter, Tab, Esc). App buttons are reordered by dragging. Also: Start groups apps by their Start menu folder (pinned apps stay on top, the rest stay listed); with the wide search field on, you type right in it and the results open over it; built-in CPU and memory widgets; each extra monitor's bar can show its own tray icons; a middle click while dragging a window sends it to the next monitor. |
| **rust-explorer** | A file manager with tabs, and the desktop. Recycle Bin, WSL and OneDrive in the left pane; Open in Terminal / VS Code; optionally all folders in one window; files copy to and from phones. F11 full screen, Ctrl+Y redo, deleting to the Recycle Bin in the background, `\\server` share lists, pinning network folders, saving and restoring desktop icon layouts. | Folders and drives open in it; **Explorer stops being the shell** (comes back by itself if topbar fails). On fresh installs, adjusts the startup settings of InventorySvc and DoSvc, and the svchost grouping threshold, when their values can be backed up. Its own copier (several files at once on SSDs, unbuffered for big files, progress in the status line) and right-click **Compress to ZIP** (all cores) / **Extract here** (ZIP and 7z), our own ZIP engine; a `.zip` opens like a folder (browse, copy out, open files from it). "Show in folder" from other programs selects the file (for the common folders: Downloads, Documents, Desktop, Pictures, Music, Videos and pinned ones, also when no window is open); the mouse back / forward buttons work; right click the desktop to hide or scale its icons and text, or for Display settings and Personalize; the desktop and folder menus also open cmd or PowerShell as administrator in that folder; phones and cameras show up under Portable devices (browse, open files). Requires topbar |
| **rust-explorer-app** | Only the rust-explorer file manager, next to the regular Windows taskbar ("YRust Explorer" in Start); topbar is not needed. In **Choose yourself**, under Apps that change nothing in Windows | Nothing, apart from the file and a shortcut |
| **wiztree** | A disk-usage map ("YRust Disk" in Start) | Nothing, apart from the file and a shortcut |
| **photoview** | A fast photo viewer | Adds it to "Open with" (it does not become the default) |
| **wintools** | Own Notepad (Markdown is styled as you type, Ctrl+M switches it; Nepali typing from Roman letters, `ma office janchu` → `म office जान्छु`, F9 switches it, all offline), Calculator (after Yogi Calc: scientific keys, integrals, equations, 17 kinds of units with the Nepali ones), Registry Editor, Event Viewer, Device Manager, Disk Management, media player and notification popups. Disk Management formats, resizes, creates and deletes only non-system volumes; notifications show only its own | Follow the chosen YRust style. Replaces Notepad, Calculator, regedit, Event Viewer, Device Manager, Disk Management and Windows Media Player through IFEO; uninstall brings them back |
| **rust-settings** | Settings in Rust: display (resolution, refresh rate), sound (volume), power plan and drive space, per-app volume and device choice, night light, display arrangement by dragging, network adapters, Wi-Fi on every adapter (password or 802.1X), VPN and proxy, mobile hotspot (name, password), Bluetooth, apps, Windows Update, disk cleanup, theme, shortcuts overview, about. The **Right-click menu** page turns off what programs add to that menu (reversible, takes effect after the file manager restarts). Bluetooth file transfer, data received and sent per adapter, and programs with size and install date. **Apps → Preinstalled apps** lists what came with Windows or the computer (Clipchamp, News, Solitaire, trial games, makers' tools…) with what each is for: pick some and remove them for yourself, or for every user after one Windows prompt; parts Windows needs are never listed, and every removed app keeps a link to get it back from the Microsoft Store. The **Security** page shows the antivirus and firewall state, runs a quick, full or folder scan, updates virus definitions, lists recent detections and the state of SmartScreen, memory integrity, Secure Boot and the TPM; turning protection off opens Windows' own window. **Live wallpapers:** the Personalization page lists your Wallpaper Engine video subscriptions and plays one behind the desktop icons (per display, with volume, speed, fill or fit, pause in games and fullscreen); scenes and web wallpapers are not played. Your own videos too (**Add a video…**). | Nothing, apart from the file and a shortcut. Win+I and the bar menus open this window instead of Windows Settings (only a few rare pages still open the system ones) |
| **rust-shortcuts** | Shortcut settings (`YRust Shortcuts` in the Start menu): view and customize global and in-window shortcuts for the 6 YRust tools in the registry (`rust-search`, `topbar`, `rust-explorer`, `rtaskmgr-win32`, `photoview`, `wiztree`), with key recording, conflict checks, live reload, and reset to defaults. Intentionally excluded from `%APPDATA%\YRust\shortcuts.txt`: standard Windows/dialog/OS shell keys (`Ctrl+C`/`X`/`V`/`A`, `Esc`, `Shift+Delete`, `Alt+Tab`, `Win+1..9`, etc.), `wintools`, `rust-settings`, and `rust-search` mod hotkeys. | Nothing, apart from the file, a shortcut, and `%APPDATA%\YRust\shortcuts.txt`. |
| **debloat** | Off: telemetry, diagnostics, Copilot, Recall, Start ads, Edge in the background | Services and registry policies; old values are saved and restored on uninstall. **Command line only:** `install debloat --yes` |
| **purge** | Removes the bundled junk like Tiny11 does: Clipchamp, News, Weather, Xbox overlays, Teams, Cortana, Widgets, Skype and more, plus telemetry tasks | **IRREVERSIBLE, no undo.** Apps are removed for all users and from the image; the Store, Settings, Start and runtimes stay. To pick apps one by one, with a way back, use **Settings → Apps → Preinstalled apps** instead. Run `purge.exe` first: it only lists. **Command line only:** `install purge --yes` (OneDrive and Edge: `purge.exe --apply --onedrive --edge`) |

On the YRust desktop, right-click empty space and enable **Use YRust theme for icon menus** to match the top level of icon context menus to the active look. This is off by default and takes effect the next time you open a menu. Shell commands and extension submenus keep their native behavior; extensions that draw their own items still draw them.

Every change is reversible: uninstall puts back the values that were there before.

</details>

## Styles

The gear at the left end of the bar opens **Bar settings**; a style picked on its **Theme** page applies at once to the bar, the file manager (rust-explorer) and the search window (Alt+Space):

| Style | Look |
|---|---|
| **Normal** | Windows 11 blue, the bar at the bottom |
| **Terminal** | Green on black, Consolas, square corners |
| **Floating dock** | A pill-shaped bar in the middle; maximized windows get the whole screen, the dock slides away over them and comes back at the bottom edge |
| **Tiling** | A thin bar at the top, amber accent, rounded like Normal; "Tile the windows" puts the open windows side by side |
| **White road** | Light ivory with gold: faint low-poly triangles, some traced in gold, behind the bar, its panels and rust-settings |
| **Ruby** | Deep garnet with a bright ruby accent: a smooth top-to-bottom gradient with a soft gloss, behind the bar and its panels |
| **Windows 98** (BETA) | Classic grey with a navy accent, square corners, Tahoma. Colours, corners and font only: no 3D bevels yet |
| **Windows 7** (BETA) | Aero-like glass blue with white text |

<details>
<summary><b>Saved looks, theme files, and preview transparency</b></summary>

The settings window also sets the bar position (bottom, top, left or right: a side bar shows icons only and the panels open next to it), icon size, and auto-hide. Win+Alt+T tiles the open windows.

To change looks with Windows, open **Saved looks → Follow Windows** and choose a saved look for both **Light** and **Dark**. YRust uses the Windows **app** mode, including when Windows uses different app and system modes. **Use the fixed look** restores your previous manual settings. Picking a theme or applying a look directly also exits automatic switching.

The optional `%APPDATA%\YRust\Look\windows-looks.txt` contains `light=<saved look name>` and `dark=<saved look name>`, one per line. An incomplete pair or a deleted look leaves the fixed appearance in use. Switching Windows modes does not write the saved looks or the manual appearance files.

The choice is stored in `%APPDATA%\YRust\Look\style.txt`.

For a teal floating dock, append the two lines from [Mist Teal](assets/themes/mist-teal.txt) to `%APPDATA%\YRust\Look\themes.txt` (a UTF-8 text file). Open **Bar settings → Saved looks** and pick **Mist Teal Light** or **Mist Teal Dark**.

Turn on **Transparent preview background** in the bar settings (transparency section) to make the edges of Alt+Tab and taskbar window previews translucent. Window cards, titles and live thumbnails stay solid. This option is off by default and independent of **Bar opacity**.

</details>

## Browser

YRust does not ship a browser of its own. It works with [Brave](https://brave.com): open source, built on Chromium, with an ad and tracker blocker (written in Rust), Chrome extensions and profiles.

- **Task Manager → Speed → Lean Brave browser** turns off Brave Rewards, the crypto wallet, Leo AI, on-device AI and its downloads, news, Talk, the VPN button, Speedreader, Playlist, email aliases, Wayback Machine offers, promotions and usage statistics, stops Brave from running after it is closed, pauses inactive background tabs (not those playing sound or in a call), and makes unused tabs give their memory back sooner (they reload when you open them). It uses Brave's own [policies](https://support.brave.app/hc/en-us/articles/360039248271-Group-Policy), so the browser itself is not changed, and turning the switch off puts the old values back. Restart Brave after switching. If you use the wallet, rewards or email aliases, leave it off.
- **Profiles**: with two or more profiles in Brave, Edge, Chrome or Vivaldi, a right click on its taskbar button lists them; a click opens that profile.

## Speed and memory

Measured by the WinRust project on its own PC, before the fork. YRust has not been measured yet.

| What | Windows | WinRust |
|---|---:|---:|
| File search over all of C: (`dir /s` vs the search index) | 8,340 ms | 45 ms |
| Open a folder window | 420 ms | 60 ms |
| Shell memory (four shell processes vs explorer.exe) | 366 MB | 46 MB |
| Pack 5,000 files into a ZIP | 48.4 s | 0.75 s |

<details>
<summary><b>All benchmark rows, caveats, and background load</b></summary>

| What | Windows | WinRust | Difference |
|---|---|---|---|
| File search (rust-search over all of C: vs `dir /s` over one folder) | 8,340 ms | 45 ms | **185×** · 99.5% faster |
| Same vs `Get-ChildItem -Recurse` | 16,200 – 28,600 ms | 45 ms | **360–636×** · 99.7–99.8% faster |
| Open a folder window (rust-explorer, median of 5 runs) | 420 ms | 60 ms | **7×** · 86% faster |
| Shell memory (topbar + rust-explorer + rs-shell + reshell vs explorer.exe) | 366 MB | 46 MB | **8×** · 87% less |
| Same, plus the search index (53 MB) | 366 MB | 99 MB | **3.7×** · 73% less |
| File manager binary size (now with ZIP and 7z inside) | 3,280 KB | 1,284 KB | **2.6×** · 61% smaller |
| Task manager binary size | 5,791 KB | 1,186 KB | **4.9×** · 80% smaller |
| Idle CPU of the bar (topbar after optimization, % of one core) | 0.00–0.10% (explorer) | 0.05–0.10% | on par with Explorer |
| Copy 5,000 small files, ~160 MB (rust-explorer: IFileOperation, Explorer's engine, vs its own copier) | 16.3 s | 2.3 s | **7×** · 86% faster |
| Copy one 1 GB file (same) | 0.58 s | 0.60 s | equal |
| Pack the same 5,000 files into ZIP (`Compress-Archive` vs rust-explorer's Compress to ZIP) | 48.4 s | 0.75 s | **64×** · 98% faster |

In short: **61–99% faster or smaller in the size/speed tests, equal on idle CPU and on copying one big file.** Caveats: rs searches a ready-made MFT index (it pays 53 MB of memory for that), while `dir` and PowerShell walk the disk from scratch; explorer.exe was still running with its windows during the test, so the memory gain is slightly overstated; Windows Search and the stock Task Manager were not compared. The copy and ZIP runs (`cargo test -p rust-explorer --release bench -- --ignored`) were single runs on data that was just written, so both sides read from the memory cache; our ZIP was slightly bigger (0.9 MB vs 0.7 MB) because each file is compressed on its own core.

### Background load

The programs that stay running, before and after the event-driven rework of v0.5.7, on the same machine: CPU time used over 60 s of an idle desktop (the process's `TotalProcessorTime`), private memory and open handles. "Before" is the build that was installed just before the rework.

| Program | Idle CPU before | Idle CPU after | Private memory before | after | Handles before | after |
|---|---|---|---|---|---|---|
| topbar | 6.3 ms/s (0.63% of a core) | 0.5 ms/s (0.05%) | 9.2 MB | 7.7 MB | 459 | 426 |
| rs-launcher (Alt+Space, hidden) | 6.3 ms/s (0.63%) | 0 | 12.7 MB | 1.4 MB | 800 | 110 |
| rs-shell | 2.1 ms/s (0.21%) | 0 | 1.2 MB | 1.3 MB | 95 | 102 |
| rs (search index service) | 0 | 0.26 ms/s | 59.6 MB | 56.7 MB | 70 | 70 |

What changed: the bar follows window events instead of listing every window twice a second, and draws its background once instead of on every frame; rs-launcher no longer refreshes the whole process list every 2 s; rs-shell stopped starting reg.exe and taking process snapshots. The idle-CPU row of the table above was measured another way, before this work.

</details>

## For developers

### How the pieces fit

```mermaid
flowchart LR
  installer["YRust.exe<br/>plugin-launcher"]

  subgraph shell["Shell"]
    topbar["topbar"]
    reshell["ReShell"]
    explorer["rust-explorer"]
    rsshell["rs-shell"]
    search["rust-search"]
    launcher["rs-launcher"]
  end

  subgraph tools["Apps and tools"]
    taskmgr["rtaskmgr-win32"]
    rsdu["rs-du"]
    wintools["wintools"]
    settings["rust-settings"]
    shortcuts["rust-shortcuts"]
  end

  installer --> topbar
  installer --> explorer
  installer --> search
  installer --> taskmgr
  installer --> wintools
  installer --> settings
  installer --> shortcuts

  topbar --> reshell
  topbar --> rsdu
  explorer --> rsshell
  search --> launcher
  taskmgr --> rsdu
```

Every component is embedded in the one installer and installed in dependency order. Each plugin saves the Windows values it changes, so uninstall can put them back.

### Layout

```
src/            the installer (plugin-launcher.exe)
  main.rs         the plugin table PLUGINS: name, texts, install/uninstall pair, icon
  install/        what each plugin changes and how it is undone (one file per plugin)
  cli.rs, ui.rs   the command line and the window; both call the same install functions
common/         yrust-common: texts (t!/tf!), UI styles and palettes, reg.exe output parser, NTFS MFT reader
plugins/        sources of every plugin, each its own crate
ReShell/        reshell (desktop hotkeys, topbar safety net), ships with topbar
payload.txt     the exes embedded into the installer, and where the build puts them
payload/        those exes once built (not in git)
scripts/        build, update, release
```
Everything is one cargo workspace (one `Cargo.lock`, every exe in `target\release`). `plugins/rust-search` builds separately because it needs `panic = "unwind"` (see `Cargo.toml`).

### Build

Needs Windows x64, Rust stable (1.88+) with the MSVC toolchain.
```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
```
Result: `target\release\YRust.exe`, with every plugin inside. Close a running installer first. Tests: `cargo test --workspace` (and `cargo test` in `plugins\rust-search`). CI runs the same on every push (`.github/workflows/build.yml`).

| Script | What it does |
|---|---|
| `build-all.ps1` | everything: plugins → `payload\` → installer |
| `build-plugins.ps1` | plugins only → `payload\` (no installer rebuild) |
| `update-plugin.ps1 <plugin>` | rebuild and reinstall one installed plugin without rebuilding the installer (asks for admin via UAC) |
| `user-mode.ps1`, `dev-update.ps1` | developer mode: run topbar, rust-explorer, rs-shell and reshell from `%LOCALAPPDATA%` on top of Explorer, swap them without admin |
| `check.ps1` | clippy and tests of all three projects; notes for coding agents are in [AGENTS.md](AGENTS.md) |
| `bench.ps1` | the search and Task Manager benchmark |
| `publish.ps1`, `release.ps1` | commit and push; GitHub release with `YRust.exe` |

### Command line

From a terminal **with administrator rights**:
```
plugin-launcher list
plugin-launcher install <plugin>... --yes (one or more names, or `all` for the default components; without --yes it only prints warnings)
plugin-launcher install <plugin>...|all --dry-run --json
plugin-launcher update <plugin>|all        (reinstall from payload\ in a cargo target\release build)
plugin-launcher uninstall <plugin>
plugin-launcher rollback --yes           (remove everything)
plugin-launcher try [minutes]            (the bar for 15 min from a temporary folder, then everything as it was)
plugin-launcher autoupdate               (one update check now: what the YRust-update task runs)
```

Before installing, run `plugin-launcher install rust-explorer topbar --dry-run --json`. It prints one JSON object to stdout with a `components` array. Each entry has a one-based `order`, a `name` and a `warning`. For example, `topbar` is listed before `rust-explorer` even if you name it second. This is the order in which `install` considers the selected components. An actual install skips components that are already installed. The preview leaves settings and files alone, including the installer language. Use both flags without `--yes` or `--lang`.

To include `rust-explorer` in a fresh bulk install, run `plugin-launcher install all rust-explorer --yes`. If `topbar` is already installed, you can install `rust-explorer` on its own.
Several plugins in one command are installed in the table's order (topbar before rust-explorer); one that fails does not stop the rest. Exit codes: 0 success, 1 error (at least one plugin failed), 2 bad arguments or no `--yes`. With no arguments the window opens. Install log: `%ProgramData%\plugin-launcher\install.log`.

### Native desktop compatibility

For wallpaper engines and desktop organisers that need Windows Explorer's desktop,
the overlay supports an opt-in [native desktop mode](docs/native-desktop.md).
It keeps the YRust taskbar and tools while Windows owns desktop icons and menus.

### Adding a plugin

1. A crate in `plugins/<name>`, added to `members` in the root `Cargo.toml`.
2. A line in `payload.txt`.
3. `src/install/<name>.rs` with an install/uninstall pair (and a `mod` line in `src/install/mod.rs`). Save the original values before changing anything, so uninstall can put them back.
4. An entry in `PLUGINS` (`src/main.rs`). The window, its height and the command line pick it up on their own.

## Apps from the store

The app window still lists projects approved by WinRust, from its index. How it works: [docs/store.md](docs/store.md).

## Credits

- **YRust** is made by [Yogesh SN](https://yogeshsn.com.np).
- [WinRust](https://github.com/HuhDept/WinRust) and [its contributors](CONTRIBUTORS.md), who made the programs YRust is built on.
- [Claude](https://claude.com) by Anthropic, which wrote YRust's changes to WinRust with Yogesh SN.
- The Nepali calendar follows [yogeshsn.com.np/patro](https://yogeshsn.com.np/patro/).
- Nepali typing in Notepad uses the reading rules and word lists of [NepType](https://github.com/anuphunt/nep-type) by Anup Dhakal and contributors (MIT), with word counts from Nepali Wikipedia (CC BY-SA 4.0) and English words from SCOWL: [licences](plugins/wintools/data/NOTICES.md).
- The island's to-do, notes and file shelf, Convert to… and the picture of the day follow [PixelPerch](https://github.com/Rover1218/PixelPerch) by Rover1218 (MIT); reading "call mum friday 6pm" is its code: [licence](plugins/topbar/NOTICES.md).
- The app remover (Win+J) and its "Ads, tracking and AI" switches follow [Win11Debloat](https://github.com/Raphire/Win11Debloat) by Raphire and contributors (MIT): which preinstalled apps are safe to remove, and which settings switch off what. [Licence](plugins/rust-settings/data/NOTICES.md).
- The free wallpapers in Settings come from the open collections of Budgie, Pop!_OS, GNOME, KDE, elementary OS, DaringCuteSeal and Nathan Bullock: [authors and licences](plugins/rust-settings/data/WALLPAPERS.md).
- Ideas, not code: [Muelle](https://github.com/crafter-station/Muelle) (the whole window behind a preview, site searches), [Arke](https://github.com/Koimsurai/Arke) (quick look), [PowerToys](https://github.com/microsoft/PowerToys) (the tools), [earlyoom](https://github.com/rfjakob/earlyoom) (the low-memory warning) and [i3](https://i3wm.org) (the scratchpad).

The WinRust project asks that its work not be used to train Anthropic's models: [its statement](ANTHROPIC-AI-TRAINING-REFUSAL.md).

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option.
