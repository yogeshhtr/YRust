//! The profiles of a browser built on Chromium (Brave, Edge, Chrome, Vivaldi) in the menu of its button: a click opens that
//! profile. The browser keeps their names in `Local State`, a JSON file in its data folder.
use std::path::{Path, PathBuf};
use windows::{Data::Json::JsonObject, core::HSTRING};

/// (name, arguments that open it) of each profile of the browser `exe`, in the browser's own order. Empty for any other
/// program, and for a browser with a single profile: there is nothing to choose.
pub(crate) fn of(exe: &str) -> Vec<(String, String)> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
    let Some(file) = data_dirs(Path::new(exe), &local).into_iter().map(|d| d.join("Local State")).find(|f| f.is_file()) else { return vec![] };
    if std::fs::metadata(&file).map_or(true, |m| m.len() > 8 << 20) { return vec![]; }
    let found = std::fs::read_to_string(&file).ok().and_then(|t| parse(&t)).unwrap_or_default();
    if found.len() < 2 { return vec![]; }
    found.into_iter().map(|(dir, name)| (name, format!("--profile-directory=\"{dir}\""))).collect()
}

/// Where the browser `...\vendor\product\Application\browser.exe` may keep its data: by vendor and product for one installed
/// for everybody, next to `Application` for one installed for the user.
fn data_dirs(exe: &Path, local: &Path) -> Vec<PathBuf> {
    let Some(root) = exe.parent().filter(|d| d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("application"))).and_then(Path::parent) else { return vec![] };
    let mut dirs = vec![root.join("User Data")];
    if let (Some(product), Some(vendor)) = (root.file_name(), root.parent().and_then(Path::file_name)) {
        dirs.push(local.join(vendor).join(product).join("User Data"));
    }
    dirs
}

/// (folder, name) of the profiles in a `Local State`.
fn parse(text: &str) -> Option<Vec<(String, String)>> {
    let key = |k: &str| HSTRING::from(k);
    let profile = JsonObject::Parse(&key(text)).ok()?.GetNamedObject(&key("profile")).ok()?;
    let cache = profile.GetNamedObject(&key("info_cache")).ok()?;
    let mut order: Vec<String> = Vec::new();
    if let Ok(list) = profile.GetNamedArray(&key("profiles_order")) {
        order.extend((0..list.Size().unwrap_or(0)).filter_map(|i| Some(list.GetStringAt(i).ok()?.to_string())));
    }
    let it = cache.First().ok()?;
    while it.HasCurrent().unwrap_or(false) {
        let dir = it.Current().ok()?.Key().ok()?.to_string();
        if !order.contains(&dir) { order.push(dir); }
        if !it.MoveNext().unwrap_or(false) { break; }
    }
    let name_of = |dir: &String| {
        let name = cache.GetNamedObject(&key(dir)).ok()?.GetNamedString(&key("name")).ok()?.to_string();
        (is_plain(dir) && !name.trim().is_empty()).then(|| (dir.clone(), name))
    };
    Some(order.iter().filter_map(name_of).collect())
}

/// The folder goes into a command line: only what browsers name them ("Default", "Profile 2") passes.
fn is_plain(dir: &str) -> bool {
    !dir.is_empty() && dir.chars().all(|c| c.is_ascii_alphanumeric() || " _-".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_in_the_browsers_order() {
        let text = r#"{"profile":{"info_cache":{"Default":{"name":"Home"},"Profile 1":{"name":"Work \u2013 \"A\""},"Profile 3":{"name":"New"},
            "x\" --bad":{"name":"Bad"},"Profile 4":{"name":" "}},"profiles_order":["Profile 1","Gone","Default"]}}"#;
        let got = parse(text).unwrap();
        let got: Vec<(&str, &str)> = got.iter().map(|(d, n)| (d.as_str(), n.as_str())).collect();
        assert_eq!(got, [("Profile 1", "Work \u{2013} \"A\""), ("Default", "Home"), ("Profile 3", "New")]);
        assert_eq!(parse("{}"), None);
        assert_eq!(parse("not json"), None);
    }

    #[test]
    fn the_data_folder_follows_the_program() {
        let dirs = |exe: &str| data_dirs(Path::new(exe), Path::new(r"C:\L"));
        assert!(dirs(r"c:\program files\bravesoftware\brave-browser\application\brave.exe").contains(&PathBuf::from(r"C:\L\bravesoftware\brave-browser\User Data")));
        assert!(dirs(r"C:\L\Vivaldi\Application\vivaldi.exe").contains(&PathBuf::from(r"C:\L\Vivaldi\User Data")));
        assert!(dirs(r"C:\Windows\notepad.exe").is_empty() && dirs("").is_empty());
    }
}
