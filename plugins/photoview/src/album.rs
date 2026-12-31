use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::PathBuf};
use yrust_common::files::name_key;

pub(super) fn sorted(files: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut keyed: Vec<_> = files.map(|p| (p.file_name().map(|n| name_key(&n.to_string_lossy())), p)).collect();
    // Compare exact filename UTF-16 only when the Windows keys tie.
    keyed.sort_unstable_by(|(ka, a), (kb, b)| ka.cmp(kb).then_with(|| a.file_name().unwrap_or_default().encode_wide().cmp(b.file_name().unwrap_or_default().encode_wide())));
    keyed.into_iter().map(|(_, p)| p).collect()
}

/// Use only names that exist in the scanned parent folder, in the supplied Explorer order.
pub(super) fn ordered(files: &[PathBuf], names: &[String], selected: &OsStr) -> Option<Vec<PathBuf>> {
    let mut by_name: std::collections::HashMap<&OsStr, &PathBuf> = files.iter().filter_map(|p| Some((p.file_name()?, p))).collect();
    let order: Vec<PathBuf> = names.iter().filter_map(|name| by_name.remove(OsStr::new(name)).cloned()).collect();
    index_of(&order, selected).map(|_| order)
}

pub(super) fn index_of(files: &[PathBuf], path: &OsStr) -> Option<usize> {
    // Case-sensitive folders can contain two names Windows sorts as equal.
    files.iter().position(|p| p.as_os_str() == path)
        .or_else(|| files.iter().position(|p| p.as_os_str().eq_ignore_ascii_case(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorers_order_is_kept_and_missing_or_double_names_are_skipped() {
        let files = ["a.jpg", "2.png", "10.png", "hidden.jpg"].map(PathBuf::from);
        let names = ["10.png", "missing.png", "2.png", "10.png", "a.jpg"].map(str::to_owned);
        assert_eq!(ordered(&files, &names, OsStr::new("2.png")).unwrap(), ["10.png", "2.png", "a.jpg"].map(PathBuf::from));
        assert!(ordered(&files, &names, OsStr::new("hidden.jpg")).is_none());
        assert!(ordered(&files, &["../a.jpg".into()], OsStr::new("a.jpg")).is_none());
    }

    #[test]
    fn navigation_uses_the_folders_natural_name_order() {
        for expected in [["1.png", "2.png", "10.png"], ["été 02.jpg", "été 2.jpg", "été 10.jpg"]] {
            let files = sorted([expected[2], expected[0], expected[1]].into_iter().map(PathBuf::from));
            assert_eq!(files, expected.map(PathBuf::from));
        }

        let equal_keys = sorted(["photo2.JPG", "Photo2.jpg"].into_iter().map(PathBuf::from));
        assert_eq!(equal_keys, ["Photo2.jpg", "photo2.JPG"].map(PathBuf::from));
        assert_eq!(index_of(&equal_keys, OsStr::new("photo2.JPG")), Some(1));
        assert_eq!(index_of(&equal_keys, OsStr::new("PHOTO2.jpg")), Some(0));
    }
}
