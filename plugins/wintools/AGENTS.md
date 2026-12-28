# wintools

One exe (`wintools.exe`) that holds Notepad, Calculator, Registry Editor, Event Viewer, Device Manager, Disk Management, the media
player and the notification card; the first argument picks the tool (`wintools <notepad|calc|regedit|events|devices|disks|player|notify> [args]`).
The installer also registers it as the stand-in for the Windows programs through IFEO (`redirect.rs`; `mmc.exe` only for
eventvwr/devmgmt/diskmgmt.msc, the rest passes through).
Test with `scripts\check.ps1 -p wintools`.

Disk and registry tools change a real system: `disks.rs` formats and deletes partitions, `regedit.rs` and `regperm.rs` write the
registry. Do not run those paths to try a change; test pure logic only. Every registry delete is backed up to a `.reg` first: keep that.

| File under `src/` | What |
|---|---|
| `main.rs` | argument dispatch; tool order = icon resource ids in `app.rc` |
| `gui.rs` | the Win32 wrappers every tool uses: window, controls, list, tree, dialogs |
| `theme.rs`, `anim.rs`, `draw.rs`, `smooth.rs`, `look_order.rs` | painting in the style from `common::style` (or a tool's own `Look`); motion; hand-painted surfaces; anti-aliased shapes; RichEdit look order |
| `notepad.rs`, `richedit.rs` | tabbed RichEdit editor and the declarations `windows-sys` lacks |
| `md.rs`, `live.rs` | Markdown: reading a line (no Windows calls); styling a RichEdit while it is typed. The text is never changed by the styling, and Undo does not see it |
| `typing.rs` | Nepali typing in Notepad: the word being typed, the strip of suggestions, the picked words (`%APPDATA%\YRust\nepali.txt`) |
| `nepali.rs`, `nepali/read.rs` | Roman letters to Nepali words, after NepType; no Windows calls. The lists in `data/` are made by `scripts/nepali-data.py`; licences in `data/NOTICES.md` |
| `calc.rs`, `calc/` | the calculator, after Yogi Calc: the window; `engine.rs` (formulas, saved names, equations), `calculus.rs`, `units.rs`, `prog.rs` have no Windows calls |
| `regedit.rs`, `regsearch.rs`, `regperm.rs` | registry editor, search, permissions |
| `events.rs` | event log viewer |
| `devices.rs`, `disks.rs` | Device Manager, Disk Management |
| `player.rs` | audio and video through Media Foundation (MFPlay) |
| `notify.rs` | `notify <title> <text> [--open <file or link>]` card and history |
| `redirect.rs` | standing in for Windows programs (IFEO) |
