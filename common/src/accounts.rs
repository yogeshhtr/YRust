//! The PC's accounts: YRust is installed once, and each account that signs in gets it.
use crate::reg;
use std::path::PathBuf;

const PROFILES: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";

/// A person's account (local, domain or Microsoft Entra), not SYSTEM or a service.
pub fn is_person(sid: &str) -> bool {
    reg::valid_sid(sid) && (sid.starts_with("S-1-5-21-") || sid.starts_with("S-1-12-1-"))
}

/// (SID, profile folder) of everybody who has signed in to this PC.
pub fn profiles() -> Vec<(String, PathBuf)> {
    reg::subkeys(PROFILES).into_iter().filter(|s| is_person(s)).filter_map(|s| {
        let dir = PathBuf::from(reg::get_text(&format!(r"{PROFILES}\{s}"), "ProfileImagePath")?);
        dir.is_dir().then_some((s, dir))
    }).collect()
}

/// Accounts other than `me` that are signed in now (their registry is loaded).
pub fn others_signed_in(me: &str) -> Vec<String> {
    reg::subkeys("HKU").into_iter().filter(|s| is_person(s) && s != me).collect()
}

/// The SID of the account this process runs as.
pub fn own_sid() -> Option<String> {
    use windows_sys::Win32::{Foundation::{CloseHandle, LocalFree}, Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser}, System::Threading::{GetCurrentProcess, OpenProcessToken}};
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut buf = [0u64; 32]; // TOKEN_USER and the longest SID (68 bytes), aligned
        let mut len = 0;
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), size_of_val(&buf) as u32, &mut len);
        CloseHandle(token);
        let mut text = std::ptr::null_mut();
        if ok == 0 || ConvertSidToStringSidW((*(buf.as_ptr() as *const TOKEN_USER)).User.Sid, &mut text) == 0 {
            return None;
        }
        let n = (0..).take_while(|&i| *text.add(i) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        LocalFree(text.cast());
        Some(sid)
    }
}

#[link(name = "secur32")]
unsafe extern "system" {
    fn GetUserNameExW(format: i32, name: *mut u16, len: *mut u32) -> u8;
}

/// "Ada Lovelace", or the user name for an account without a full name. Not `USERNAME`: for a Microsoft account Windows cuts
/// that to the first five letters of the e-mail address. Asked once.
pub fn display_name() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let user = std::env::var("USERNAME").unwrap_or_default();
        pick([sign_in_name(), local_full_name(&user)], user)
    })
}

/// The first name that says something.
fn pick(full: [Option<String>; 2], user: String) -> String {
    full.into_iter().flatten().map(|n| n.trim().to_string()).find(|n| !n.is_empty()).unwrap_or(user)
}

fn sign_in_name() -> Option<String> {
    let mut b = [0u16; 256];
    let mut n = b.len() as u32;
    let ok = unsafe { GetUserNameExW(3 /* NameDisplay */, b.as_mut_ptr(), &mut n) } != 0;
    ok.then(|| String::from_utf16_lossy(&b[..(n as usize).min(b.len())]))
}

/// The full name in this PC's user list: `GetUserNameExW` promises one for domain accounts only.
fn local_full_name(user: &str) -> Option<String> {
    use windows_sys::Win32::NetworkManagement::NetManagement::{NetApiBufferFree, NetUserGetInfo, USER_INFO_10};
    if user.is_empty() {
        return None;
    }
    let user: Vec<u16> = user.encode_utf16().chain([0]).collect();
    let mut info: *mut u8 = std::ptr::null_mut();
    unsafe {
        let found = NetUserGetInfo(std::ptr::null(), user.as_ptr(), 10, &mut info) == 0 && !info.is_null();
        let name = found.then(|| (*info.cast::<USER_INFO_10>()).usri10_full_name).filter(|p| !p.is_null()).map(|p| {
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
        });
        if !info.is_null() {
            NetApiBufferFree(info.cast());
        }
        name
    }
}

/// The installing account's tasks have the plain name, everybody else's carry their SID.
pub fn task_name(task: &str, sid: &str) -> String {
    format!("{task}-{sid}")
}

/// Starts this account's own copy of one of the installer's tasks.
pub fn run_task(task: &str) -> std::io::Result<std::process::ExitStatus> {
    use std::os::windows::process::CommandExt;
    let run = |name: &str| std::process::Command::new(crate::launch::system_program("schtasks")).args(["/run", "/tn", name]).creation_flags(0x0800_0000).status();
    match own_sid().map(|s| run(&task_name(task, &s))) {
        Some(Ok(s)) if s.success() => Ok(s),
        _ => run(task),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_are_told_from_services() {
        assert!(is_person("S-1-5-21-1-2-3-1001") && is_person("S-1-12-1-1-2-3-4"));
        assert!(!is_person("S-1-5-18") && !is_person("S-1-5-21-1-2-3-1001_Classes") && !is_person("S-1-5-21-1-2-3-1001.bak"));
    }

    #[test]
    fn the_full_name_wins_over_the_short_user_name() {
        let s = |t: &str| Some(t.to_string());
        assert_eq!(pick([s("Ada Lovelace"), s("Other")], "adalo".into()), "Ada Lovelace");
        assert_eq!(pick([None, s(" Ada Lovelace ")], "adalo".into()), "Ada Lovelace");
        assert_eq!(pick([s(" "), s("")], "adalo".into()), "adalo");
        assert_eq!(pick([None, None], "adalo".into()), "adalo");
        assert_eq!(local_full_name(""), None);
    }

    #[test]
    fn this_account_has_a_sid() {
        assert!(own_sid().is_some_and(|s| reg::valid_sid(&s)));
    }
}
