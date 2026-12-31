//! topbar: status (split out of main.rs; shares its items through `super::*`).
use super::*;

mod quality;

thread_local! {
    pub(super) static WIRED: Cell<bool> = const { Cell::new(false) }; // physical non-Wi-Fi default route (#555)
    pub(super) static EP: RefCell<Option<IAudioEndpointVolume>> = const { RefCell::new(None) };
}

thread_local! {
    static AUDIO_EN: RefCell<Option<IMMDeviceEnumerator>> = const { RefCell::new(None) }; // created once
    pub(crate) static OUTPUT_NAME: RefCell<String> = const { RefCell::new(String::new()) };
    static EP_ID: RefCell<String> = const { RefCell::new(String::new()) }; // id of the device EP belongs to
}

/// The volume control of the device that plays now. The default device changes after logon (Bluetooth headphones
/// connect, HDMI audio wakes up): a cached endpoint of the old one keeps answering, so the bar showed and changed the
/// speakers' volume while the sound came from the headset. The default's id is compared on every call (cheap).
pub(crate) unsafe fn endpoint() -> Option<IAudioEndpointVolume> {
    let en = AUDIO_EN.with_borrow_mut(|en| {
        if en.is_none() {
            *en = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
        }
        en.clone()
    })?;
    let Ok(dev) = en.GetDefaultAudioEndpoint(eRender, eConsole) else {
        AUDIO_EN.set(None); // audio service restarted: a new enumerator next time
        EP.set(None);
        OUTPUT_NAME.set(String::new());
        return None;
    };
    let id = yrust_common::audio::dev_id(&dev)?;
    if EP_ID.with_borrow(|cur| *cur != id) || EP.with_borrow(Option::is_none) {
        EP.set(dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok());
        OUTPUT_NAME.set(yrust_common::audio::dev_name(&dev));
        EP_ID.set(id);
    }
    EP.with_borrow(Clone::clone)
}

pub(crate) unsafe fn read_volume() {
    let v = endpoint().and_then(|e| Some(((e.GetMasterVolumeLevelScalar().ok()? * 100.0).round() as i32, e.GetMute().ok()?.as_bool())));
    if v.is_none() {
        EP.set(None); // device gone: look the endpoint up again next time
    }
    VOL.set(v.unwrap_or((-1, false)));
}

pub(crate) unsafe fn set_volume(v: i32) {
    let v = v.clamp(0, 100);
    if let Some(e) = endpoint() {
        let (prev_v, prev_muted) = VOL.get();
        let want_mute = v <= 0;
        let vol_ok = e.SetMasterVolumeLevelScalar(v as f32 / 100.0, null()).is_ok();
        let mute_ok = if prev_v < 0 || want_mute != prev_muted {
            e.SetMute(want_mute, null()).is_ok() // some drivers still play at 0 (#340)
        } else {
            true
        };
        if vol_ok && mute_ok {
            VOL.set((v, want_mute));
        } else {
            read_volume();
        }
    }
}

pub(crate) unsafe fn add_volume(delta: i32) {
    if let Some(e) = endpoint() {
        // from the device itself, not the last poll: it may be up to a second old or from the previous device
        let now = e.GetMasterVolumeLevelScalar().map(|f| (f * 100.0).round() as i32).unwrap_or(VOL.get().0);
        let v = (now.max(0) + delta).clamp(0, 100);
        let muted = e.GetMute().map(|m| m.as_bool()).unwrap_or(VOL.get().1);
        let _ = e.SetMasterVolumeLevelScalar(v as f32 / 100.0, null());
        let _ = e.SetMute(mute_after_step(v, delta, muted), null());
        read_volume();
    }
}

/// Turning a muted device down keeps it muted, turning it up brings the sound back.
fn mute_after_step(v: i32, delta: i32, muted: bool) -> bool {
    v == 0 || (muted && delta < 0)
}

pub(crate) unsafe fn toggle_mute() {
    if let Some(e) = endpoint() {
        let muted = e.GetMute().map(|m| m.as_bool()).unwrap_or(VOL.get().1);
        let _ = e.SetMute(!muted, null());
        read_volume();
    }
}

static HAS_WLAN: std::sync::atomic::AtomicI8 = std::sync::atomic::AtomicI8::new(-1); // -1 unread, 0 no Wi-Fi interface, 1 at least one

static WLAN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0); // WLAN client handle, opened once (opening it talks to wlansvc every time)
static READING: AtomicBool = AtomicBool::new(false);
static READ: std::sync::Mutex<Option<(i32, bool, bool)>> = std::sync::Mutex::new(None); // the last answer: WIFI, INET, WIRED

pub(crate) fn wlan_present() -> Option<bool> {
    match HAS_WLAN.load(Relaxed) {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

// ---- the bar's own internet probe ----
// Windows' verdict (the NCSI hint behind its tray icon) can stay "no internet" long after traffic flows
// again: what failed was the probe to msftconnecttest, not the internet (a DNS hiccup, a captive-portal
// check blocked, a proxy). While the hint is dark, a small socket probe asks the internet itself — once
// within a couple of seconds, then with a backoff that settles at one probe every 30 s; its last "yes"
// (younger than 45 s) counts as online too, so the icon follows reality instead of a stale verdict.
static PROBE_YES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); // unix ms of the last probe that reached the internet
static PROBE_WANTED: (std::sync::Mutex<bool>, std::sync::Condvar) = (std::sync::Mutex::new(false), std::sync::Condvar::new()); // the hint is dark: go and ask
static PROBE_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn unix_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Online also when our own probe reached the internet recently: the hint may be wrong, the sockets are not.
fn probe_online() -> bool {
    let yes = PROBE_YES.load(Relaxed);
    yes != 0 && unix_ms().saturating_sub(yes) < 45_000 // outlasts the 30 s probe cadence, and keeps a brief blip from flipping the icon
}

/// One non-blocking TCP connect to a public anycast address: it succeeds wherever any traffic leaves the
/// machine at all, no HTTP, no DNS, nothing for a firewall to mistake. At most two addresses, 0.9 s each.
unsafe fn probe_once() -> bool {
    use windows_sys::Win32::Networking::WinSock::*;
    static STARTED: std::sync::Once = std::sync::Once::new();
    static OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    STARTED.call_once(|| {
        let mut d: WSADATA = zeroed();
        OK.store(unsafe { WSAStartup(0x0202, &mut d) == 0 }, Relaxed);
    });
    if !OK.load(Relaxed) {
        return false;
    }
    for ip in [0x0101_0101u32, 0x0808_0808] {
        // 1.1.1.1 and 8.8.8.8 (already network byte order)
        let s = socket(AF_INET as i32, SOCK_STREAM, IPPROTO_TCP);
        if s == INVALID_SOCKET {
            return false;
        }
        let mut nb: u32 = 1;
        ioctlsocket(s, FIONBIO, &mut nb);
        let mut sin: SOCKADDR_IN = zeroed();
        sin.sin_family = AF_INET; // ADDRESS_FAMILY: already u16
        sin.sin_port = 443u16.to_be();
        sin.sin_addr.S_un.S_addr = ip;
        let r = connect(s, &sin as *const SOCKADDR_IN as *const SOCKADDR, size_of::<SOCKADDR_IN>() as i32);
        let mut ok = r == 0;
        if r == SOCKET_ERROR && WSAGetLastError() == WSAEWOULDBLOCK {
            let (mut w, mut e): (FD_SET, FD_SET) = (zeroed(), zeroed());
            (w.fd_count, e.fd_count) = (1, 1);
            w.fd_array[0] = s;
            e.fd_array[0] = s;
            let tv = TIMEVAL { tv_sec: 0, tv_usec: 900_000 };
            let n = select(0, null_mut(), &mut w, &mut e, &tv);
            ok = n > 0 && w.fd_count > 0 && e.fd_count == 0; // writable and not failed: the connect went through
        }
        closesocket(s);
        if ok {
            return true;
        }
    }
    false
}

/// The probe thread: while the hint is dark, ask the internet itself — the first probe lands within a couple
/// of seconds so a wrong verdict is corrected at once, and while the hint stays dark the probes back off to
/// one every 30 s, so a dark hint costs the network at most two light TCP connects a minute. A "yes" lands
/// in PROBE_YES; the bar's next status read picks it up there, and the icon turns honest at once. While Windows
/// reports online the thread sleeps without waking up at all.
fn start_probe() {
    if PROBE_STARTED.swap(true, Relaxed) {
        return;
    }
    let started = crate::shared::spawn(|| {
        let (lock, wake) = &PROBE_WANTED;
        let mut wait = 2u64; // seconds until the next probe; grows while the hint stays dark
        loop {
            let mut wanted = lock.lock().unwrap_or_else(|e| e.into_inner());
            while !*wanted {
                wait = 2;
                wanted = wake.wait(wanted).unwrap_or_else(|e| e.into_inner());
            }
            drop(wanted);
            std::thread::sleep(std::time::Duration::from_secs(wait));
            if !*lock.lock().unwrap_or_else(|e| e.into_inner()) {
                wait = 2; // the hint says online: nothing to ask; the next dark spell probes close again
                continue;
            }
            if unsafe { probe_once() } {
                PROBE_YES.store(unix_ms(), Relaxed);
            }
            wait = match wait {
                2 => 15,  // first verdict is in: settle toward a 30 s cadence
                _ => 30,
            };
        }
    });
    if !started {
        PROBE_STARTED.store(false, Relaxed);
    }
}

/// Tells the probe whether there is something to ask. Its thread starts the first time there is.
fn set_probe_wanted(wanted: bool) {
    *PROBE_WANTED.0.lock().unwrap_or_else(|e| e.into_inner()) = wanted;
    if wanted {
        start_probe();
        PROBE_WANTED.1.notify_one();
    }
}

/// The signal of a connected adapter, 0 to 100, read in a way that asks for no location permission.
unsafe fn signal_quality(h: HANDLE, guid: &windows_sys::core::GUID) -> Option<i32> {
    let (opcode, offset) = quality::request(yrust_common::windows_build());
    let (mut size, mut data) = (0u32, null_mut());
    if WlanQueryInterface(h, guid, opcode, null(), &mut size, &mut data, null_mut()) != 0 || data.is_null() {
        return None;
    }
    let quality = quality::decode(data.cast(), size as usize, offset);
    WlanFreeMemory(data);
    quality
}

/// Asks Windows about the network again, on a worker: the WLAN service takes 6 to 26 ms, a dropped frame on the bar's own
/// thread. `show_wifi` takes the answer. Only the first reading is waited for: the bar must not start with a crossed-out icon.
pub(crate) fn read_wifi() {
    fn read() {
        let net = unsafe { ask_network() };
        *READ.lock().unwrap() = Some(net);
    }
    let first = READ.lock().unwrap().is_none();
    if first { read(); } else { crate::shared::spawn_one(&READING, read); }
    show_wifi();
}

/// Gives the last answer to the icon and the panels.
pub(crate) fn show_wifi() {
    if let Some((wifi, inet, wired)) = *READ.lock().unwrap() {
        WIFI.set(wifi);
        INET.set(inet);
        WIRED.set(wired);
    }
}

unsafe fn ask_network() -> (i32, bool, bool) {
    let mut h: HANDLE = WLAN.load(Relaxed) as HANDLE;
    let mut q = -1;
    if h.is_null() {
        let mut ver = 0u32;
        if !yrust_common::wlan_api() || WlanOpenHandle(2, null(), &mut ver, &mut h) != 0 {
            h = null_mut();
            HAS_WLAN.store(0, Relaxed);
        }
        WLAN.store(h as usize, Relaxed);
    }
    if !h.is_null() {
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
        if WlanEnumInterfaces(h, null(), &mut list) != 0 {
            WlanCloseHandle(h, null()); // stale handle (service restarted): reopen next time
            WLAN.store(0, Relaxed);
        } else {
            let l = &*list;
            HAS_WLAN.store(if l.dwNumberOfItems > 0 { 1 } else { 0 }, Relaxed);
            for i in 0..l.dwNumberOfItems as usize {
                let ifc = &*l.InterfaceInfo.as_ptr().add(i);
                if ifc.isState == wlan_interface_state_connected {
                    q = quality::connected(q, signal_quality(h, &ifc.InterfaceGuid));
                }
            }
            WlanFreeMemory(list as *const _);
        }
    }
    // Windows' own verdict (the same one its tray icon shows): a connection without internet is not "online"
    use windows_sys::Win32::{Foundation::FARPROC, Networking::WinSock::{NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintConstrainedInternetAccess, NetworkConnectivityLevelHintInternetAccess}};
    type Hint = unsafe extern "system" fn(*mut NL_NETWORK_CONNECTIVITY_HINT) -> u32;
    // looked up at run time: before Windows 10 2004 a static import stops the whole bar from loading (#318)
    static HINT: std::sync::OnceLock<FARPROC> = std::sync::OnceLock::new();
    let get = *HINT.get_or_init(|| GetProcAddress(LoadLibraryW(wide("iphlpapi.dll").as_ptr()), c"GetNetworkConnectivityHint".as_ptr().cast()));
    let mut hint: NL_NETWORK_CONNECTIVITY_HINT = zeroed();
    // a failed call (old Windows) counts as online: never show "no internet" on a guess
    let hint_online = get.is_none_or(|f| std::mem::transmute::<_, Hint>(f)(&mut hint) != 0) || {
        let lvl = hint.ConnectivityLevel;
        lvl == NetworkConnectivityLevelHintInternetAccess || lvl == NetworkConnectivityLevelHintConstrainedInternetAccess
    };
    // the hint is Windows' own probe's verdict; while it is dark, our socket probe asks the internet itself,
    // so a verdict that is wrong or late does not hang on the icon (see the probe above)
    set_probe_wanted(!hint_online);
    (q, hint_online || probe_online(), wired_in_use())
}

/// What the network icon shows: the connection in use (see `link`).
pub(crate) fn net() -> Link {
    link(WIFI.get(), INET.get(), WIRED.get())
}

/// True when a physical non-Wi-Fi adapter carries the default route; a VPN must not override the Wi-Fi reading.
/// A cable in use still outranks connected Wi-Fi (#555).
fn wired_in_use() -> bool {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetBestInterface, GetIfEntry2, IF_TYPE_IEEE80211, MIB_IF_ROW2};
    let mut idx = 0u32;
    // no route at all: keep the Wi-Fi reading rather than claim a cable
    if unsafe { GetBestInterface(0, &mut idx) } != 0 { return false; }
    let mut row = MIB_IF_ROW2 { InterfaceIndex: idx, ..Default::default() };
    unsafe { GetIfEntry2(&mut row) == 0 && wired_route(row.Type == IF_TYPE_IEEE80211, row.InterfaceAndOperStatusFlags._bitfield & 1 != 0) }
}

/// Wi-Fi arcs lit for a signal of `q` percent: 1..3.
pub(crate) fn arcs_lit(q: i32) -> i32 {
    if q >= 67 { 3 } else if q >= 34 { 2 } else { 1 }
}

/// The Wi-Fi symbol drawn with anti-aliased arcs: `lit` of the 3 arcs in `on`, the rest in `off`, centered on (cx, cy),
/// `s` px tall. `mark`: 0 none, 1 a cross (not connected), 2 an exclamation mark (connected, no internet).
pub(crate) unsafe fn wifi_glyph(dc: HDC, cx: i32, cy: i32, s: i32, lit: i32, on: u32, off: u32, mark: u8) {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let argb = |c: u32| 0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255);
    let pen = |c: u32, w: f32| {
        let mut p: *mut GpPen = null_mut();
        GdipCreatePen1(argb(c), w, UnitPixel, &mut p);
        GdipSetPenStartCap(p, LineCapRound);
        GdipSetPenEndCap(p, LineCapRound);
        p
    };
    let (sf, w) = (s as f32, (s as f32 * 0.12).max(1.6));
    let (bx, by) = (cx as f32, cy as f32 + sf * 0.36); // the point the arcs radiate from
    for i in 0..3 {
        let r = sf * (0.30 + 0.25 * i as f32);
        let p = pen(if i < lit { on } else { off }, w);
        GdipDrawArc(g, p, bx - r, by - r, 2.0 * r, 2.0 * r, 225.0, 90.0);
        GdipDeletePen(p);
    }
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb(if lit > 0 { on } else { off }), &mut br);
    GdipFillEllipse(g, br as *mut GpBrush, bx - w * 0.9, by - w * 0.9, w * 1.8, w * 1.8);
    GdipDeleteBrush(br as *mut GpBrush);
    // the mark sits at the lower right, on a cut-out of the background so it stays readable over the arcs
    let (mx, my, mr) = (bx + sf * 0.42, by - sf * 0.08, sf * 0.26);
    if mark > 0 {
        let mut bg: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(argb(pal().bg), &mut bg);
        GdipFillEllipse(g, bg as *mut GpBrush, mx - mr, my - mr, 2.0 * mr, 2.0 * mr);
        GdipDeleteBrush(bg as *mut GpBrush);
        let c = if mark == 1 { on } else { WARN };
        let p = pen(c, (w * 0.8).max(1.4));
        let d = mr * 0.5;
        if mark == 1 {
            GdipDrawLine(g, p, mx - d, my - d, mx + d, my + d);
            GdipDrawLine(g, p, mx + d, my - d, mx - d, my + d);
        } else {
            GdipDrawLine(g, p, mx, my - d * 1.2, mx, my + d * 0.2);
            GdipDrawLine(g, p, mx, my + d * 0.95, mx, my + d * 1.0);
        }
        GdipDeletePen(p);
    }
    GdipDeleteGraphics(g);
}

/// Hover key of the tray chevron's turn.
pub(crate) const TF_KEY: i32 = -13;

/// A chevron of half-width `s` around (cx, cy), drawn with round line ends; `deg` 0 points up, 180 down.
pub(crate) unsafe fn chevron(dc: HDC, cx: i32, cy: i32, s: i32, deg: f32, c: u32) {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let mut p: *mut GpPen = null_mut();
    GdipCreatePen1(0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255), (s as f32 * 0.32).max(1.4), UnitPixel, &mut p);
    GdipSetPenStartCap(p, LineCapRound);
    GdipSetPenEndCap(p, LineCapRound);
    let (sn, cs) = deg.to_radians().sin_cos();
    let pt = |x: f32, y: f32| (cx as f32 + x * cs - y * sn, cy as f32 + x * sn + y * cs);
    let (sf, h) = (s as f32, s as f32 * 0.5);
    let (a, b, d) = (pt(-sf, h), pt(0.0, -h), pt(sf, h));
    GdipDrawLine(g, p, a.0, a.1, b.0, b.1);
    GdipDrawLine(g, p, b.0, b.1, d.0, d.1);
    GdipDeletePen(p);
    GdipDeleteGraphics(g);
}

/// The network icon of the bar and the panels, for the current state.
pub(crate) unsafe fn net_icon(dc: HDC, cx: i32, cy: i32, s: i32, f_glyph: HFONT) {
    let (on, off) = (pal().text, mix(pal().dim, pal().bg, 0.45));
    match net() {
        Link::Wifi(q) => wifi_glyph(dc, cx, cy, s, arcs_lit(q), on, off, 0),
        Link::NoInternet(q) => wifi_glyph(dc, cx, cy, s, arcs_lit(q), mix(on, pal().bg, 0.3), off, 2),
        Link::Offline => wifi_glyph(dc, cx, cy, s, 0, on, mix(pal().dim, pal().bg, 0.2), 1),
        Link::Cable => {
            SelectObject(dc, f_glyph);
            text(dc, "\u{E839}", RECT { left: cx - s, top: cy - s, right: cx + s, bottom: cy + s }, on, DT_CENTER);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::mute_after_step;

    #[test]
    fn a_step_down_keeps_the_mute_and_a_step_up_ends_it() {
        assert!(mute_after_step(40, -2, true));
        assert!(!mute_after_step(40, 2, true));
        assert!(!mute_after_step(40, -2, false));
        assert!(mute_after_step(0, -2, false)); // silent at 0: some drivers still play there (#340)
    }
}
