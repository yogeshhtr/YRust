//! topbar: Bing's picture of the day as the wallpaper, switched on in Bar settings > Tools. After PixelPerch's wallpapers (MIT).
//! Only the picture in use is kept. The wallpaper from before comes back when it is switched off.
use super::*;
use crate::json::Json;

const LIST: &str = "https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n=1";
const HOUR: u64 = 3_600_000;
const OFF: u64 = u64::MAX;

static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); // when to look again, ms; OFF: switched off and put back
static BUSY: AtomicBool = AtomicBool::new(false);

fn folder() -> PathBuf { appdata_file("topbar-daily-picture") }

/// The name of the picture in Bing's list. It becomes part of a path and of an address: only plain names.
fn picture_id(list: &Json) -> Option<String> {
    let id = list.get("images")?.list().first()?.get("urlbase")?.text()?.strip_prefix("/th?id=")?;
    let plain = id.starts_with("OHR.") && id.len() <= 120 && !id.contains("..") && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    plain.then(|| id.to_string())
}

fn renew((w, h): (i32, i32)) -> Option<()> {
    let id = picture_id(&net::json(LIST)?)?;
    let (dir, before) = (folder(), folder().join("before.txt"));
    let file = dir.join(format!("{id}.jpg"));
    if file.is_file() { return Some(()); }
    let picture = net::get(&format!("https://www.bing.com/th?id={id}_UHD.jpg&w={w}&h={h}&rs=1&c=4"))?;
    if !picture.starts_with(&[0xFF, 0xD8]) || opt(Opt::DailyPicture) == 0 { return None; }
    std::fs::create_dir_all(&dir).ok()?;
    if !before.exists() { std::fs::write(&before, i18n::wallpaper::current().unwrap_or_default()).ok()?; }
    std::fs::write(&file, picture).ok()?;
    if !i18n::wallpaper::set(&file.to_string_lossy()) {
        let _ = std::fs::remove_file(&file);
        return None;
    }
    for e in std::fs::read_dir(&dir).ok()?.flatten() {
        if e.path() != file && e.path() != before { let _ = std::fs::remove_file(e.path()); }
    }
    Some(())
}

/// Not when the user has chosen another wallpaper since.
fn put_back() {
    let dir = folder();
    let Ok(before) = std::fs::read_to_string(dir.join("before.txt")) else { return };
    let ours = i18n::wallpaper::current().is_some_and(|p| std::path::Path::new(&p).starts_with(&dir));
    if !ours || i18n::wallpaper::set(&before) { let _ = std::fs::remove_dir_all(&dir); }
}

/// Once a second on the bar's thread.
pub(crate) fn tick() {
    if BUSY.load(Relaxed) { return; }
    if opt(Opt::DailyPicture) == 0 {
        if NEXT.swap(OFF, Relaxed) != OFF { shared::spawn_one(&BUSY, put_back); }
        return;
    }
    let (now, next) = (unsafe { now_ms() }, NEXT.load(Relaxed));
    if next != OFF && now < next { return; }
    NEXT.store(now + HOUR / 4, Relaxed); // no answer: again in a quarter of an hour
    let size = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    shared::spawn_one(&BUSY, move || {
        if renew(size).is_some() { NEXT.store(now + 3 * HOUR, Relaxed); } // Bing changes it at another hour in every country
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_picture_name_is_taken() {
        let id = |s: &str| picture_id(&Json::parse(&format!(r#"{{"images":[{{"urlbase":"{s}"}}]}}"#)).unwrap());
        assert_eq!(id("/th?id=OHR.RedFox_EN-US123"), Some("OHR.RedFox_EN-US123".to_string()));
        for bad in ["/th?id=OHR.../x", "/th?id=OHR.a&b=c", "/th?id=x", "https://a.b/OHR.x"] { assert_eq!(id(bad), None, "{bad}"); }
        assert_eq!(picture_id(&Json::parse(r#"{"images":[]}"#).unwrap()), None);
    }
}
