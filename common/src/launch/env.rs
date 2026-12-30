//! Changed environment variables, taken by the programs that start others.

/// For the window procedure of a program that starts others: Windows says with `WM_SETTINGCHANGE` that somebody changed the
/// variables (`PATH`), and Explorer takes them for what it starts from then on. So does this.
/// Not with administrator rights: what an elevated program starts gets a fresh environment anyway.
///
/// # Safety
/// `lp` is the one the message came with.
pub unsafe fn refresh_env(msg: u32, lp: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_SETTINGCHANGE;
    if msg == WM_SETTINGCHANGE && lp != 0 && unsafe { is_text(lp as *const u16, "Environment") } && !super::elevated() {
        take_fresh();
    }
}

/// Reads no further than the first difference, so never past the end of `s`.
unsafe fn is_text(s: *const u16, text: &str) -> bool {
    text.encode_utf16().chain([0]).enumerate().all(|(i, c)| unsafe { *s.add(i) } == c)
}

// shortcut: a variable that was deleted stays until the program restarts
fn take_fresh() {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        Security::{TOKEN_DUPLICATE, TOKEN_QUERY},
        System::{
            Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock},
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    };
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut token) == 0 {
            return;
        }
        let mut block = std::ptr::null_mut();
        if CreateEnvironmentBlock(&mut block, token, 0) != 0 {
            let mut at = block as *const u16;
            while *at != 0 {
                let line = std::slice::from_raw_parts(at, (0..).take_while(|&i| *at.add(i) != 0).count());
                if let Some((name, value)) = variable(line) {
                    std::env::set_var(name, value);
                }
                at = at.add(line.len() + 1);
            }
            DestroyEnvironmentBlock(block);
        }
        CloseHandle(token);
    }
}

/// `NAME=value`. The hidden `=C:=C:\folder` of a console is not a variable.
fn variable(line: &[u16]) -> Option<(std::ffi::OsString, std::ffi::OsString)> {
    use std::os::windows::ffi::OsStringExt;
    let eq = line.iter().position(|&c| c == b'=' as u16).filter(|&i| i > 0)?;
    Some((OsStringExt::from_wide(&line[..eq]), OsStringExt::from_wide(&line[eq + 1..])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_the_block_is_split_at_the_first_equals_sign() {
        let split = |s: &str| variable(&s.encode_utf16().collect::<Vec<_>>());
        assert_eq!(split("A=b=c"), Some(("A".into(), "b=c".into())));
        assert_eq!(split("EMPTY="), Some(("EMPTY".into(), "".into())));
        assert_eq!(split(r"=C:=C:\x"), None);
        assert_eq!(split("nothing"), None);
    }

    #[test]
    fn only_the_whole_word_means_the_variables() {
        let is = |s: &str| unsafe { is_text(s.encode_utf16().chain([0]).collect::<Vec<_>>().as_ptr(), "Environment") };
        assert!(is("Environment"));
        for other in ["", "Env", "EnvironmentX", "Policy"] {
            assert!(!is(other), "{other}");
        }
    }
}
