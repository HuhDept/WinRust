//! The folder chooser: WinRust Explorer's where it stands in for Windows Explorer, else the Windows one.
use super::*;

/// A folder on disk, None when cancelled. `title` in place of "Select folder"; `start` in place of where the last one was chosen.
pub fn choose_folder(owner: HWND, title: Option<&str>, start: Option<&Path>) -> Option<PathBuf> {
    let choice=if winrust_common::replacement_file_manager().is_some() {
        let last=LAST.with_borrow(Clone::clone);
        show(owner,start.or(last.as_deref()),&[],false,title)
    } else { Choice::Windows };
    finish(owner,choice,|| unsafe { windows_folder(owner,title,start) })
}

/// The Explorer window of Windows, not the small tree of SHBrowseForFolder.
unsafe fn windows_folder(owner: HWND, title: Option<&str>, start: Option<&Path>) -> Option<PathBuf> {
    use windows::{Win32::{System::Com::*, UI::Shell::*},core::HSTRING};
    let _=CoInitializeEx(None,COINIT_APARTMENTTHREADED);
    let d:IFileOpenDialog=CoCreateInstance(&FileOpenDialog,None,CLSCTX_INPROC_SERVER).ok()?;
    d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
    if let Some(title)=title { let _=d.SetTitle(&HSTRING::from(title)); }
    if let Some(item)=start.and_then(|p| SHCreateItemFromParsingName::<_,_,IShellItem>(&HSTRING::from(p),None).ok()) { let _=d.SetFolder(&item); }
    d.Show(Some(windows::Win32::Foundation::HWND(owner as _))).ok()?;
    let path=d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let folder=path.to_string().ok().map(PathBuf::from);
    CoTaskMemFree(Some(path.0 as _));
    folder
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration,Instant};

    /// The actual window on a private, never switched-to desktop, driven as a user would.
    #[test]
    #[ignore="creates an isolated Windows desktop"]
    fn a_new_folder_is_named_opened_and_chosen() {
        use windows_sys::Win32::System::{StationsAndDesktops::*,Threading::{AttachThreadInput,GetCurrentThreadId}};
        let root=std::env::temp_dir().join(format!("winrust-picker-{}-folders",std::process::id()));
        for name in ["One","Two"] { std::fs::create_dir_all(root.join(name)).unwrap(); }
        std::fs::write(root.join("file.txt"),"x").unwrap();
        let shots=root.join("Shots");
        unsafe {
            let desk=CreateDesktopW(w(&format!("FolderTest{}",std::process::id())).as_ptr(),null(),null(),0,GENERIC_ALL,null());
            assert!(!desk.is_null());
            let saved=GetThreadDesktop(GetCurrentThreadId());
            assert_ne!(SetThreadDesktop(desk),0);
            let (desktop,at)=(desk as isize,root.clone());
            let user=std::thread::spawn(move || {
                assert_ne!(SetThreadDesktop(desktop as _),0);
                struct Close; // the dialog must not outlive a failed step: the test would wait for it for good
                impl Drop for Close { fn drop(&mut self) { if std::thread::panicking() { unsafe { PostMessageW(FindWindowW(w(CLASS).as_ptr(),null()),WM_CLOSE,0,0); } } } }
                let _close=Close;
                let start=Instant::now();
                let until=|what:&str,done:&dyn Fn()->bool| while !done() {
                    assert!(start.elapsed()<Duration::from_secs(20),"{what}");
                    std::thread::sleep(Duration::from_millis(2));
                };
                until("a window",&|| { let h=FindWindowW(w(CLASS).as_ptr(),null()); !h.is_null() && IsWindowVisible(h)!=0 });
                let h=FindWindowW(w(CLASS).as_ptr(),null());
                let press=|id:i32| { PostMessageW(h,WM_COMMAND,id as usize,0); };
                let field=|id| { // text() asks another thread's control for nothing
                    let mut b=[0u16;1024];
                    let n=SendDlgItemMessageW(h,id,WM_GETTEXT,b.len(),b.as_mut_ptr() as _);
                    String::from_utf16_lossy(&b[..n as usize])
                };
                let rows=|| SendDlgItemMessageW(h,LIST,LVM_GETITEMCOUNT,0,0);
                let go=|to:&str| {
                    SendDlgItemMessageW(h,LOCATION,WM_SETTEXT,0,w(to).as_ptr() as _);
                    PostMessageW(h,ACTION,LOCATION as usize,0);
                };
                until("the open folder is the choice",&|| field(NAME)==at.to_string_lossy());
                assert_eq!(rows(),2,"folders only");
                // a clipboard tool takes the focus before the window is told (#5493): it comes back, and what was selected still is
                let (me,ui,name)=(GetCurrentThreadId(),GetWindowThreadProcessId(h,null_mut()),GetDlgItem(h,NAME));
                let other=CreateWindowExW(0,w("STATIC").as_ptr(),null(),WS_POPUP,0,0,9,9,null_mut(),null_mut(),null_mut(),null());
                assert_ne!(AttachThreadInput(me,ui,1),0);
                for active in [true,false] {
                    SetFocus(name);
                    SendMessageW(name,EM_SETSEL,1,3);
                    PostMessageW(h,WM_COMMAND,LABEL as usize,0);
                    std::thread::sleep(Duration::from_millis(50)); // the loop has gone round
                    SetFocus(null_mut()); // gone without a word
                    SetFocus(other);
                    if active { for on in [WA_INACTIVE,WA_ACTIVE] { SendMessageW(h,WM_ACTIVATE,on as usize,0); } } else { SetFocus(h); }
                    assert_eq!(GetFocus(),name,"{active}");
                    assert_eq!(SendMessageW(name,EM_GETSEL,0,0),1|3<<16);
                }
                SetFocus(GetDlgItem(h,LIST));
                AttachThreadInput(me,ui,0);
                DestroyWindow(other);
                go(strings::this_pc());
                until("the drives",&|| field(NAME).is_empty() && rows()>0);
                press(IDOK); // This PC is no folder
                press(BACK);
                until("back",&|| field(NAME)==at.to_string_lossy());
                go(&at.join("gone").to_string_lossy());
                until("what went wrong",&|| !field(STATUS).is_empty() && !field(STATUS).contains("↑") && field(STATUS)!=strings::loading());
                assert!(field(LOCATION).ends_with("gone"),"a wrong path stays to be corrected");
                let name_new=|name:&str| {
                    press(NEW);
                    until("the new folder is there to be named",&|| SendDlgItemMessageW(h,LIST,LVM_GETEDITCONTROL,0,0)!=0);
                    let edit=SendDlgItemMessageW(h,LIST,LVM_GETEDITCONTROL,0,0) as HWND;
                    SendMessageW(edit,WM_SETTEXT,0,w(name).as_ptr() as _);
                    edit
                };
                // gone elsewhere while the name is typed: it is the new folder's, not that of a row of the other folder
                go(&at.join("One").to_string_lossy());
                until("into One",&|| field(NAME)==at.join("One").to_string_lossy()); // the address has it before the folder is open
                name_new("Inside");
                press(UP);
                until("up",&|| field(LOCATION)==at.to_string_lossy());
                assert!(at.join("One").join("Inside").is_dir() && at.join("One").is_dir() && at.join("Two").is_dir());
                assert!(!at.join("One").join(strings::new_folder()).exists());
                let edit=name_new("Shots");
                SendMessageW(edit,WM_KILLFOCUS,0,0); // "Select folder" right after typing: the field loses the focus,
                press(IDOK); // and the button is pressed before the folder has its name
            });
            let choice=show(null_mut(),Some(&root),&[],false,None);
            user.join().unwrap();
            assert_eq!(choice,Choice::File(shots.clone()));
            assert!(shots.is_dir());
            SetThreadDesktop(saved);
            CloseDesktop(desk);
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
