//! topbar flyouts: the Wi-Fi networks that can be named without the location permission (Windows 11 24H2 answers "access
//! denied" to a desktop app that asks for the networks in range): the current one, from the Network List Manager, and the
//! saved ones. How strong they are is unknown then: `q` is -1.
use super::*;

/// The saved networks of the adapter `g`, the connected one first.
pub(super) unsafe fn networks(h: HANDLE, g: &windows_sys::core::GUID) -> Vec<Net> {
    let current = current_name(g);
    let mut out: Vec<Net> = vec![];
    let mut list: *mut WLAN_PROFILE_INFO_LIST = null_mut();
    if WlanGetProfileList(h, g, null(), &mut list) == 0 && !list.is_null() {
        let l = &*list;
        for i in 0..l.dwNumberOfItems as usize {
            let p = &*l.ProfileInfo.as_ptr().add(i);
            let end = p.strProfileName.iter().position(|&c| c == 0).unwrap_or(p.strProfileName.len());
            let name = String::from_utf16_lossy(&p.strProfileName[..end]);
            if name.is_empty() {
                continue;
            }
            let (auth, secure) = profile_auth(h, g, &name);
            out.push(row(name, current.as_deref(), auth, secure, *g));
        }
        WlanFreeMemory(list as *const _);
    }
    if let Some(name) = current.filter(|c| !out.iter().any(|n| n.ssid == *c)) {
        let on = name.clone();
        out.push(row(name, Some(&on), 7, true, *g));
    }
    out.sort_by_key(|n| !n.connected);
    out
}

fn row(name: String, current: Option<&str>, auth: i32, secure: bool, g: windows_sys::core::GUID) -> Net {
    Net { raw: name.as_bytes().to_vec(), q: -1, secure, connected: current == Some(name.as_str()), auth, g, profile: Some(name.clone()), ssid: name }
}

/// The name of the network the adapter `g` is connected to, as `Get-NetConnectionProfile` reads it.
unsafe fn current_name(g: &windows_sys::core::GUID) -> Option<String> {
    use windows::Win32::{Networking::NetworkListManager::*, System::Com::*};
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let nlm: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok()?;
    let conns = nlm.GetNetworkConnections().ok()?;
    loop {
        let mut one = [None];
        let mut n = 0u32;
        if conns.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
            return None;
        }
        let c = one[0].take()?;
        let here = c.GetAdapterId().is_ok_and(|id| (id.data1, id.data2, id.data3, id.data4) == (g.data1, g.data2, g.data3, g.data4));
        if here && c.GetConnectivity().is_ok_and(|cn| cn.0 != 0) {
            return c.GetNetwork().ok()?.GetName().ok().map(|b| b.to_string());
        }
    }
}

/// `(auth algorithm, secured)` of a saved network, from its profile (the key in it stays encrypted).
unsafe fn profile_auth(h: HANDLE, g: &windows_sys::core::GUID, name: &str) -> (i32, bool) {
    let name = wide(name);
    let mut xml = null_mut();
    if WlanGetProfile(h, g, name.as_ptr(), null(), &mut xml, null_mut(), null_mut()) != 0 || xml.is_null() {
        return (7, true);
    }
    let len = (0..).take_while(|&i| *xml.add(i) != 0).count();
    let text = String::from_utf16_lossy(std::slice::from_raw_parts(xml, len));
    WlanFreeMemory(xml as *const _);
    auth_from_xml(&text)
}

/// A profile XML tag's text (first occurrence), or "".
fn xml_tag<'a>(xml: &'a str, tag: &str) -> &'a str {
    let rest = xml.split_once(&format!("<{tag}>")).map_or("", |(_, rest)| rest);
    rest.split_once(&format!("</{tag}>")).map_or("", |(text, _)| text)
}

/// `(auth algorithm, secured)` from a profile XML; unknowns read as WPA2-Personal.
fn auth_from_xml(xml: &str) -> (i32, bool) {
    match xml_tag(xml, "authentication") {
        "open" => (1, false),
        "WPAPSK" => (4, true),
        "WPA3SAE" => (9, true),
        "" if xml_tag(xml, "encryption") == "none" => (1, false),
        _ => (7, true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_security_of_a_saved_network_is_read_from_its_profile() {
        assert_eq!(auth_from_xml("<x><authentication>WPA2PSK</authentication><encryption>AES</encryption></x>"), (7, true));
        assert_eq!(auth_from_xml("<authentication>open</authentication><encryption>none</encryption>"), (1, false));
        assert_eq!(auth_from_xml("<authentication>WPA3SAE</authentication>"), (9, true));
        assert_eq!(auth_from_xml("<authentication>WPAPSK</authentication>"), (4, true));
        assert_eq!(auth_from_xml("<encryption>none</encryption>"), (1, false));
        assert_eq!(auth_from_xml(""), (7, true));
    }

    #[test]
    fn the_connected_network_is_marked_and_its_signal_stays_unknown() {
        let g: windows_sys::core::GUID = unsafe { zeroed() };
        let on = row("Home".into(), Some("Home"), 7, true, g);
        assert!(on.connected && on.q == -1 && on.profile.as_deref() == Some("Home"));
        assert!(!row("Home".into(), Some("Work"), 7, true, g).connected && !row("Home".into(), None, 7, true, g).connected);
    }
}
