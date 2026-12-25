//! rust-explorer: the headings of "Group by": by name, date, type or size. Every way has at most eight, as `State.hidden` and
//! `State.collapsed` hold; the date ones are in `listing.rs`.

use super::*;
use std::sync::atomic::AtomicU8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group { None, Name, Date, Type, Size }

const ALL: [Group; 5] = [Group::None, Group::Name, Group::Date, Group::Type, Group::Size];
/// Menu ids: `FIRST + i` is `ALL[i]`.
const FIRST: usize = 60;

/// How the rows on screen are grouped: painting must not read the setting's file.
static SHOWN: AtomicU8 = AtomicU8::new(Group::Date as u8);

/// The rows shown next are grouped by `g`. True = their headings mean something else than before.
pub(super) fn show(g: Group) -> bool { g != Group::None && SHOWN.swap(g as u8, Relaxed) != g as u8 }

/// The setting's file: missing = the usual one; other text is the "1" of when there was only "by date", on or (Downloads) off.
pub(super) fn parse(text: Option<&str>, downloads: bool) -> Group {
    let Some(text) = text else { return if downloads { Group::Date } else { Group::None } };
    ALL.into_iter().find(|g| g.key() == text.trim()).unwrap_or(if downloads { Group::None } else { Group::Date })
}

impl Group {
    pub(super) fn key(self) -> &'static str {
        match self { Group::None => "none", Group::Name => "name", Group::Date => "date", Group::Type => "type", Group::Size => "size" }
    }

    /// The heading `r` stands under; for dates `bucket_refresh` comes first.
    pub(super) fn of(self, r: &Row) -> i8 {
        match self {
            Group::None => -1,
            Group::Name => by_name(&r.name),
            Group::Date => bucket(r.time) as i8,
            Group::Type => if r.dir { 0 } else { by_type(&r.name) },
            Group::Size => if r.dir { 0 } else { by_size(r.size) }, // a folder's size comes later: it would jump
        }
    }
}

fn by_name(name: &str) -> i8 {
    match name.chars().next().unwrap_or(' ').to_ascii_lowercase() { '0'..='9' => 0, 'a'..='h' => 1, 'i'..='p' => 2, 'q'..='z' => 3, _ => 4 }
}

fn by_size(size: u64) -> i8 {
    const KB: u64 = 1 << 10;
    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;
    let up_to = [0, 16 * KB, MB, 128 * MB, GB, 4 * GB];
    1 + up_to.iter().position(|&max| size <= max).unwrap_or(up_to.len()) as i8
}

fn by_type(name: &str) -> i8 {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" | "jfif" | "png" | "gif" | "bmp" | "webp" | "svg" | "ico" | "tif" | "tiff" | "heic" | "heif" | "avif" | "psd" | "ai" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" => 1,
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "flv" | "m4v" | "mpg" | "mpeg" | "3gp" | "m2ts" => 2,
        "mp3" | "wav" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wma" | "mid" | "midi" => 3,
        "pdf" | "doc" | "docx" | "dotx" | "rtf" | "odt" | "txt" | "md" | "xls" | "xlsx" | "xlsm" | "ods" | "csv" | "ppt" | "pptx" | "odp" | "epub" | "mobi" | "tex" | "log" | "one" => 4,
        "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "cab" | "iso" => 5,
        "exe" | "msi" | "msix" | "msixbundle" | "appx" | "appxbundle" | "bat" | "cmd" | "ps1" | "lnk" | "url" => 6,
        _ => 7,
    }
}

/// The words of heading `i` of the rows on screen.
pub(super) fn title(i: usize) -> &'static str { title_of(ALL[SHOWN.load(Relaxed) as usize % ALL.len()], i) }

fn title_of(g: Group, i: usize) -> &'static str {
    match g {
        Group::None | Group::Date => bucket_name(i),
        Group::Name => ["0 – 9", "A – H", "I – P", "Q – Z", t!("Остальные", "Other")][i.min(4)],
        Group::Type => [
            t!("Папки", "Folders"), t!("Картинки", "Pictures"), t!("Видео", "Videos"), t!("Музыка", "Music"),
            t!("Документы", "Documents"), t!("Архивы", "Archives"), t!("Программы и ярлыки", "Programs and shortcuts"), t!("Другие файлы", "Other files"),
        ][i.min(7)],
        Group::Size => [
            t!("Папки", "Folders"), t!("Пустые", "Empty"), t!("Крошечные (до 16 КБ)", "Tiny (up to 16 KB)"), t!("Маленькие (до 1 МБ)", "Small (up to 1 MB)"),
            t!("Средние (до 128 МБ)", "Medium (up to 128 MB)"), t!("Большие (до 1 ГБ)", "Large (up to 1 GB)"), t!("Огромные (до 4 ГБ)", "Huge (up to 4 GB)"), t!("Гигантские (больше 4 ГБ)", "Gigantic (over 4 GB)"),
        ][i.min(7)],
    }
}

/// Adds the "Group by" submenu to `m`, `now` ticked.
pub(super) unsafe fn append(m: HMENU, now: Group) {
    let labels = [t!("Нет", "None"), t!("По имени", "Name"), t!("По дате изменения", "Date modified"), t!("По типу", "Type"), t!("По размеру", "Size")];
    let glyphs = ["\u{E711}", "\u{E8D2}", "\u{E787}", "\u{E7C3}", "\u{E9D9}"];
    unsafe {
        let sub = CreatePopupMenu();
        for (i, g) in ALL.into_iter().enumerate() { menu::item(sub, FIRST + i, glyphs[i], labels[i], g == now); }
        menu::submenu(m, "\u{E81C}", t!("Группировка", "Group by"), sub);
    }
}

/// What menu id `id` picks.
pub(super) fn picked(id: i32) -> Option<Group> { ALL.get(usize::try_from(id).ok()?.checked_sub(FIRST)?).copied() }

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, dir: bool, size: u64) -> Row { Row { name: name.into(), dir, size, time: 0, icon: -1, thumb: -2, hdr: false, grp: -1 } }

    #[test]
    fn the_file_of_the_old_switch_still_counts() {
        assert_eq!([parse(None, false), parse(None, true)], [Group::None, Group::Date]);
        assert_eq!([parse(Some("1"), false), parse(Some("1"), true)], [Group::Date, Group::None]);
        for g in ALL { assert_eq!([parse(Some(g.key()), false), parse(Some(g.key()), true)], [g, g]); }
    }

    #[test]
    fn rows_stand_under_their_heading() {
        let of = |g: Group, name: &str, dir: bool, size: u64| title_of(g, g.of(&row(name, dir, size)) as usize);
        assert_eq!(of(Group::Type, "a.JPG", false, 1), "Картинки");
        assert_eq!(of(Group::Type, "photos.jpg", true, SIZE_UNKNOWN), "Папки");
        assert_eq!(of(Group::Type, "README", false, 1), "Другие файлы");
        assert_eq!([of(Group::Name, "7up", false, 1), of(Group::Name, "Hat", false, 1), of(Group::Name, "é", false, 1)], ["0 – 9", "A – H", "Остальные"]);
        assert_eq!([0, 1, 16 << 10, (16 << 10) + 1, 1 << 20, 128 << 20, 1 << 30, 4 << 30, (4 << 30) + 1].map(by_size), [1, 2, 2, 3, 3, 4, 5, 6, 7]);
        assert_eq!(of(Group::Size, "d", true, 5 << 30), "Папки");
    }

    #[test]
    fn sorting_keeps_each_group_together() {
        let mut v = vec![row("b.zip", false, 1), row("a.txt", false, 1), row("z", true, SIZE_UNKNOWN), row("a.zip", false, 1), row("c.png", false, 1)];
        sort_rows(&mut v, 0, true, Group::Type);
        assert_eq!(v.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["z", "c.png", "a.txt", "a.zip", "b.zip"]);
        assert_eq!(v.iter().map(|r| r.grp).collect::<Vec<_>>(), [0, 1, 4, 5, 5]);
    }

    #[test]
    fn menu_ids_pick_what_they_show() {
        assert_eq!((60..65).map(picked).collect::<Vec<_>>(), ALL.map(Some));
        assert_eq!([picked(-1), picked(0), picked(54), picked(65)], [None; 4]);
    }
}
