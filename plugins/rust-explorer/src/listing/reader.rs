//! rust-explorer: reading folders away from the UI thread. A folder of 20,000 files takes 0.1 to 0.8 s, and a disk that has
//! to spin up takes seconds: the window must not freeze for it.
// shortcut: tabs, the start folder and reloads (F5, after an action) still read on the UI thread, their callers act on the
// new rows at once; move them here when a big folder in a tab is felt

use super::{folder_path, load_rows, rows_changed_from, rows_sorted, selection_indices, show_folder};
use crate::*;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};

/// How long the UI thread waits for a folder: most are read by then and open in one step.
const WAIT: std::time::Duration = std::time::Duration::from_millis(60);

/// What the reader sends back in `WM_ROWS`.
pub(crate) enum Answer { Opened(Opened), Changed(Changed), Gone(u32, PathBuf) }

/// The rows of a folder the user goes to; None = unreadable.
pub(crate) struct Opened { request: u32, trail: bool, dir: PathBuf, seen: Option<std::time::SystemTime>, sort: (usize, bool), rows: Option<Vec<Row>> }

/// The rows of the folder on screen, whose write time moved.
pub(crate) struct Changed { era: u32, dir: PathBuf, now: Option<std::time::SystemTime>, sort: (usize, bool), rows: Vec<Row> }

/// Hands `v` to the waiting `rx`, or to `late` when nobody waits any more. A channel without room: a value is never left in it.
fn hand_over<T>(tx: SyncSender<T>, v: T, late: impl FnOnce(T)) {
    if let Err(e) = tx.send(v) { late(e.0); }
}

/// The value if it comes within `wait`; after that `hand_over` calls its `late`. Err: the worker ended without one.
fn soon<T>(rx: Receiver<T>, wait: std::time::Duration) -> Result<Option<T>, ()> {
    match rx.recv_timeout(wait) {
        Ok(v) => Ok(Some(v)),
        Err(RecvTimeoutError::Timeout) => Ok(None),
        Err(RecvTimeoutError::Disconnected) => Err(()),
    }
}

/// Goes to `dir` as the user browses. A plain folder is read on a worker; one that takes long leaves the old folder on screen,
/// usable, until its rows are there. Going elsewhere meanwhile drops it.
pub(crate) fn go(h: HWND, dir: PathBuf) {
    let dir = folder_path::normalize(dir);
    if desk() || dir == cur_dir() || this_pc(&dir) || unc_server(&dir).is_some() || sh::is_portable(&dir) { return load(h, dir); }
    let (request, trail, hw, to) = (wm::NETWORK_NAV.bump(), NAV.load(Relaxed), h as isize, dir.clone());
    let (tx, rx) = sync_channel(0);
    let started = std::thread::Builder::new().spawn(move || {
        let (seen, sort) = (changed_at(&dir), folders::sort_of(&dir)); // the time before the rows: a change in between is not missed
        let rows = rows_sorted(&dir, sort);
        hand_over(tx, Opened { request, trail, dir, seen, sort, rows }, |o| _ = wm::ROWS.post(hw, Answer::Opened(o)));
    });
    match started.map_err(|_| ()).and_then(|_| soon(rx, WAIT)) {
        Ok(Some(o)) => opened(h, o),
        Ok(None) => {} // comes as WM_ROWS
        Err(()) => load(h, to), // no thread to be had
    }
}

pub(crate) fn answered(h: HWND, a: Answer) {
    match a {
        Answer::Opened(o) => opened(h, o),
        Answer::Changed(c) => unsafe { changed(h, c) },
        Answer::Gone(era, dir) => leave(h, era, dir),
    }
}

fn opened(h: HWND, o: Opened) {
    if !wm::NETWORK_NAV.is_live(o.request) { return; }
    let Some(rows) = o.rows else { // unreadable: the view stays as it is, and the user is told why
        let why = fs::read_dir(&o.dir).err().map_or_else(String::new, |e| e.to_string());
        return warn(h, &not_opened_text(&o.dir, &why));
    };
    let was = NAV.swap(o.trail, Relaxed);
    show_folder(h, o.dir.clone(), o.seen, rows, o.sort);
    NAV.store(was, Relaxed);
    if o.trail { navigate::restore_scroll(&o.dir); } // back / forward: where the folder was left
}

/// A local folder's write time moves when something in it appears, vanishes or is renamed; polled, so no handle is held
/// that would block renaming a parent or ejecting a drive.
// shortcut: network folders (a dead share would hold the reader for minutes) and FAT drives (no folder times) still need F5
pub(crate) unsafe fn refresh_if_changed(h: HWND) { unsafe {
    static BUSY: AtomicBool = AtomicBool::new(false);
    // a running copy / move / delete already owns the disks and reloads the list when it posts WM_JOB
    if RENAMING.load(Relaxed) || jobs::busy() { return; }
    let (list, dir) = ST.with_borrow(|st| (st.list, st.dir.clone()));
    if IsIconic(h) == 0 && ui::refresh_capacity() && showing_drives() {
        InvalidateRect(list, ptr::null(), 0); // This PC draws free space from the drive table: no reload, the selection stays
        details::refresh();
    }
    if ui::searching() || this_pc(&dir) || in_zip() || sh::is_portable(&dir) || dir.to_string_lossy().starts_with(r"\\") { return; }
    let root: PathBuf = dir.components().take(2).collect();
    if windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(w(&root.to_string_lossy()).as_ptr()) == 4 { return; } // DRIVE_REMOTE
    if BUSY.swap(true, Relaxed) { return; }
    let (hw, era, seen, sort) = (h as isize, wm::LISTING.current(), SEEN_CHANGE.get(), sorted_by());
    let started = std::thread::Builder::new().spawn(move || {
        let now = changed_at(&dir);
        if now != seen {
            if now.is_none() && gone(&dir) { let _ = wm::ROWS.post(hw, Answer::Gone(era, dir)); }
            else if let Some(rows) = rows_sorted(&dir, sort) { let _ = wm::ROWS.post(hw, Answer::Changed(Changed { era, dir, now, sort, rows })); }
        }
        BUSY.store(false, Relaxed);
    });
    if started.is_err() { BUSY.store(false, Relaxed); }
}}

/// Deleted or renamed by somebody: the folder is not there while its drive is.
fn gone(dir: &Path) -> bool {
    let missing = fs::symlink_metadata(dir).is_err_and(|e| matches!(e.raw_os_error().map(|c| c as u32), Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)));
    missing && dir.ancestors().last().is_some_and(Path::exists)
}

/// The folder on screen was deleted elsewhere: the window goes to the nearest folder above that is still there.
fn leave(h: HWND, era: u32, dir: PathBuf) {
    if !wm::LISTING.is_live(era) || RENAMING.load(Relaxed) || jobs::busy() || ui::searching() || cur_dir() != dir { return; }
    if let Some(up) = dir.ancestors().skip(1).find(|p| p.is_dir()) { load(h, up.to_path_buf()); }
}

/// The folder still holds exactly the names on screen (folded groups included): nothing but our own rename happened.
fn same_names(fresh: &[Row]) -> bool {
    let names: std::collections::HashSet<&str> = fresh.iter().map(|r| r.name.as_str()).collect();
    ST.with_borrow(|st| {
        let mut shown = st.rows.iter().filter(|r| !r.hdr).chain(st.hidden.iter().flatten());
        let mut n = 0;
        shown.all(|r| { n += 1; names.contains(r.name.as_str()) }) && n == names.len()
    })
}

thread_local! {
    /// (the folder time at the last look, when the list was last filled again)
    static FILLING: std::cell::Cell<(Option<std::time::SystemTime>, Option<std::time::Instant>)> = const { std::cell::Cell::new((None, None)) };
}

/// Files keep arriving (`moved`: again since the last look) and the list was filled `since` ago: wait. Filling it again at
/// every look made the window blink while another program or window copied into the folder.
fn wait_for_more(moved: bool, since: Option<std::time::Duration>) -> bool {
    moved && since.is_some_and(|d| d < std::time::Duration::from_secs(6))
}

fn sorted_by() -> (usize, bool) { (SORT_COL.load(Relaxed), SORT_ASC.load(Relaxed)) }

unsafe fn changed(h: HWND, mut c: Changed) { unsafe {
    // the window went on while the folder was read: the next tick looks again
    if !wm::LISTING.is_live(c.era) || c.sort != sorted_by() || RENAMING.load(Relaxed) || jobs::busy() || ui::searching() { return; }
    if c.now == SEEN_CHANGE.get() { return; }
    if ABSORB_POLLS.get() > 0 && same_names(&c.rows) { // our own rename's folder time landing late: take it, do not reload
        ABSORB_POLLS.set(ABSORB_POLLS.get() - 1);
        SEEN_CHANGE.set(c.now);
        return;
    }
    // not under a drag, an open menu or a name box: the next tick
    let list = ST.with_borrow(|st| st.list);
    let busy = !windows_sys::Win32::UI::Input::KeyboardAndMouse::GetCapture().is_null()
        || IsWindowVisible(FindWindowW(w("#32768").as_ptr(), ptr::null())) != 0
        || put(list, LVM_GETEDITCONTROL, 0, 0) != 0;
    if busy { return; }
    fill_known_sizes(&c.dir, &mut c.rows); // folder sizes that arrived since
    // A folder's write time can move without changing any visible row (hidden/temp files, metadata noise);
    // skipping reload avoids wiping thumbnails and restarting folder-size walks every 1.5 s.
    if !rows_changed_from(&c.dir, &c.rows) {
        SEEN_CHANGE.set(c.now);
        return;
    }
    let (last, filled) = FILLING.replace((c.now, FILLING.get().1));
    if wait_for_more(last != c.now, filled.map(|t| t.elapsed())) { return; } // the next tick looks again
    FILLING.set((c.now, Some(std::time::Instant::now())));
    // Only enumerate selected items when we actually need to replace the rows.
    let paths = selected().2;
    let focused = ST.with_borrow(|st| {
        let i = put(st.list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize);
        usize::try_from(i).ok().and_then(|i| st.rows.get(i)).filter(|r| !r.hdr).map(|r| r.name.clone())
    });
    load_rows(h, c.dir, c.now, c.rows);
    let (list, again) = ST.with_borrow(|st| (st.list, selection_indices(&st.dir, &st.rows, &paths)));
    for i in again {
        let mut item: LVITEMW = std::mem::zeroed();
        (item.stateMask, item.state) = (LVIS_SELECTED, LVIS_SELECTED);
        put(list, LVM_SETITEMSTATE, i, &item as *const _ as isize);
    }
    // the arrow keys and Shift+click go on from where they were, not from the top
    let at = focused.and_then(|name| ST.with_borrow(|st| st.rows.iter().position(|r| !r.hdr && r.name == name)));
    if let Some(i) = at {
        let mut item: LVITEMW = std::mem::zeroed();
        (item.stateMask, item.state) = (LVIS_FOCUSED, LVIS_FOCUSED);
        put(list, LVM_SETITEMSTATE, i, &item as *const _ as isize);
        put(list, LVM_SETSELECTIONMARK, 0, i as isize);
    }
}}

#[cfg(test)]
#[test]
fn a_folder_that_keeps_filling_is_listed_again_only_now_and_then() {
    let s = std::time::Duration::from_secs;
    assert!(!wait_for_more(true, None), "the first change shows at once");
    assert!(wait_for_more(true, Some(s(2))));
    assert!(!wait_for_more(true, Some(s(7))));
    assert!(!wait_for_more(false, Some(s(2))), "it has settled");
}

#[cfg(test)]
#[test]
fn an_answer_reaches_the_waiting_window_or_is_posted_late_never_both_or_none() {
    use std::{sync::mpsc::channel, thread, time::Duration};
    let run = |takes: u64, waits: u64| {
        let ((tx, rx), (post, posted)) = (sync_channel(0), channel());
        let t = thread::spawn(move || {
            thread::sleep(Duration::from_millis(takes));
            hand_over(tx, 7, |v| post.send(v).unwrap());
        });
        let got = soon(rx, Duration::from_millis(waits)).unwrap();
        t.join().unwrap();
        (got, posted.try_recv().ok())
    };
    assert_eq!(run(0, 5000), (Some(7), None));
    assert_eq!(run(200, 1), (None, Some(7)));
    let (tx, rx) = sync_channel::<i32>(0);
    drop(tx);
    assert!(soon(rx, Duration::from_millis(1)).is_err());
}
