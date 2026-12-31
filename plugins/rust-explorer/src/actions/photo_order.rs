//! The photo viewer pages through a folder in the order it is listed in here: the names go to it over a pipe, so there is no
//! temporary file and no long command line.

use super::*;
use std::{io::Write, process::{Command, Stdio}};
use yrust_common::photo_order::{FLAG, encode};

fn names(rows: &[Row]) -> impl Iterator<Item = &str> {
    rows.iter().filter(|r| !r.hdr && !r.dir && is_pic(Path::new(&r.name))).map(|r| r.name.as_str())
}

/// None for a picture that is not one of the folder on screen (a search result, a file out of an archive, the desktop).
fn snapshot(p: &Path) -> Option<Vec<u8>> {
    if desk() || ui::searching() { return None; }
    ST.with_borrow(|st| {
        let selected = p.file_name()?.to_str()?;
        if p.parent() != Some(st.dir.as_path()) || !names(&st.rows).any(|n| n == selected) { return None; }
        encode(names(&st.rows))
    })
}

pub(super) fn launch(exe: &Path, p: &Path) {
    let mut cmd = Command::new(exe);
    cmd.arg(p);
    let Some(data) = snapshot(p) else {
        let _ = cmd.spawn();
        return;
    };
    if let Ok(mut child) = cmd.arg(FLAG).stdin(Stdio::piped()).spawn() {
        if let Some(mut input) = child.stdin.take() {
            std::thread::spawn(move || { let _ = input.write_all(&data); }); // a large folder must not hold up the window
        }
    }
}

#[cfg(test)]
#[test]
fn only_the_pictures_go_in_the_order_they_are_listed() {
    let row = |name: &str, dir, hdr| Row { name: name.into(), dir, size: 0, time: 0, icon: -1, thumb: -2, hdr, grp: 0 };
    let rows = [row("Today", false, true), row("10.jpg", false, false), row("two.png", true, false), row("notes.txt", false, false), row("1.jpg", false, false)];
    assert_eq!(names(&rows).collect::<Vec<_>>(), ["10.jpg", "1.jpg"]);
}
