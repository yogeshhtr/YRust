//! topbar: the island's file shelf: files dropped on it wait there until they are dragged out, or copied and pasted, somewhere else.
//! Only where they are is kept (`%APPDATA%\YRust\shelf.txt`), the files stay in their place.
use super::*;
use windows::Win32::{
    System::{
        Com::{CoTaskMemFree, IDataObject},
        Ole::{DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, OleFlushClipboard, OleSetClipboard},
    },
    UI::Shell::{CIDLData_CreateFromIDArray, Common::ITEMIDLIST, SHDoDragDrop, SHParseDisplayName},
};

const MOST: usize = 100;

pub(super) struct Kept {
    pub path: String, // a folder's ends with a backslash
    pub icon: HICON,
}

impl Kept {
    fn new(path: String) -> Kept {
        let mut info: SHFILEINFOW = unsafe { zeroed() };
        // by the name alone: a file on a slow or missing drive must not hold the bar up
        let kind = if path.ends_with('\\') { 0x10 } else { 0x80 }; // FILE_ATTRIBUTE_DIRECTORY, _NORMAL
        unsafe { SHGetFileInfoW(wide(&path).as_ptr(), kind, &mut info, size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES) };
        Kept { path, icon: info.hIcon }
    }

    pub(super) fn name(&self) -> &str {
        name(&self.path)
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        if !self.icon.is_null() {
            unsafe { DestroyIcon(self.icon) };
        }
    }
}

thread_local! {
    static LIST: RefCell<Option<Vec<Kept>>> = const { RefCell::new(None) }; // read when it is first asked for
}

fn name(path: &str) -> &str {
    let p = path.trim_end_matches('\\');
    p.rsplit('\\').next().filter(|n| !n.is_empty()).unwrap_or(p)
}

/// The paths with `new` ones in front of them, each once, no more than MOST.
fn merged(new: Vec<String>, old: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for p in new.into_iter().chain(old) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&p)) {
            out.push(p);
        }
    }
    out.truncate(MOST);
    out
}

pub(super) fn with<T>(f: impl FnOnce(&[Kept]) -> T) -> T {
    LIST.with_borrow_mut(|l| {
        f(l.get_or_insert_with(|| {
            let s = std::fs::read_to_string(pages::file("shelf.txt")).unwrap_or_default();
            s.lines().filter(|p| !p.trim().is_empty()).take(MOST).map(|p| Kept::new(p.to_string())).collect()
        }))
    })
}

pub(super) fn paths() -> Vec<String> {
    with(|l| l.iter().map(|k| k.path.clone()).collect())
}

fn set(paths: Vec<String>) {
    let f = pages::file("shelf.txt");
    let _ = f.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(f, paths.iter().map(|p| format!("{p}\n")).collect::<String>());
    LIST.set(Some(paths.into_iter().map(Kept::new).collect()));
}

pub(super) fn add(dropped: Vec<String>) {
    let dropped = dropped.into_iter().map(|p| if std::path::Path::new(&p).is_dir() { format!("{}\\", p.trim_end_matches('\\')) } else { p }).collect();
    set(merged(dropped, paths()));
}

pub(super) fn remove(i: usize) {
    let mut p = paths();
    if i < p.len() {
        p.remove(i);
        set(p);
    }
}

pub(super) fn clear() {
    set(vec![]);
}

/// The files as the shell hands them around.
unsafe fn data(paths: &[String]) -> windows::core::Result<IDataObject> {
    let mut ids: Vec<*mut ITEMIDLIST> = vec![];
    for p in paths {
        let mut id = null_mut();
        // one that is gone is left out
        if SHParseDisplayName(PCWSTR(wide(p).as_ptr()), None, &mut id, 0, None).is_ok() && !id.is_null() {
            ids.push(id);
        }
    }
    let all: Vec<*const ITEMIDLIST> = ids.iter().map(|p| p.cast_const()).collect();
    // an empty desktop id lets it take whole paths from different folders
    let r = if all.is_empty() { Err(windows::core::Error::empty()) } else { CIDLData_CreateFromIDArray(&ITEMIDLIST::default(), Some(&all)) };
    for id in ids {
        CoTaskMemFree(Some(id as *const _));
    }
    r
}

/// Carries the files out; returns once they are dropped. Those that were moved away leave the shelf.
pub(super) unsafe fn drag(h: HWND, carried: &[String]) {
    let Ok(d) = data(carried) else { return };
    let _ = SHDoDragDrop(Some(windows::Win32::Foundation::HWND(h)), &d, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK);
    let gone = |p: &String| !p.starts_with(r"\\") && carried.contains(p) && !std::path::Path::new(p).exists();
    let (all, mut left) = (paths(), paths());
    left.retain(|p| !gone(p));
    if left.len() != all.len() {
        set(left);
    }
}

/// Puts the files on the clipboard, to paste in any folder.
pub(super) unsafe fn copy() -> bool {
    data(&paths()).and_then(|d| OleSetClipboard(&d)).and_then(|_| OleFlushClipboard()).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_kept_once_and_the_newest_first() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(merged(v(&[r"C:\b.txt", r"C:\c\"]), v(&[r"C:\a.txt", r"c:\B.TXT"])), v(&[r"C:\b.txt", r"C:\c\", r"C:\a.txt"]));
        assert_eq!(merged((0..150).map(|i| i.to_string()).collect(), vec![]).len(), MOST);
    }

    #[test]
    fn names() {
        assert_eq!((name(r"C:\x\a b.txt"), name(r"C:\x\"), name(r"C:\")), ("a b.txt", "x", "C:"));
    }
}
