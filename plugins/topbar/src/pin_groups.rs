//! Groups of apps on the bar. A group is a folder of shortcuts in %APPDATA%\YRust\Groups, pinned like any other folder: a
//! click lists its apps, a drop on it adds some, and the right-click menu of an app moves the app into one. After Muelle's
//! grouped pins (https://github.com/crafter-station/Muelle); the code is YRust's own.
use super::*;
use std::path::Path;

const SHOWN: usize = 24; // apps of a group its menu lists

thread_local! {
    static ICONS: RefCell<Vec<HICON>> = const { RefCell::new(Vec::new()) }; // of the menu shown last
}

fn root() -> PathBuf {
    appdata_file(r"YRust\Groups")
}

/// Whether `target` is a folder right inside `root`.
fn inside(root: &str, target: &str) -> bool {
    let (root, target) = (root.to_lowercase(), target.to_lowercase());
    target.strip_prefix(&root).and_then(|r| r.strip_prefix('\\')).is_some_and(|name| !name.is_empty() && !name.contains('\\'))
}

/// Whether a pin with this target is a group.
pub(super) fn is_group(target: &str) -> bool {
    inside(&root().to_string_lossy(), target)
}

/// The folder of the group the button `h` stands for.
pub(super) fn of_button(h: i32) -> Option<PathBuf> {
    let pin = BTNS.with_borrow(|b| b.get(h as usize).and_then(|b| b.pin))?;
    PINS.with_borrow(|p| p.get(pin).map(|p| p.target.clone())).filter(|t| is_group(t)).map(PathBuf::from)
}

fn stem(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// The shortcuts of a group, by name.
fn members(dir: &Path) -> Vec<PathBuf> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let mut v: Vec<PathBuf> = files.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))).collect();
    v.sort_by_key(|p| stem(p).to_lowercase());
    v
}

/// "Brave, Word, Excel +2"
fn list(names: &[String]) -> String {
    match names.len() {
        0 => t!("Пустая группа", "Empty group").into(),
        n if n > 4 => format!("{} +{}", names[..3].join(", "), n - 3),
        _ => names.join(", "),
    }
}

/// What a group is called: the apps in it.
pub(super) fn name(dir: &Path) -> String {
    list(&members(dir).iter().map(|p| stem(p)).collect::<Vec<_>>())
}

/// The picture of a group: the icons of its first four apps. Null for an empty one.
pub(super) unsafe fn icon(dir: &str, px: i32) -> HICON {
    let apps = members(Path::new(dir));
    if apps.is_empty() || px < 8 {
        return null_mut();
    }
    let cell = px * 47 / 100;
    let mut bi: BITMAPINFO = zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: px, biHeight: -px, biPlanes: 1, biBitCount: 32, biCompression: 0, ..zeroed() };
    let mut bits = null_mut();
    let bmp = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() {
        return null_mut();
    }
    let dc = CreateCompatibleDC(null_mut());
    let old = SelectObject(dc, bmp as _);
    for (i, app) in apps.iter().take(4).enumerate() {
        let one = lnk_icon_at(&wide(&app.to_string_lossy()), cell);
        if !one.is_null() {
            let (x, y) = (i as i32 % 2 * (px - cell), i as i32 / 2 * (px - cell));
            DrawIconEx(dc, x, y, one, cell, cell, 0, null_mut(), DI_NORMAL);
            DestroyIcon(one);
        }
    }
    SelectObject(dc, old);
    DeleteDC(dc);
    bitmap_icon(bmp, px, px)
}

/// The apps of a group as a menu at `cx`; the × of one takes it out of the group.
pub(super) unsafe fn open_menu(dir: &Path, cx: i32) {
    let mut apps = members(dir);
    apps.truncate(SHOWN);
    let icons: Vec<HICON> = apps.iter().map(|p| lnk_icon_at(&wide(&p.to_string_lossy()), sc(16))).collect();
    let mut items: Vec<fly::MItem> = apps.iter().zip(&icons).map(|(p, &icon)| fly::MItem { icon, ..fly::MItem::new(stem(p)).closable() }).collect();
    if items.is_empty() {
        items.push(fly::MItem::head(t!("Перетащите приложения на эту кнопку", "Drop apps on this button")));
    }
    items.push(fly::MItem::new(t!("Открыть папку группы", "Open the group's folder")).sep());
    let (out, folder) = (apps.clone(), wide(&dir.to_string_lossy()));
    fly::menu(cx, None, items, move |i| match apps.get(i) {
        Some(p) => open(&wide(&p.to_string_lossy())),
        None => open(&folder),
    });
    fly::menu_closer(move |i| {
        if let Some(p) = out.get(i) {
            take_out(std::slice::from_ref(p));
        }
    });
    // the menu before this one is gone: so can its icons be
    ICONS.replace(icons).into_iter().filter(|i| !i.is_null()).for_each(|i| { DestroyIcon(i); });
}

/// Puts a file or an app into a group, as a shortcut. False when it could not be.
unsafe fn add(dir: &Path, path: &str) -> bool {
    if !real_dir(dir) {
        return false;
    }
    let is_lnk = path.to_lowercase().ends_with(".lnk");
    if is_group(path) || (is_lnk && is_group(&lnk_target(&wide(path)))) {
        return false; // no groups in groups
    }
    let Some(file) = free_file(dir, &stem(Path::new(path))) else { return false };
    if !is_lnk {
        return save_link(&wide(&file.to_string_lossy()), path, "").is_some();
    }
    let key = pin_key(&wide(path));
    if !key.0.is_empty() && members(dir).iter().any(|m| pin_key(&wide(&m.to_string_lossy())) == key) {
        return true; // it is in there
    }
    copy_pin(Path::new(path), &file);
    file.is_file()
}

/// Files and apps dropped on a group.
pub(super) unsafe fn drop_on(dir: &Path, files: &[String]) {
    for f in files {
        add(dir, f);
    }
    reload_icons(); // the group's picture shows what is in it
}

/// Asks which group the pinned app goes to, and moves it there. No groups yet: into a new one.
pub(super) unsafe fn choose(lnk: String, cx: i32) {
    let mut groups: Vec<PathBuf> = std::fs::read_dir(root()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| !members(p).is_empty()).collect();
    groups.sort();
    if groups.is_empty() {
        return move_in(&lnk, None);
    }
    let mut items: Vec<fly::MItem> = groups.iter().map(|g| fly::MItem::new(name(g))).collect();
    items.push(fly::MItem::new(t!("Новая группа", "New group")).sep());
    fly::menu(cx, None, items, move |i| move_in(&lnk, groups.get(i).cloned()));
}

unsafe fn move_in(lnk: &str, dir: Option<PathBuf>) {
    let new = || (1..).map(|n| root().join(format!("Group {n}"))).find(|p| !p.exists());
    let Some(dir) = dir.or_else(new) else { return };
    if std::fs::create_dir_all(&dir).is_err() || !add(&dir, lnk) {
        return;
    }
    let at = PINS.with_borrow(|p| p.iter().position(|p| wstr_of(&p.lnk) == lnk));
    if let Some(at) = at {
        unpin(at);
    }
    pin_exe(&dir.to_string_lossy(), ""); // nothing when it is on the bar
    reload_icons();
}

/// All apps of a group back onto the bar.
pub(super) unsafe fn ungroup(dir: &Path) {
    take_out(&members(dir));
}

/// Shortcuts of a group back onto the bar. A group with nothing left in it goes.
unsafe fn take_out(apps: &[PathBuf]) {
    let _ = std::fs::create_dir_all(pin_dir());
    let Some(dir) = apps.first().and_then(|p| p.parent()).filter(|d| real_dir(d)) else { return };
    for app in apps {
        let Some(to) = free_file(&pin_dir(), &stem(app)) else { continue };
        let key = pin_key(&wide(&app.to_string_lossy()));
        copy_pin(app, &to);
        if to.is_file() {
            forget_unpinned(&key);
            let _ = std::fs::remove_file(app);
        }
    }
    if members(dir).is_empty() {
        let at = PINS.with_borrow(|p| p.iter().position(|p| p.target.eq_ignore_ascii_case(&dir.to_string_lossy())));
        if let Some(at) = at {
            unpin(at);
        }
        let _ = std::fs::remove_dir(dir); // stays when something else is in it
    }
    load_pins();
    reload_icons();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_folders_of_the_groups_folder_are_groups() {
        let root = r"C:\Users\Me\AppData\Roaming\YRust\Groups";
        assert!(inside(root, r"c:\users\me\appdata\roaming\yrust\groups\group 1"));
        for other in [r"c:\users\me\appdata\roaming\yrust\groups", r"c:\users\me\appdata\roaming\yrust\groups\", r"c:\users\me\appdata\roaming\yrust\groups\a\b", r"c:\users\me\appdata\roaming\yrust\groups2\a", ""] {
            assert!(!inside(root, other), "{other}");
        }
    }

    #[test]
    fn a_group_is_named_after_its_apps() {
        let names = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert_eq!(list(&names("A B C D")), "A, B, C, D");
        assert_eq!(list(&names("A B C D E")), "A, B, C +2");
    }
}
