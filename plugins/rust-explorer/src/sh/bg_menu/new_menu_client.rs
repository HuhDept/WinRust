//! Capture the Shell's edit request during one native Shell New invocation (#5130).

use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, sync::Mutex, thread};
use windows::{core::*, Win32::{Foundation::*, System::Com::CoTaskMemFree, UI::Shell::*}};

enum Edit { Inactive, Waiting, Item(PathBuf), Rejected }

#[implement(INewMenuClient)]
pub(in crate::sh) struct NewMenuClient {
    worker: thread::ThreadId,
    edit: Mutex<Edit>,
}

impl NewMenuClient {
    pub(in crate::sh) fn new() -> ComObject<Self> {
        ComObject::new(Self { worker: thread::current().id(), edit: Mutex::new(Edit::Inactive) })
    }

    pub(in crate::sh) fn invoke(&self, command: impl FnOnce() -> HRESULT) -> Option<PathBuf> {
        *self.edit.lock().unwrap() = Edit::Waiting;
        let hr = command(); // COM re-enters SelectAndEditItem. Never hold the lock across a Shell call.
        let edit = std::mem::replace(&mut *self.edit.lock().unwrap(), Edit::Inactive);
        match edit {
            Edit::Item(path) if hr == S_OK => Some(path),
            _ => None,
        }
    }

    fn select(&self, flags: i32, resolve: impl FnOnce() -> Result<PathBuf>) -> Result<()> {
        if flags & NMCSAEI_EDIT.0 == 0 || thread::current().id() != self.worker { return Ok(()); }
        if matches!(*self.edit.lock().unwrap(), Edit::Inactive) { return Ok(()); }
        let path = resolve();
        let mut edit = self.edit.lock().unwrap();
        match (&*edit, path) {
            (Edit::Waiting, Ok(path)) => *edit = Edit::Item(path),
            (Edit::Item(first), Ok(path)) if *first == path => {}
            (_, Err(e)) => { *edit = Edit::Rejected; return Err(e); }
            _ => *edit = Edit::Rejected, // conflicting requests stay ambiguous
        }
        Ok(())
    }
}

impl INewMenuClient_Impl for NewMenuClient_Impl {
    fn IncludeItems(&self) -> Result<i32> { Ok(NMCII_ITEMS.0 | NMCII_FOLDERS.0) }

    fn SelectAndEditItem(&self, pidl: *const Common::ITEMIDLIST, flags: i32) -> Result<()> {
        self.select(flags, || {
            if pidl.is_null() { return Err(E_POINTER.into()); }
            // Only the returned name belongs to us. The absolute PIDL expires with this callback.
            let name = unsafe { SHGetNameFromIDList(pidl, SIGDN_FILESYSPATH) }?;
            if name.is_null() { return Err(E_FAIL.into()); }
            unsafe {
                let path = PathBuf::from(OsString::from_wide(name.as_wide()));
                CoTaskMemFree(Some(name.0.cast()));
                Ok(path)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_is_a_bit_and_only_live_for_one_invocation() {
        let client = NewMenuClient::new();
        let path = PathBuf::from(r"C:\test\New folder (17)");
        let edit = || client.select(0x07, || Ok(path.clone())).unwrap();
        client.select(0x07, || panic!("outside invocation")).unwrap();
        assert_eq!(client.invoke(|| {
            client.select(0x04, || panic!("no edit bit")).unwrap();
            edit();
            edit();
            S_OK
        }), Some(path));
        client.select(0x07, || panic!("late request")).unwrap();
        assert_eq!(client.invoke(|| S_OK), None);
    }

    #[test]
    fn a_shell_command_without_an_edit_request_never_selects_a_folder() {
        let client = NewMenuClient::new();
        assert_eq!(client.invoke(|| S_OK), None);
        assert_eq!(client.invoke(|| {
            client.select(0x04, || panic!("select only")).unwrap();
            S_OK
        }), None);
    }

    #[test]
    fn ambiguous_or_unresolvable_edit_never_falls_back_to_an_earlier_item() {
        let client = NewMenuClient::new();
        let edit = |name| client.select(NMCSAEI_EDIT.0, || Ok(PathBuf::from(name))).unwrap();
        assert_eq!(client.invoke(|| { edit("a"); edit("b"); edit("a"); S_OK }), None);
        assert_eq!(client.invoke(|| {
            edit("a");
            assert!(client.select(0x07, || Err(E_FAIL.into())).is_err());
            edit("a");
            S_OK
        }), None);
        let api: INewMenuClient = client.to_interface();
        assert_eq!(client.invoke(|| {
            edit("a");
            let err = unsafe { api.SelectAndEditItem(std::ptr::null(), 0x07) }.unwrap_err();
            assert_eq!(err.code(), E_POINTER);
            S_OK
        }), None);
    }

    #[test]
    fn failure_and_successful_cancellation_discard_even_a_valid_request() {
        let client = NewMenuClient::new();
        for hr in [E_FAIL, E_ABORT, S_FALSE] {
            assert_eq!(client.invoke(|| {
                client.select(0x07, || Ok(PathBuf::from(r"C:\test\item"))).unwrap();
                hr
            }), None);
        }
    }
}
