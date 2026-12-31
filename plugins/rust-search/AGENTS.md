# rust-search (`rs`)

An own Cargo project (not in the workspace): it needs `panic = "unwind"` so that service threads cannot take the process down.
It has its own `target\` and `Cargo.lock`. Test with `cargo test` in this folder or `scripts\check.ps1`.

Installing it **disables Windows Search** and blocks SearchHost. Do not run `rs --serve`, `rs --install` or `rs-launcher` unless a person asked.

## Two programs

- `rs.exe` (`src/main.rs`): `rs <term>` searches file names. `rs --serve` keeps the index in memory, follows the USN journal and
  answers queries over one named pipe per NTFS drive. `rs --install` makes the server a SYSTEM scheduled task. Index slot = MFT record number.
- `rs-launcher.exe` (`src/bin/rs-launcher.rs`): the Alt+Space search card, Run mode and the app store window.

The client side of the pipe is in `common/src/search.rs`; topbar uses it too.

| File under `src/` | What |
|---|---|
| `common.rs` | NTFS drive list and helpers shared by both programs |
| `quick.rs` | instant rows above file results: calculator, Windows tools and settings by name, `yt cats` on a site |
| `place.rs`, `places.rs` | the order of files in a search, shared by both programs: shortcuts, Word and Excel files, other documents, folders, notes and pictures, `.exe` files, and last what programs keep for themselves; `places.rs` remembers where each folder of the index lies |
| `recent.rs` | search history |
| `run.rs` | Run mode (topbar's stand-in when the Windows Run box cannot start) and its history |
| `regsweep.rs` | registry traces of a deleted file: scan, back up to a `.reg`, then delete |
| `apps_win.rs`, `issue_win.rs` | the app store window; the bug report window |
