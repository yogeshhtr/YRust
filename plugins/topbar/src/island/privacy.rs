//! topbar: which app uses the camera or the microphone, said on the island when it begins and shown by the colour of the line at
//! rest while it goes on. Windows notes it in the registry, whose changes a thread waits for. The idea: Muelle.
use super::*;

const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
const G_CAMERA: &str = "\u{E714}";
const G_MIC: &str = "\u{E720}";

#[derive(Clone, Default, PartialEq, Debug)]
struct Using {
    camera: Option<String>, // the app
    mic: Option<String>,
}

static NOW: std::sync::Mutex<Using> = std::sync::Mutex::new(Using { camera: None, mic: None });
static NEWS: std::sync::Mutex<Option<(&'static str, String)>> = std::sync::Mutex::new(None);

pub(super) fn on() -> bool {
    crate::opt(Opt::NoInUse) == 0
}

/// "C:#Program Files#Zoom#zoom.exe" is a program's key, "Microsoft.WindowsCamera_8wekyb3d8bbwe" a store app's.
fn name(key: &str) -> String {
    let last = key.rsplit('#').next().unwrap_or(key);
    let last = last.split('_').next().unwrap_or(last);
    let last = if key.contains('#') { last.strip_suffix(".exe").unwrap_or(last) } else { last.rsplit('.').next().unwrap_or(last) };
    let mut c = last.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// It began and has not ended.
fn in_use(values: &[(String, u32, Vec<u8>)]) -> bool {
    let time = |name: &str| values.iter().find(|v| v.0 == name).and_then(|v| Some(u64::from_le_bytes(v.2.get(..8)?.try_into().ok()?)));
    time("LastUsedTimeStart").is_some_and(|t| t != 0) && time("LastUsedTimeStop") == Some(0)
}

fn user_of(what: &str) -> Option<String> {
    use yrust_common::{proc, reg};
    let base = format!(r"HKCU\{STORE}\{what}");
    let find = |base: &str, runs: &dyn Fn(&str) -> bool| reg::subkeys(base).into_iter().find(|k| in_use(&reg::values(&format!(r"{base}\{k}"))) && runs(k));
    // a program that crashed never said that it had ended
    let runs = |key: &str| key.rsplit('#').next().is_some_and(|exe| !proc::pids(exe).is_empty());
    find(&base, &|_| true).or_else(|| find(&format!(r"{base}\NonPackaged"), &runs)).map(|k| name(&k))
}

/// Starts the thread, once.
pub(super) fn start() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if !on() || STARTED.swap(true, Relaxed) {
        return;
    }
    crate::shared::spawn(|| unsafe {
        use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, RegNotifyChangeKeyValue, RegOpenKeyExW};
        let mut key = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(STORE).as_ptr(), 0, KEY_NOTIFY, &mut key) != 0 {
            return;
        }
        loop {
            let new = Using { camera: user_of("webcam"), mic: user_of("microphone") };
            let old = std::mem::replace(&mut *NOW.lock().unwrap(), new.clone());
            if old != new && on() {
                let began = |new: &Option<String>, old: &Option<String>| new.clone().filter(|_| old != new);
                if let Some(app) = began(&new.camera, &old.camera) {
                    *NEWS.lock().unwrap() = Some((G_CAMERA, tf!("Камера: {app}", "Camera: {app}")));
                } else if let Some(app) = began(&new.mic, &old.mic) {
                    *NEWS.lock().unwrap() = Some((G_MIC, tf!("Микрофон: {app}", "Microphone: {app}")));
                }
                redraw();
            }
            if RegNotifyChangeKeyValue(key, 1, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, null_mut(), 0) != 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(300)); // several values change at once
        }
    });
}

/// What has just begun, once.
pub(super) fn news() -> Option<(&'static str, String)> {
    NEWS.lock().unwrap().take()
}

/// The colour Windows, phones and Macs use for it: green for the camera, orange for the microphone.
pub(super) fn colour() -> Option<u32> {
    let n = NOW.lock().unwrap();
    match (on(), &n.camera, &n.mic) {
        (true, Some(_), _) => Some(rgb(48, 209, 88)),
        (true, None, Some(_)) => Some(rgb(255, 159, 10)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_uses_it() {
        assert_eq!(name("C:#Program Files#Zoom#bin#zoom.exe"), "Zoom");
        assert_eq!(name("Microsoft.WindowsCamera_8wekyb3d8bbwe"), "WindowsCamera");
        let v = |start: u64, stop: u64| vec![("LastUsedTimeStart".to_string(), 11, start.to_le_bytes().to_vec()), ("LastUsedTimeStop".to_string(), 11, stop.to_le_bytes().to_vec())];
        assert_eq!((in_use(&v(5, 0)), in_use(&v(5, 9)), in_use(&v(0, 0)), in_use(&[])), (true, false, false, false));
    }
}
