//! Starting the program of a Windows shortcut (MS-SHLLINK) with the shortcut's arguments and "Start in" folder, without an
//! Explorer in between.

use std::path::{Path, PathBuf};

/// Starts the program `exe` the shortcut `lnk` points to, with the desktop user's normal token. Handing the shortcut to
/// explorer.exe starts a whole Explorer first, which is most of the wait after a click on a pin. False when nothing was
/// started: the shell has to open the shortcut then. That is also the way for whatever `direct_start` leaves to it.
pub fn shortcut_target(lnk: &Path, exe: &Path) -> bool {
    let Some((line, dir)) = std::fs::read(lnk).ok().and_then(|bytes| direct_start(&bytes, exe)) else { return false };
    let from = super::Origin { dir: dir.as_deref(), link: Some(lnk) };
    if super::elevated() { super::as_session_user_from(&line, &from) } else { super::create_process_from(&line, &from) }
}

/// The command line and folder that start a shortcut's program as the shell would. None when only the shell can: it asks
/// for administrator rights, installs an advertised (MSI) program, applies a compatibility layer, a window state or
/// `%VAR%` arguments, keeps the look of a console window in the shortcut, grants UIAccess and warns about a download.
fn direct_start(bytes: &[u8], exe: &Path) -> Option<(String, Option<PathBuf>)> {
    const SHELL_ONLY: u32 = 0x1000 | 0x2000 | 0x2_0000; // HasDarwinID, RunAsUser, RunWithShimLayer
    const SW_SHOWNORMAL: u32 = 1;
    let u32_le = |o: usize| bytes.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if u32_le(0)? != 0x4C || u32_le(0x14)? & SHELL_ONLY != 0 || u32_le(0x3C)? > SW_SHOWNORMAL { return None; }
    let args = string_data(bytes, 0x20).unwrap_or_default();
    let mut mark = exe.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    if args.contains('%') || !windowed(exe) || wants_ui_access(exe) || std::fs::File::open(mark).is_ok() { return None; }
    let start_in = string_data(bytes, 0x10).map(|d| PathBuf::from(expand_env(&d))).filter(|d| d.is_dir());
    Some((super::shortcut_line(&exe.to_string_lossy(), &args), start_in.or_else(|| exe.parent().map(Path::to_path_buf))))
}

/// One of the strings of a shortcut by its flag: 0x10 the working folder, 0x20 the arguments.
fn string_data(bytes: &[u8], field: u32) -> Option<String> {
    const CLSID: [u8; 16] = [0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46];
    let u16_le = |o: usize| bytes.get(o..o.checked_add(2)?).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_le = |o: usize| bytes.get(o..o.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if u32_le(0)? != 0x4C || bytes.get(4..20)? != CLSID { return None; }
    let flags = u32_le(0x14)?;
    if flags & field == 0 { return None; }
    let mut pos = 76usize;
    if flags & 0x01 != 0 { // HasLinkTargetIDList
        pos = pos.checked_add(2)?.checked_add(u16_le(pos)? as usize)?;
    }
    if flags & 0x02 != 0 { // HasLinkInfo
        pos = pos.checked_add(u32_le(pos)? as usize)?;
    }
    if flags & 0x80 == 0 { return None; } // not Unicode: an old shortcut, see `direct_start`'s caller
    for bit in [0x04u32, 0x08, 0x10, 0x20] { // name, relative path, working folder, arguments
        if flags & bit == 0 { continue; }
        let start = pos.checked_add(2)?;
        let end = start.checked_add(u16_le(pos)? as usize * 2)?;
        let raw = bytes.get(start..end)?;
        pos = end;
        if bit == field {
            let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            return Some(String::from_utf16_lossy(&units)).filter(|v| !v.trim().is_empty());
        }
    }
    None
}

/// `%VAR%` in a "Start in" folder, as the shell expands it; an unknown name stays as written.
fn expand_env(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%').filter(|&j| j > 0).and_then(|j| Some((j, std::env::var(&after[..j]).ok()?))) {
            Some((j, value)) => {
                out.push_str(&value);
                rest = &after[j + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

/// A program with windows, not a console one: the PE optional header says subsystem 2.
fn windowed(exe: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(exe) else { return false };
    let (mut dos, mut pe) = ([0u8; 0x40], [0u8; 94]);
    if f.read_exact(&mut dos).is_err() { return false; }
    let at = u32::from_le_bytes([dos[0x3C], dos[0x3D], dos[0x3E], dos[0x3F]]) as u64;
    f.seek(SeekFrom::Start(at)).is_ok() && f.read_exact(&mut pe).is_ok() && pe.starts_with(b"PE\0\0") && pe[92..94] == [2, 0]
}

/// The manifest asks for UIAccess (the on-screen keyboard): such a program only starts through the shell.
fn wants_ui_access(exe: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{Foundation::FreeLibrary, System::LibraryLoader::{FindResourceW, LOAD_LIBRARY_AS_DATAFILE, LoadLibraryExW, LoadResource, LockResource, SizeofResource}};
    let path: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let module = LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_AS_DATAFILE);
        if module.is_null() { return false; }
        let found = FindResourceW(module, std::ptr::without_provenance(1), std::ptr::without_provenance(24)); // resource 1, RT_MANIFEST
        let mut asks = false;
        if !found.is_null() {
            let (data, len) = (LoadResource(module, found), SizeofResource(module, found) as usize);
            let text = if data.is_null() { std::ptr::null() } else { LockResource(data) as *const u8 };
            if !text.is_null() { asks = asks_ui_access(std::slice::from_raw_parts(text, len)); }
        }
        FreeLibrary(module);
        asks
    }
}

fn asks_ui_access(manifest: &[u8]) -> bool {
    let plain: String = String::from_utf8_lossy(manifest).chars().filter(|c| !c.is_whitespace() && *c != '\0').collect::<String>().to_lowercase();
    plain.contains("uiaccess=\"true\"") || plain.contains("uiaccess='true'")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shortcut with `strings` (flag, text) in the order of the format.
    fn make(strings: &[(u32, &str)]) -> Vec<u8> {
        let mut b = vec![0u8; 76];
        b[0] = 0x4C;
        b[4..20].copy_from_slice(&[0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
        b[0x14..0x18].copy_from_slice(&strings.iter().fold(0x80u32, |f, s| f | s.0).to_le_bytes());
        b[0x3C] = 1;
        for (_, s) in strings.iter().filter(|s| s.0 < 0x80) {
            let units: Vec<u16> = s.encode_utf16().collect();
            b.extend((units.len() as u16).to_le_bytes());
            b.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        }
        b
    }

    fn windows() -> PathBuf { PathBuf::from(std::env::var("SystemRoot").unwrap()) }

    #[test]
    fn a_plain_shortcut_starts_its_program_with_its_arguments_and_folder() {
        let exe = windows().join("regedit.exe"); // a windowed program
        let (start_in, line) = (std::env::temp_dir(), format!("\"{}\"", exe.display()));
        let bytes = make(&[(0x10, &start_in.to_string_lossy()), (0x20, "--profile \"A B\"")]);
        assert_eq!(direct_start(&bytes, &exe), Some((format!("{line} --profile \"A B\""), Some(start_in))));
        // no "Start in", or one that is gone: the program's own folder
        assert_eq!(direct_start(&make(&[]), &exe), Some((line.clone(), Some(windows()))));
        assert_eq!(direct_start(&make(&[(0x10, r"C:\no such folder\x")]), &exe), Some((line, Some(windows()))));
    }

    #[test]
    fn what_only_the_shell_can_apply_is_left_to_it() {
        let exe = windows().join("regedit.exe");
        for flag in [0x1000u32, 0x2000, 0x2_0000] { // an advertised program, Run as administrator, a compatibility layer
            assert_eq!(direct_start(&make(&[(flag, "")]), &exe), None, "flag {flag:#x}");
        }
        for show in [3u8, 7] { // Run: maximized, minimized
            let mut bytes = make(&[]);
            bytes[0x3C] = show;
            assert_eq!(direct_start(&bytes, &exe), None, "window state {show}");
        }
        assert_eq!(direct_start(&make(&[(0x20, r"%TEMP%\x")]), &exe), None);
        assert_eq!(direct_start(&make(&[]), &windows().join(r"System32\cmd.exe")), None, "a console program");
        assert_eq!(direct_start(b"not a shortcut", &exe), None);
        assert!(!shortcut_target(Path::new(r"C:\no such.lnk"), &exe));
    }

    #[test]
    fn ui_access_is_read_from_the_manifest() {
        assert!(asks_ui_access(br#"<requestedExecutionLevel level="asInvoker" uiAccess = "true"/>"#));
        assert!(!asks_ui_access(br#"<requestedExecutionLevel level="asInvoker" uiAccess="false"/>"#));
    }

    #[test]
    fn the_folder_may_hold_variables() {
        assert_eq!(expand_env(r"%SystemRoot%\x"), format!(r"{}\x", std::env::var("SystemRoot").unwrap()));
        assert_eq!(expand_env(r"C:\100%\%no such one%"), r"C:\100%\%no such one%");
    }
}
