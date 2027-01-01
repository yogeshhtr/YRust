//! rust-explorer: the "Type" column says what Windows calls a file's type ("Microsoft Word Document"), as Explorer's does.

use super::*;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Names = HashMap<String, Option<String>>;

/// How long the names are kept: an installed or removed program changes them.
const KEEP: Duration = Duration::from_secs(600);

/// The extension of a file name or path; a dot file (".gitignore") has none.
fn extension(name: &str) -> Option<&str> {
    let file = name.rsplit('\\').next().unwrap_or(name);
    file.rsplit_once('.').filter(|(stem, ext)| !stem.is_empty() && !ext.is_empty()).map(|(_, ext)| ext)
}

/// Windows' name for the files of `ext`, from the registry alone: no file is touched and no message handled, so this can be
/// asked while the list's state is borrowed.
fn registered(ext: &str) -> Option<String> {
    use windows_sys::Win32::UI::Shell::{ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_FRIENDLYDOCNAME, AssocQueryStringW};
    if ext.len() > 64 || ext.contains('\0') { return None; }
    let mut text = [0u16; 128];
    let mut len = text.len() as u32;
    let hr = unsafe { AssocQueryStringW(ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_FRIENDLYDOCNAME, w(&format!(".{ext}")).as_ptr(), ptr::null(), text.as_mut_ptr(), &mut len) };
    if hr != 0 { return None; }
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    let name = String::from_utf16_lossy(&text[..end]).trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// `registered`, asked once per extension.
fn known(ext: &str) -> Option<String> {
    static NAMES: Mutex<Option<(Instant, Names)>> = Mutex::new(None);
    let key = ext.to_lowercase();
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if names.as_ref().is_none_or(|(since, all)| since.elapsed() > KEEP || all.len() > 4000) { *names = Some((Instant::now(), HashMap::new())); }
    let (_, all) = names.as_mut()?;
    all.entry(key).or_insert_with_key(|k| registered(k)).clone()
}

/// The "Type" column.
pub(crate) fn type_text(name: &str, dir: bool) -> String {
    let found = if dir { None } else { extension(name).and_then(known) };
    found.unwrap_or_else(|| plain_type(name, dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dot_file_and_a_name_without_a_dot_have_no_extension() {
        assert_eq!(extension(r"C:\d.old\b.tar.gz"), Some("gz"));
        assert_eq!(extension("notes.TXT"), Some("TXT"));
        for name in [".gitignore", "Makefile", "trailing.", r"C:\d.old\Makefile"] { assert_eq!(extension(name), None, "{name}"); }
    }

    #[test]
    fn what_has_no_registered_type_still_gets_a_name() {
        // Windows makes one up from the extension ("YRUSTNONE File"); where it does not, ours is the same in form
        let unknown = type_text("a.yrustnone", false);
        assert!(unknown.contains("YRUSTNONE"), "{unknown}");
        assert_eq!(type_text("x.txt", true), plain_type("x", true));
        assert_eq!(type_text("Makefile", false), plain_type("Makefile", false));
        assert_eq!(registered(&"x".repeat(65)), None);
    }

    #[test]
    fn upper_and_lower_case_are_one_type() {
        assert!(!type_text("a.exe", false).is_empty());
        assert_eq!(type_text("a.exe", false), type_text("B.EXE", false));
    }
}
