//! Code shared by the YRust programs: the language switch (`t!`, `tf!`, `lang!`, `en!`), the NTFS MFT reader, Win+D.
//! Use it with `#[macro_use] extern crate yrust_common;` at the crate root.
//!
//! YRust is in English only. The texts keep their translations in the source (they make merges from WinRust simple), but
//! `lang()` is a constant, so the compiler leaves every other language out of the programs.
use std::path::PathBuf;

pub mod about;
pub mod accounts;
#[cfg(feature = "audio")]
pub mod audio;
pub mod apps;
pub mod assoc;
pub mod bar_displays;
pub mod crash;
pub mod desktop;
#[cfg(feature = "dwrite")]
pub mod dwrite;
pub mod eco;
pub mod fg;
pub mod files;
pub mod icons;
pub mod install;
pub mod journal;
pub mod launch;
pub mod live_wallpaper;
pub mod mem;
pub mod mft;
pub mod mft_runs;
pub mod frames;
pub mod motion;
pub mod msg;
pub mod photo_order; // the order of a folder, from Explorer to the photo viewer
pub mod place;
pub mod policy;
pub mod power;
pub mod proc;
#[cfg(feature = "radios")]
pub mod radios;
pub mod reg;
pub mod content;
pub mod extract;
pub mod search;
pub mod settings;
pub mod shortcuts;
pub mod startup;
pub mod store;
pub mod style;
pub mod tables;
pub mod touch;
pub mod tweaks;
pub mod usage;
pub mod utf16;
pub mod svc;
pub mod wallpaper;
pub mod window_list;

/// Console programs print the UI language, and Rust writes UTF-8: a console decodes those bytes with its output code page,
/// which is 936 on a Chinese Windows, so every non-ASCII line would come out as noise. Switch this window's output code
/// page to UTF-8. A pipe or a file is left alone: another program reads those bytes as UTF-8 anyway (rtaskmgr reads rs-du).
pub fn utf8_console() {
    use windows_sys::Win32::System::Console::{GetConsoleMode, GetStdHandle, SetConsoleOutputCP, STD_OUTPUT_HANDLE};
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0u32;
        if !h.is_null() && h != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE && GetConsoleMode(h, &mut mode) != 0 {
            SetConsoleOutputCP(65001);
        }
    }
}

/// wlanapi.dll exists. Windows Server without the Wireless LAN Service feature has none; topbar and rust-settings load it
/// only on first use (/DELAYLOAD in their build.rs) so they start there anyway (#390). Ask this before any Wlan* call:
/// a delay-loaded call into a missing DLL ends the process.
pub fn wlan_api() -> bool {
    static OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OK.get_or_init(|| {
        use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
        let name: Vec<u16> = "wlanapi.dll".encode_utf16().chain([0]).collect();
        !unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_null() // stays loaded for the delay-load stubs
    })
}

/// The installed rust-explorer.
pub fn file_manager() -> Option<PathBuf> {
    Some(PathBuf::from(launch::program_files_dir()).join(r"rust-explorer\rust-explorer.exe")).filter(|p| p.is_file())
}

/// Redirect Windows Explorer entry points only while the replacement is enabled.
pub fn replacement_file_manager() -> Option<PathBuf> {
    (reg::get_dword(r"HKCU\Software\rs-shell", "ReplaceExplorer") == Some(1)).then(file_manager).flatten()
}

/// "Show in folder": opens `path`'s folder with the file selected in the installed rust-explorer, else in Windows Explorer.
pub fn reveal(path: &str) {
    use std::{os::windows::process::CommandExt, process::Command};
    let _ = match file_manager() {
        Some(rx) => Command::new(rx).raw_arg(format!("/select,\"{path}\"")).spawn(),
        None => Command::new(launch::system_program("explorer.exe")).raw_arg(format!("/select,\"{path}\"")).spawn(),
    };
}

pub const THIS_PC: &str = "shell:MyComputerFolder";

pub fn is_this_pc_address(address: &str) -> bool {
    [THIS_PC, "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"]
        .iter().any(|known| address.eq_ignore_ascii_case(known))
}

pub const RECYCLE_BIN: &str = "shell:RecycleBinFolder";

/// The address rust-explorer opens itself for one of Windows' special folders: This PC (also for Explorer's Home and Quick
/// access pages, which it has none of) and the Recycle Bin. None for the rest, such as Control Panel.
pub fn special_folder(address: &str) -> Option<&'static str> {
    let is = |known: &[&str]| known.iter().any(|k| address.eq_ignore_ascii_case(k) || address.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("shell:")) && address[6..].eq_ignore_ascii_case(k));
    if is_this_pc_address(address) || is(&["::{F874310E-B6B7-47DC-BC84-B9E6B38F5903}", "::{679F85CB-0220-4080-B29B-5540CC05AAB6}"]) {
        Some(THIS_PC)
    } else if is(&[RECYCLE_BIN, "::{645FF040-5081-101B-9F08-00AA002F954E}"]) {
        Some(RECYCLE_BIN)
    } else {
        None
    }
}

/// Opens a special folder in the active replacement; false for other addresses.
pub fn open_special_folder(address: &str) -> bool {
    special_folder(address).is_some_and(|a| replacement_file_manager().is_some_and(|exe| launch::executable_args(&exe, &[a])))
}

#[test]
fn special_folders_have_one_address_each() {
    for bin in ["shell:recyclebinfolder", "::{645ff040-5081-101b-9f08-00aa002f954e}", "shell:::{645FF040-5081-101B-9F08-00AA002F954E}"] {
        assert_eq!(special_folder(bin), Some(RECYCLE_BIN));
    }
    assert_eq!(special_folder("shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"), Some(THIS_PC));
    assert_eq!(special_folder("::{F874310E-B6B7-47DC-BC84-B9E6B38F5903}"), Some(THIS_PC));
    for other in ["shell:ControlPanelFolder", "shell:", "", r"C:\Корзина", "ms-settings:"] {
        assert_eq!(special_folder(other), None);
    }
}

/// The languages the `t!` / `tf!` arms are named after. Only English is ever shown (`lang`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Ru,
    Ja,
    Pt,
    Zh,
    /// Czech: texts without `cs:` show the English one (#259).
    Cs,
    Es,
    De,
    Fr,
    Tr,
    ZhTw,
    Ko,
    Uk,
}

/// The language of the interface: always English. In code that has unit tests use `lang!()` instead: it is always Russian under `cargo test`.
#[inline(always)]
pub const fn lang() -> Lang {
    Lang::En
}

/// The Windows build number (19045 = Windows 10 22H2, 22000 and up = Windows 11), read once. 0 if the registry will not say.
pub fn windows_build() -> u32 {
    static BUILD: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *BUILD.get_or_init(|| reg::get_text(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber").and_then(|s| s.trim().parse().ok()).unwrap_or(0))
}

/// Windows 11 or later: the taskbar moved its buttons to the middle there.
pub fn win11() -> bool {
    windows_build() >= 22000
}

#[test]
fn the_build_number_is_read() {
    // any Windows these programs run on is 10 or later; 0 would mean the registry read broke
    assert!(windows_build() >= 10240, "{}", windows_build());
    assert_eq!(win11(), windows_build() >= 22000);
}

/// `lang!()`: the current `Lang`. `cfg!(test)` is checked in the calling crate, so its unit tests keep their Russian expectations.
#[macro_export]
macro_rules! lang {
    () => {
        if cfg!(test) { $crate::Lang::Ru } else { $crate::lang() }
    };
}

/// `en!()`: true for English only.
#[macro_export]
macro_rules! en {
    () => {
        $crate::lang!() == $crate::Lang::En
    };
}

/// `dot!()`: true where the decimal separator is a dot (English, Japanese, Chinese); Russian and Portuguese use a comma.
#[macro_export]
macro_rules! dot {
    () => {
        matches!($crate::lang!(), $crate::Lang::En | $crate::Lang::Ja | $crate::Lang::Zh | $crate::Lang::ZhTw | $crate::Lang::Ko)
    };
}

/// `t!("русский", "english", ja: "日本語", pt: "português", ..)`: a text in the current language. The named arms are
/// optional, in any order; a language without its arm shows the English text.
#[macro_export]
macro_rules! t {
    ($ru:expr, $en:expr $(, $k:ident : $v:expr)* $(,)?) => {{
        let l = $crate::lang!();
        #[allow(clippy::never_loop)]
        'text: loop {
            $( if l == $crate::__lang!($k) { break 'text $v; } )*
            break 'text if l == $crate::Lang::Ru { $ru } else { $en };
        }
    }};
}

/// `tf!("русский {}", "english {}", ja: "日本語 {}", .., args...)`: format! in the current language (all templates are
/// checked at compile time). A language without its arm uses the English one.
#[macro_export]
macro_rules! tf {
    // collect the named arms one by one (a repetition cannot be followed by the format arguments)
    (@arms $ru:literal $en:literal [$($acc:tt)*] , $k:ident : $v:literal $($rest:tt)*) => {
        $crate::tf!(@arms $ru $en [$($acc)* ($k $v)] $($rest)*)
    };
    (@arms $ru:literal $en:literal $arms:tt $($args:tt)*) => {
        $crate::tf!(@pick $ru $en $arms [$($args)*])
    };
    // the arguments travel as one tree, so that each arm can repeat them
    (@pick $ru:literal $en:literal [$(($k:ident $v:literal))*] $args:tt) => {{
        let l = $crate::lang!();
        #[allow(clippy::never_loop)]
        'text: loop {
            $( if l == $crate::__lang!($k) { break 'text $crate::tf!(@fmt $v $args); } )*
            break 'text if l == $crate::Lang::Ru { $crate::tf!(@fmt $ru $args) } else { $crate::tf!(@fmt $en $args) };
        }
    }};
    (@fmt $f:literal [$(, $a:expr)* $(,)?]) => {
        format!($f $(, $a)*)
    };
    ($ru:literal, $en:literal $($rest:tt)*) => {
        $crate::tf!(@arms $ru $en [] $($rest)*)
    };
}

/// The language a `t!`/`tf!` arm is named after.
#[doc(hidden)]
#[macro_export]
macro_rules! __lang {
    (ja) => { $crate::Lang::Ja };
    (pt) => { $crate::Lang::Pt };
    (zh) => { $crate::Lang::Zh };
    (cs) => { $crate::Lang::Cs };
    (tw) => { $crate::Lang::ZhTw };
    (ko) => { $crate::Lang::Ko };
    (tr) => { $crate::Lang::Tr };
    (fr) => { $crate::Lang::Fr };
    (de) => { $crate::Lang::De };
    (es) => { $crate::Lang::Es };
    (uk) => { $crate::Lang::Uk };
}

#[cfg(test)]
mod tests {
    #[test]
    fn tests_run_in_russian() {
        assert_eq!(t!("да", "yes"), "да");
        assert_eq!(tf!("{} шт", "{} pcs", 3), "3 шт");
        assert_eq!(t!("да", "yes", ja: "はい", pt: "sim", zh: "是", uk: "так"), "да");
        assert_eq!(tf!("{} шт", "{} pcs", ja: "{} 個", pt: "{} un.", zh: "{} 个", uk: "{} шт", 3), "3 шт");
    }

    fn known_folder_program_files() -> String {
        use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath}};
        let mut p: *mut u16 = std::ptr::null_mut();
        assert_eq!(unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, std::ptr::null_mut(), &mut p) }, 0);
        assert!(!p.is_null());
        let n = unsafe { (0..).take_while(|&i| *p.add(i) != 0).count() };
        let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) });
        unsafe { CoTaskMemFree(p as *mut _) };
        s
    }

    fn known_folder_program_data() -> String {
        use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_ProgramData, SHGetKnownFolderPath}};
        let mut p: *mut u16 = std::ptr::null_mut();
        assert_eq!(unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramData, 0, std::ptr::null_mut(), &mut p) }, 0);
        assert!(!p.is_null());
        let n = unsafe { (0..).take_while(|&i| *p.add(i) != 0).count() };
        let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) });
        unsafe { CoTaskMemFree(p as *mut _) };
        s
    }

    #[test]
    fn system_folders_ignore_bogus_environment() {
        let root = std::env::temp_dir().join(format!("yrust-system-folders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bogus_pf = root.join("ProgramFiles");
        let bogus_pd = root.join("ProgramData");
        let make = |path: &std::path::Path, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        for rel in [
            r"rust-explorer\rust-explorer.exe",
            r"rust-settings\rust-settings.exe",
            r"rust-shortcuts\rust-shortcuts.exe",
            r"YRust\YRust.exe",
            r"YRust\version.txt",
            r"rs-search\rs.exe",
            r"topbar\topbar.exe",
            r"yrust-files\rs-files.exe",
            r"rtaskmgr\rtaskmgr-win32.exe",
            r"photoview\photoview.exe",
            r"yrust-disk\wiztree.exe",
            r"PowerShell\7\pwsh.exe",
            r"bogus-only\probe.exe",
        ] {
            make(&bogus_pf.join(rel), "decoy");
        }
        make(&bogus_pf.join(r"wiztree\wiztree.exe"), "YRust Disk decoy");
        for rel in [
            r"YRust\profile.txt",
            r"YRust\autopurge.txt",
            r"YRust\style.txt",
            r"YRust\shortcuts.txt",
            r"Microsoft\Windows\Start Menu\Programs\Startup\Probe.lnk",
        ] {
            make(&bogus_pd.join(rel), "game");
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "tests::system_folders_ignore_bogus_environment_child"])
            .env("YRUST_TEST_BOGUS_PF", &bogus_pf)
            .env("YRUST_TEST_BOGUS_PD", &bogus_pd)
            .status()
            .unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert!(status.success(), "child test failed");
    }

    #[test]
    #[ignore = "run by system_folders_ignore_bogus_environment with bogus environment variables"]
    fn system_folders_ignore_bogus_environment_child() {
        use std::path::PathBuf;
        let real_pf = known_folder_program_files();
        let real_pd = known_folder_program_data();
        let real_pf_path = PathBuf::from(&real_pf);
        let real_pd_path = PathBuf::from(&real_pd);
        let bogus_pf = PathBuf::from(std::env::var_os("YRUST_TEST_BOGUS_PF").expect("bogus ProgramFiles"));
        let bogus_pd = PathBuf::from(std::env::var_os("YRUST_TEST_BOGUS_PD").expect("bogus ProgramData"));
        // Windows ignores ProgramFiles changes passed through CreateProcess, so set the variables in this process.
        unsafe {
            std::env::set_var("ProgramFiles", &bogus_pf);
            std::env::set_var("ProgramData", &bogus_pd);
            std::env::remove_var("YRUST_TEST_BOGUS_PF");
            std::env::remove_var("YRUST_TEST_BOGUS_PD");
            std::env::remove_var("YRUST_TEST_ROOT");
            std::env::remove_var("YRUST_SHORTCUTS");
            std::env::remove_var("APPDATA");
        }
        assert_eq!(std::env::var_os("ProgramFiles").as_deref(), Some(bogus_pf.as_os_str()));
        assert_eq!(std::env::var_os("ProgramData").as_deref(), Some(bogus_pd.as_os_str()));
        assert_ne!(real_pf_path, bogus_pf);
        assert_ne!(real_pd_path, bogus_pd);
        assert_eq!(super::launch::program_files_dir(), real_pf);
        assert_eq!(super::launch::program_data_dir(), real_pd);
        assert_eq!(super::launch::system_program("pwsh"), format!(r"{real_pf}\PowerShell\7\pwsh.exe"));
        assert_eq!(super::install::home(), real_pf_path.join("YRust"));
        assert_eq!(super::install::self_exe(), real_pf_path.join(r"YRust\YRust.exe"));
        assert_eq!(super::install::version_file(), real_pf_path.join(r"YRust\version.txt"));
        // the look belongs to the account
        let look = PathBuf::from(super::launch::app_data_dir().unwrap()).join(r"YRust\Look");
        assert!(!look.starts_with(&real_pd_path) && !look.starts_with(&bogus_pd));
        assert_eq!(super::style::data_dir(), Some(look.clone()));
        assert_eq!(super::style::data_file("style.txt"), Some(look.join("style.txt")));
        assert_eq!(super::mem::auto_file(), Some(look.join("autopurge.txt")));
        assert_eq!(super::file_manager(), Some(real_pf_path.join(r"rust-explorer\rust-explorer.exe")).filter(|p| p.is_file()));
        assert_eq!(
            super::apps::own_start_menus(),
            vec![format!(r"{}\microsoft\windows\start menu\programs\", real_pd.trim_end_matches('\\').to_lowercase())]
        );
        assert_eq!(super::startup::Scope::HklmStartupFolder.folder_path(), Some(real_pd_path.join(r"Microsoft\Windows\Start Menu\Programs\Startup")));
        assert_eq!(super::shortcuts::file(), Some(real_pd_path.join(r"YRust\shortcuts.txt")));
        assert_eq!(super::shortcuts::program_file(r"wiztree\wiztree.exe"), real_pf_path.join(r"wiztree\wiztree.exe"));
        assert!(!super::shortcuts::pf(r"bogus-only\probe.exe"), "bogus ProgramFiles probe must not be found");
        assert_eq!(super::shortcuts::pf(r"rust-explorer\rust-explorer.exe"), real_pf_path.join(r"rust-explorer\rust-explorer.exe").is_file());
        let installed = real_pf_path.join(r"rust-shortcuts\rust-shortcuts.exe");
        let beside = std::env::current_exe().ok().map(|e| e.with_file_name("rust-shortcuts.exe"));
        assert_eq!(super::shortcuts::tool_exe(), [Some(installed), beside].into_iter().flatten().find(|p| p.is_file()));
        assert_eq!(super::eco::profile_file(), Some(real_pd_path.join(r"YRust\profile.txt")));
        let own = real_pf_path.join("rust-settings").join("rust-settings.exe");
        assert_eq!(super::settings::own_exe(), own.is_file().then_some(own.clone()));
        assert_eq!(super::settings::rust_explorer_exe(), real_pf_path.join(r"rust-explorer\rust-explorer.exe"));
        #[cfg(feature = "apps")]
        assert_eq!(super::apps::start_menu_bases(), vec![real_pd_path]);
    }
}
