use windows_sys::Win32::{Foundation::CloseHandle, UI::WindowsAndMessaging::SW_HIDE};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ElevatedErr {
    Missing,
    Canceled,
    Blocked,
    Failed,
}

/// Runs `exe` with `args_str` silently elevated (`runas` + `SW_HIDE`), distinguishing user cancel vs antivirus/missing exe.
pub fn run_elevated_hidden(exe: &std::path::Path, args_str: &str) -> Result<u32, ElevatedErr> {
    use windows_sys::Win32::{
        Foundation::GetLastError,
        System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
    };
    if !exe.is_file() {
        return Err(ElevatedErr::Missing);
    }
    let _com = crate::apartment::Apartment::new(windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let args = wide(args_str);
    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = SEE_MASK_NOCLOSEPROCESS;
    sei.lpVerb = verb.as_ptr();
    sei.lpFile = file.as_ptr();
    sei.lpParameters = args.as_ptr();
    sei.nShow = SW_HIDE;
    if unsafe { ShellExecuteExW(&mut sei) } == 0 || sei.hProcess.is_null() {
        let err = unsafe { GetLastError() };
        return Err(match err {
            1223 => ElevatedErr::Canceled, // ERROR_CANCELLED
            225 | 226 => ElevatedErr::Blocked, // ERROR_VIRUS_INFECTED | ERROR_VIRUS_DELETED
            2 | 3 => ElevatedErr::Missing, // ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND
            _ => ElevatedErr::Failed,
        });
    }
    let mut code = 1u32;
    unsafe {
        WaitForSingleObject(sei.hProcess, INFINITE);
        let read = GetExitCodeProcess(sei.hProcess, &mut code);
        CloseHandle(sei.hProcess);
        if read != 0 { Ok(code) } else { Err(ElevatedErr::Failed) }
    }
}
