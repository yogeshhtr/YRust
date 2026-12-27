//! Undo of a copy belongs to the files that arrived: by Ctrl+Z the same path can hold entirely different work.
use super::{UndoAction, UndoOutcome};
use crate::{desk, jobs, sh, HWND};
use std::{collections::{HashMap, HashSet}, fs, hash::{DefaultHasher, Hash, Hasher}, os::windows::io::AsRawHandle, path::{Path, PathBuf}, sync::{Arc, Mutex}};
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_BASIC_INFO, FileBasicInfo, GetFileInformationByHandleEx};

#[derive(Clone, Debug)]
pub(crate) struct CopyRecord {
    pub(super) src: PathBuf,
    pub(crate) dst: PathBuf,
    stamp: Option<Stamp>, // None: what arrived is not known (FAT has no file ids), Undo leaves it alone
}

/// The copy threads finish in any order, so the entries' fingerprints are counted and added up: one stamp per top item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Stamp { count: u64, sum: u64 }

impl Stamp {
    fn add(mut self, entry: u64) -> Self {
        self.count += 1;
        self.sum = self.sum.wrapping_add(entry);
        self
    }
}

/// The fingerprint of one entry, whether it is a folder, and its NTFS change time. The volume and file ids tell a replaced file,
/// the change time tells an edit of the same size even when the write time was put back. A folder counts by its children.
fn entry(path: &Path) -> Option<(u64, bool, i64)> {
    let (file, id) = desk::rename_entry(path)?;
    let mut info = FILE_BASIC_INFO::default();
    if unsafe { GetFileInformationByHandleEx(file.as_raw_handle() as _, FileBasicInfo, (&raw mut info).cast(), size_of::<FILE_BASIC_INFO>() as u32) } == 0
        || info.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 { return None; }
    let md = file.metadata().ok()?;
    let mut hash = DefaultHasher::new();
    path.as_os_str().hash(&mut hash);
    id.hash(&mut hash);
    md.is_dir().hash(&mut hash);
    if !md.is_dir() {
        if !md.is_file() { return None; }
        (md.len(), info.LastWriteTime, info.ChangeTime).hash(&mut hash);
    }
    Some((hash.finish(), md.is_dir(), info.ChangeTime))
}

fn snapshot(root: &Path, running: &impl Fn() -> bool) -> Option<Stamp> {
    let mut stamp = Stamp::default();
    let mut pending = vec![root.to_owned()];
    let mut folders = Vec::new();
    while let Some(path) = pending.pop() {
        if !running() { return None; }
        let (hash, dir, changed) = entry(&path)?;
        stamp = stamp.add(hash);
        if dir {
            for child in fs::read_dir(&path).ok()? {
                if !running() { return None; }
                pending.push(path.join(child.ok()?.file_name()));
            }
            folders.push((path, hash, changed));
        }
    }
    // a file may have arrived in a folder already read while the others were
    for (path, hash, changed) in folders.into_iter().rev() {
        if !running() || entry(&path)? != (hash, true, changed) { return None; }
    }
    Some(stamp)
}

/// Collects what the copy itself created, by top item: a file that arrives from elsewhere meanwhile must not become part of it.
#[derive(Default, Clone)]
pub(crate) struct Tracker(Arc<Mutex<Stamps>>);

type Stamps = HashMap<std::ffi::OsString, Option<Stamp>>;

impl Tracker {
    pub(crate) fn copied(&self, relative: &Path, dst: &Path) {
        let Some(top) = relative.iter().next() else { return };
        let hash = entry(dst);
        let mut stamps = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let stamp = stamps.entry(top.to_owned()).or_insert(Some(Stamp::default()));
        *stamp = stamp.zip(hash).map(|(s, (hash, _, _))| s.add(hash));
    }

    pub(crate) fn finish(&self, pairs: Vec<(PathBuf, PathBuf)>) -> Vec<CopyRecord> {
        let mut stamps = self.0.lock().unwrap_or_else(|e| e.into_inner());
        pairs.into_iter().map(|(src, dst)| {
            let stamp = dst.file_name().and_then(|n| stamps.remove(n)).flatten();
            CopyRecord { src, dst, stamp }
        }).collect()
    }
}

#[cfg(test)]
pub(crate) fn capture(pairs: Vec<(PathBuf, PathBuf)>, running: impl Fn() -> bool) -> Vec<CopyRecord> {
    pairs.into_iter().map(|(src, dst)| {
        let stamp = snapshot(&dst, &running);
        CopyRecord { src, dst, stamp }
    }).collect()
}

impl CopyRecord {
    pub(crate) fn unchanged(&self, running: impl Fn() -> bool) -> bool {
        self.stamp.is_some() && self.stamp == snapshot(&self.dst, &running)
    }
}

pub(super) fn undo(h: HWND, items: &[CopyRecord]) -> UndoOutcome {
    let (result, skipped) = jobs::undo_copies(h as isize, items);
    let deleted: HashSet<PathBuf> = result.deleted.into_iter().collect();
    let (mut remaining, mut completed) = (Vec::new(), Vec::new());
    for item in items {
        if deleted.contains(&item.dst) {
            completed.push(item.clone());
        } else if !skipped.contains(&item.dst) {
            remaining.push(item.clone());
        }
    }
    UndoOutcome {
        remaining: (!remaining.is_empty()).then_some(UndoAction::Copy(remaining)),
        completed: (!completed.is_empty()).then_some(UndoAction::Copy(completed)),
        error: match result.outcome { sh::Outcome::Failed(e) => Some(e), _ => None },
    }
}
