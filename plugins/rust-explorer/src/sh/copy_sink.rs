//! Records what the shell really copied, item by item: the undo of a copy bins only that.
use super::{Outcome, item, name_of, perform};
use crate::undo::copies::Tracker;
use std::path::{Path, PathBuf};
use windows::{core::*, Win32::UI::Shell::*};

#[implement(IFileOperationProgressSink)]
struct CopySink {
    dir: PathBuf,
    real: PathBuf, // `dir` as the shell spells it: other case, no short names (RUNNER~1)
    tracker: Tracker,
}

impl IFileOperationProgressSink_Impl for CopySink_Impl {
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, hr: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        if hr.is_err() || hr == COPYENGINE_S_USER_IGNORED || hr == COPYENGINE_S_MERGE { return Ok(()); }
        if let Some(path) = new.ok().ok().and_then(|it| unsafe { name_of(it, SIGDN_FILESYSPATH) }).map(PathBuf::from) {
            if let Ok(rel) = path.strip_prefix(&self.real) { self.tracker.copied(rel, &self.dir.join(rel)); }
        }
        Ok(())
    }
    fn StartOperations(&self) -> Result<()> { Ok(()) }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> { Ok(()) }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> { Ok(()) }
    fn ResetTimer(&self) -> Result<()> { Ok(()) }
    fn PauseTimer(&self) -> Result<()> { Ok(()) }
    fn ResumeTimer(&self) -> Result<()> { Ok(()) }
}

pub(super) unsafe fn run(fo: IFileOperation, dir: &Path, tracker: Option<&Tracker>) -> Outcome {
    let Some(tracker) = tracker else { return unsafe { perform(fo) } };
    let dir = dir.to_owned();
    let real = item(&dir).ok().and_then(|it| unsafe { name_of(&it, SIGDN_FILESYSPATH) }).map_or_else(|| dir.clone(), PathBuf::from);
    let sink: IFileOperationProgressSink = CopySink { dir, real, tracker: tracker.clone() }.into();
    // without the events nothing counts as copied, and Undo leaves the copies alone
    unsafe {
        let cookie = fo.Advise(&sink).ok();
        let outcome = perform(fo.clone());
        if let Some(cookie) = cookie { let _ = fo.Unadvise(cookie); }
        outcome
    }
}
