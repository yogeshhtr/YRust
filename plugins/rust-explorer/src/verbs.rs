//! rust-explorer: the rows other programs add to the menu of a folder, a file or a folder's empty space ("Open Git Bash here",
//! "Play with VLC"), read from the registry (`HKCR\Directory\Background\shell\<verb>\command` and its kin). Reading the
//! registry loads nothing of those programs into this one. Entries made by a DLL are only in Windows' own menu (Shift + right click).
use super::*;
use windows_sys::Win32::Graphics::Gdi::{DeleteObject, HBITMAP};
use yrust_common::reg;

const FIRST_ID: u32 = 0x9200; // after share.rs
const MOST: usize = 24;

/// Verbs with one of these are hidden by Windows, or need more than a command line.
const NOT_OURS: [&str; 10] = [
    "Extended", "LegacyDisable", "ProgrammaticAccessOnly", "HideBasedOnVelocityId", "ShowBasedOnVelocityId", "AppliesTo",
    "SubCommands", "ExtendedSubCommandsKey", "OnlyInBrowserWindow", "ExplorerCommandHandler",
];

struct Verb {
    label: String,
    icon: Option<String>,
    exe: String,
    args: String,
}

/// The rows for one place. Their pictures live until this is dropped, so keep it until the menu has closed.
#[derive(Default)]
pub(super) struct Verbs {
    list: Vec<Verb>,
    bitmaps: std::cell::RefCell<Vec<HBITMAP>>,
}

impl Drop for Verbs {
    fn drop(&mut self) {
        for b in self.bitmaps.take() { unsafe { DeleteObject(b as _); } }
    }
}

impl Verbs {
    /// For the empty space of the folder `dir`.
    pub(super) fn background(dir: &Path) -> Self {
        if !menus::console_dir(dir) { return Self::default(); }
        Self::read(&[r"HKCR\Directory\Background\shell"], dir)
    }

    /// For a selected file, folder or drive. Several at once: none, each program has its own way to take them.
    pub(super) fn item(paths: &[PathBuf]) -> Self {
        let [path] = paths else { return Self::default() };
        if !path.is_absolute() || sh::is_portable(path) { return Self::default(); }
        if path.is_file() { return Self::read(&[r"HKCR\*\shell", r"HKCR\AllFilesystemObjects\shell"], path); }
        if !path.is_dir() { return Self::default(); }
        if path.parent().is_none() { return Self::read(&[r"HKCR\Drive\shell", r"HKCR\Folder\shell"], path); }
        Self::read(&[r"HKCR\Directory\shell", r"HKCR\Folder\shell", r"HKCR\AllFilesystemObjects\shell"], path)
    }

    fn read(keys: &[&str], path: &Path) -> Self {
        let path = path.to_string_lossy();
        let mut list: Vec<Verb> = vec![];
        for key in keys {
            for name in reg::subkeys(key) {
                let Some(v) = read_verb(&format!(r"{key}\{name}"), &name, &path) else { continue };
                if list.len() < MOST && !list.iter().any(|o| o.label == v.label) { list.push(v); }
            }
        }
        Self { list, bitmaps: Default::default() }
    }

    /// Adds the rows to `m`; `run` takes the picked id.
    pub(super) unsafe fn append(&self, m: HMENU) {
        for (i, v) in self.list.iter().enumerate() {
            let id = FIRST_ID as usize + i;
            let (file, index) = v.icon.as_deref().map_or((v.exe.as_str(), 0), icon_place);
            let bitmap = unsafe { openwith::icon_bitmap(file, index) };
            if bitmap.is_null() {
                unsafe { menu::item(m, id, "\u{E7AC}", &v.label, false) };
            } else {
                unsafe { menu::item_icon(m, id, &v.label, bitmap) };
                self.bitmaps.borrow_mut().push(bitmap);
            }
        }
    }

    pub(super) fn is_empty(&self) -> bool { self.list.is_empty() }

    /// Starts the program behind `id`, in `dir`. False: the id is not one of these rows.
    pub(super) fn run(&self, h: HWND, id: u32, dir: &Path) -> bool {
        let Some(v) = id.checked_sub(FIRST_ID).and_then(|i| self.list.get(i as usize)) else { return false };
        let (exe, args, cwd) = (w(&v.exe), w(&v.args), w(&dir.to_string_lossy()));
        // the Shell starts it, so a program that wants administrator rights can ask for them
        let r = unsafe { ShellExecuteW(h, ptr::null(), exe.as_ptr(), args.as_ptr(), cwd.as_ptr(), SW_SHOWNORMAL) } as usize;
        if r <= 32 { openwith::cant_start(h, &v.exe); }
        true
    }
}

fn read_verb(key: &str, name: &str, path: &str) -> Option<Verb> {
    let vals = reg::values(key);
    let has = |n: &str| vals.iter().any(|v| v.0.eq_ignore_ascii_case(n));
    if NOT_OURS.iter().any(|n| has(n)) || ["open", "find", "explore"].iter().any(|n| name.eq_ignore_ascii_case(n)) { return None; }
    let command = format!(r"{key}\command");
    if reg::values(&command).iter().any(|v| v.0.eq_ignore_ascii_case("DelegateExecute")) { return None; }
    let line = expand(&reg::get_text(&command, "")?, path, |v| env::var(v).ok());
    let (exe, args) = split(&line)?;
    // Explorer's own rows, and VS Code, which has a row already
    let file = Path::new(exe).file_name()?.to_string_lossy().to_ascii_lowercase();
    if matches!(file.as_str(), "explorer.exe" | "rust-explorer.exe") || (file == "code.exe" && menus::code().is_some()) { return None; }
    let text = |n: &str| reg::get_text(key, n).map(|s| newfile::clean(&newfile::resolve_string(&s))).filter(|s| !s.is_empty());
    Some(Verb {
        label: text("MUIVerb").or_else(|| text("")).unwrap_or_else(|| name.to_string()),
        icon: reg::get_text(key, "Icon").map(|s| newfile::expand_env(&s)).filter(|s| !s.trim().is_empty()),
        exe: exe.to_string(),
        args: args.to_string(),
    })
}

/// `"C:\a.exe",0` or `C:\a.dll,-3` -> the file and the icon's number in it.
fn icon_place(s: &str) -> (&str, i32) {
    let (file, index) = s.rsplit_once(',').and_then(|(f, i)| Some((f, i.trim().parse().ok()?))).unwrap_or((s, 0));
    (file.trim().trim_matches('"'), index)
}

/// The command line with `path` for `%1`, `%V` and the like, and `%NAME%` as the environment has it. One pass: a `%` in
/// the path itself means nothing.
fn expand(command: &str, path: &str, var: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = command;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let name = rest.find('%').map(|j| &rest[..j]).filter(|n| n.len() > 1 && n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '(' | ')')));
        if let Some((n, value)) = name.and_then(|n| Some((n, var(n)?))) {
            out.push_str(&value);
            rest = &rest[n.len() + 1..];
            continue;
        }
        let Some(c) = rest.chars().next() else { out.push('%'); break };
        rest = &rest[c.len_utf8()..];
        match c {
            '1' | 'V' | 'v' | 'L' | 'l' | 'W' | 'w' | 'D' | 'd' => {
                out.push_str(path);
                // "C:\" would end in \", an escaped quote
                if path.ends_with('\\') && rest.starts_with('"') { out.push('\\'); }
            }
            '%' => out.push('%'),
            '*' | '0' | '2'..='9' => {} // further arguments: there are none
            c => out.extend(['%', c]),
        }
    }
    out.push_str(rest);
    out
}

/// A command line as (program, arguments). An unquoted program may have spaces in its path: it ends after ".exe".
fn split(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    let (exe, args) = if let Some(r) = line.strip_prefix('"') {
        r.split_once('"')?
    } else {
        let end = line.to_ascii_lowercase().match_indices(".exe").map(|(i, _)| i + 4).find(|&e| line[e..].is_empty() || line[e..].starts_with([' ', '"']));
        line.split_at(end.or_else(|| line.find(' ')).unwrap_or(line.len()))
    };
    (!exe.trim().is_empty()).then(|| (exe.trim(), args.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(command: &str, path: &str) -> String {
        expand(command, path, |v| (v == "ProgramFiles").then(|| r"C:\Program Files".to_string()))
    }

    #[test]
    fn git_gets_the_folder() {
        let l = line(r#""C:\Program Files\Git\git-bash.exe" "--cd=%v.""#, r"C:\my repo");
        assert_eq!(split(&l), Some((r"C:\Program Files\Git\git-bash.exe", r#""--cd=C:\my repo.""#)));
        assert_eq!(line(r#"x "--cd=%v.""#, r"D:\"), r#"x "--cd=D:\.""#);
    }

    #[test]
    fn a_drive_does_not_escape_the_closing_quote() {
        assert_eq!(line(r#"x "%1""#, r"D:\"), r#"x "D:\\""#);
        assert_eq!(line(r#"x "%1""#, r"D:\a"), r#"x "D:\a""#);
    }

    #[test]
    fn variables_are_expanded_but_not_in_the_path() {
        assert_eq!(line(r#""%ProgramFiles%\a.exe" "%1" %*"#, r"C:\%ProgramFiles%"), r#""C:\Program Files\a.exe" "C:\%ProgramFiles%" "#);
        assert_eq!(line("a 100%% %q %", "p"), "a 100% %q %");
    }

    #[test]
    fn unquoted_programs_with_spaces_are_found() {
        assert_eq!(split(r"C:\Program Files\A b\x.EXE /s C:\y.exe"), Some((r"C:\Program Files\A b\x.EXE", r"/s C:\y.exe")));
        assert_eq!(split("notepad C:\\a"), Some(("notepad", "C:\\a")));
        assert_eq!(split("  "), None);
        assert_eq!(split("\"\" x"), None);
    }

    #[test]
    fn icon_places() {
        assert_eq!(icon_place(r#""C:\a, b\v.exe",0"#), (r"C:\a, b\v.exe", 0));
        assert_eq!(icon_place(r"C:\x.dll,-3"), (r"C:\x.dll", -3));
        assert_eq!(icon_place(r"C:\a, b\v.exe"), (r"C:\a, b\v.exe", 0));
    }
}
