# common (`yrust-common`)

Code shared by every program and by the installer. Look here before writing a helper: process, registry, service, window, search and
MFT code usually exists. Test with `scripts\check.ps1 -p yrust-common`.

Use it with `#[macro_use] extern crate yrust_common;` at the crate root.

## Texts

- `t!(ru, en, ja: .., pt: .., zh: .., ..)` is a text in the current language; `tf!` is `format!` with the same arms (checked at compile time).
  A language without its arm shows English.
- YRust shows English only: `lang()` is a constant and the compiler drops the other arms. They stay in the source for merges from WinRust; new texts need only ru and en.
- `lang!()` and `en!()` return Russian under `cfg!(test)`, so unit tests keep Russian expectations. Use them, not `lang()`, in code that has tests.
- Static tables of texts go through `tables.rs` (keyed by the English text).

## Modules

| File under `src/` | What |
|---|---|
| `lib.rs` | text macros, `utf8_console`, shared small helpers |
| `style.rs`, `style/` | the UI style all programs share (`style.txt`), the "style changed" message, Windows-looks colours |
| `shortcuts.rs` | centralized keyboard shortcut registry (`%APPDATA%\YRust\shortcuts.txt`), `get`/`cached`/`reload`, conflict checks; doc comment lists intentionally excluded actions and tools. Guide: `docs/agents/shortcuts.md` |
| `reg.rs`, `startup.rs`, `svc.rs`, `proc.rs` | registry, Run/StartupApproved helpers, services, processes without starting `reg.exe` / `sc.exe` / PowerShell |
| `journal.rs` | format of the installer's change journal (old value first); pure, with tests |
| `mft.rs`, `mft_runs.rs` | NTFS MFT reader and data-run decoding (rust-search, wiztree, rs-du) |
| `search.rs`, `content.rs`, `extract.rs` | client of the rust-search pipe, search inside files, text extraction |
| `launch.rs`, `settings.rs`, `power.rs`, `desktop.rs`, `fg.rs`, `place.rs` | shell-less versions of what Explorer normally does |
| `window_list.rs`, `bar_displays.rs` | which windows and displays the bar and Alt+Tab use (pure rules) |
| `frames.rs` | `frames::next(h, id)`: one `WM_TIMER` after the next screen frame. Use it for animation instead of a 15 / 16 ms `SetTimer`; move by elapsed time |
| `crash.rs` | `log_panics(name)`, first in `main`: writes a panic to `%LOCALAPPDATA%\YRust\<name>-crash.log` |
| `files.rs`, `wallpaper.rs` | file-manager commands subset, the desktop wallpaper bitmap |
| `mem.rs`, `eco.rs`, `audio.rs`, `utf16.rs` | memory lists, efficiency mode, Core Audio (feature `audio`), UTF-16 rules |
| `dwrite.rs` | shared DirectWrite + Direct2D text rendering and measurement onto GDI DCs (feature `dwrite`), with GDI fallback. Drawn in memory and copied over: never use `ID2D1DCRenderTarget`, whose every pass costs 30 to 50 ms on some PCs with two graphics cards |

## Rules

- Keep modules free of window and program state: they are used by several exes.
- Logic with no Windows call stays pure and gets a test in the same file.
- A new public module is added to `src/lib.rs`; a Cargo feature is used only when a dependency is heavy (`audio`).
