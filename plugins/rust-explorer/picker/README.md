# YRust file picker

Open files in a YRust Explorer window with a folder list, quick locations and filename filtering. Press Ctrl+L for the path, Ctrl+F for search, Backspace in the list to go up, F5 to refresh, Enter to open or Esc to cancel. **Windows dialog** returns to the app's own picker for shell locations, cloud providers or app-specific controls. Save As and folder selection stay native.

## YRust applications

The workspace links the picker directly into WinTools (Notepad, media, subtitles and registry imports), the Settings picture and video wallpaper choosers, Task Manager's empty Browse prompt and Explorer's program chooser. They show it only while the switch below is on, and the Windows dialog otherwise. There is no background process on this path. The picker returns an existing file to its caller. Each application remains responsible for opening it. The last folder is kept in memory on the calling UI thread.

## Optional desktop companion

Settings installs it as `yrust-picker.exe` and turns it on or off on its Default apps page (off at first); the switch also starts it at sign-in. To try a build of your own, run `target\release\yrust-picker.exe` from a regular, non-elevated terminal to enable it for your desktop session. Use `target\release\yrust-picker.exe --stop` to stop listening after the active picker closes. Started this way it adds no startup entry.

The companion is opt-in because it adds latency. Windows creates its own dialog first. An out-of-process [WinEvent listener](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook) looks for standard desktop Open controls, an empty filename, a local drive path and a recognizable file mask. After explicit selection it rechecks the same controls and folder, supplies the chosen path and invokes the application's Open button. The host keeps its validation and may reject the selection. Use **Windows dialog** to change an external app's file type.

The listener hides the original Open dialog while you use the picker. A short flash is possible because Windows shows the dialog before notifying the listener. **Windows dialog** restores the same window. Cancellation goes back to the host. A busy application can keep its own dialog. Task Manager will show two companion processes. The second waits on a private pipe and can restore the marked window if the listener crashes. It receives only a window handle. Stop the companion with `--stop` so the recovery process can exit with it.

Some browsers, including Vivaldi, display the user profile name in the folder address instead of a drive path. The listener recognizes the local profile name and the English labels Desktop, Documents, Downloads, Pictures, Music and Videos. Windows supplies the actual known folder paths, including local redirects. Network shares and unknown locations stay native.

Custom, elevated, sandboxed, prefilled or unrecognized dialogs may stay native. If you need a virtual folder, use the native fallback. Several files can be selected (Ctrl, Shift, Ctrl+A) and are passed on as `"a" "b"`; the listener cannot see whether the application takes more than one, and one that does not says so in its own dialog. The listener never patches applications or changes file associations.

## Development

From the repository root, run the following in PowerShell.

```powershell
cargo build --release --locked -p yrust-picker
cargo test --locked -p yrust-picker
cargo test --locked -p yrust-picker --bin yrust-picker -- --ignored
cargo test --locked --release -p yrust-picker --test desktop -- --ignored --nocapture
```

The last test creates an isolated desktop and temporary fixtures. It measures time to a responsive window and to the complete filtered list, checks Open, cancel and fallback, then reports handles, graphics objects and peak working set. Set `PICKER_FILES`, `PICKER_RUNS` and `PICKER_FILTER` (text, images, programs, exe, video, registry, subtitles or media) to vary the workload.
