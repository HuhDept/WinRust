//! Record what the shell actually copied, before the next item or conflict prompt.
use super::{Outcome, perform, portable::name_of};
use crate::undo::copies::Tracker;
use std::path::PathBuf;
use windows::{core::*, Win32::UI::Shell::*};

#[implement(IFileOperationProgressSink)]
struct CopySink {
    dir: PathBuf,
    shell_dir: Option<PathBuf>,
    tracker: Tracker,
}

impl IFileOperationProgressSink_Impl for CopySink_Impl {
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, hr: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        if hr.is_ok() && hr != COPYENGINE_S_USER_IGNORED && hr != COPYENGINE_S_MERGE
            && let Some(path) = new.ok().ok().and_then(|it| unsafe { name_of(it, SIGDN_FILESYSPATH) }).map(PathBuf::from)
            && let Some(rel) = path.strip_prefix(&self.dir).ok()
                .or_else(|| path.strip_prefix(self.shell_dir.as_ref()?).ok()) {
            // The shell expands short names and adjusts casing. Hash the spelling Undo will use.
            self.tracker.copied(rel, &self.dir.join(rel));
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

pub(super) unsafe fn run(fo: IFileOperation, dir: &std::path::Path, dest: Option<&IShellItem>, tracker: Option<&Tracker>) -> Outcome {
    let Some(tracker) = tracker else { return unsafe { perform(fo) } };
    let shell_dir = dest.and_then(|it| unsafe { name_of(it, SIGDN_FILESYSPATH) }).map(PathBuf::from);
    let sink: IFileOperationProgressSink = CopySink { dir: dir.to_owned(), shell_dir, tracker: tracker.clone() }.into();
    // A provider without progress events gets no verified entries. Undo leaves them alone.
    unsafe {
        let cookie = fo.Advise(&sink).ok();
        let outcome = perform(fo.clone());
        if let Some(cookie) = cookie { let _ = fo.Unadvise(cookie); }
        outcome
    }
}
