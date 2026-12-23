/// (Russian name, English name, tool); the position + 1 is the icon in wintools.exe.
pub(crate) const WT_LINKS: [(&str, &str, &str); 8] = [
    ("Блокнот YRust", "YRust Notepad", "notepad"),
    ("Калькулятор YRust", "YRust Calculator", "calc"),
    ("Редактор реестра YRust", "YRust Registry Editor", "regedit"),
    ("Просмотр событий YRust", "YRust Event Viewer", "events"),
    ("Диспетчер устройств YRust", "YRust Device Manager", "devices"),
    ("Управление дисками YRust", "YRust Disk Management", "disks"),
    ("Плеер YRust", "YRust Player", "player"),
    ("Уведомления YRust", "YRust Notifications", "notify"),
];

/// Every name the shortcut may have on this PC.
pub(crate) fn names(ru: &'static str, en: &'static str) -> Vec<&'static str> {
    vec![ru, en]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_names_are_valid_and_unique() {
        let mut all = std::collections::HashSet::new();
        for (ru, en, tool) in WT_LINKS {
            for name in names(ru, en) {
                assert!(name.contains("YRust") && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']), "{tool}: {name}");
                assert!(all.insert(name.to_lowercase()), "duplicate shortcut: {name}");
            }
        }
    }
}
