use super::*;
use crate::desktop_identity::{ProcessIdentity, SidBytes, is_desktop_cmdline, read_process_identity, should_terminate_desktop};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

fn sample_sid(sub_auth: u32) -> SidBytes {
    let mut raw = vec![1u8, 1, 0, 0, 0, 0, 0, 5]; // S-1-5-<sub_auth>
    raw.extend_from_slice(&sub_auth.to_le_bytes());
    unsafe { SidBytes::copy_from_bounded(raw.as_ptr(), raw.len()) }.expect("valid SID")
}

fn id(session: Option<u32>, sid: Option<u32>, exe: Option<&str>, cmd: Option<&str>) -> ProcessIdentity {
    ProcessIdentity {
        session_id: session,
        user_sid: sid.map(sample_sid),
        exe_path: exe.map(str::to_string),
        cmdline: cmd.map(str::to_string),
    }
}

#[test]
fn parse_saved_taskbar_state_accepts_only_valid_mode_bits() {
    assert_eq!(parse_saved_taskbar_state("0\n"), Some(0));
    assert_eq!(parse_saved_taskbar_state("1"), Some(1));
    assert_eq!(parse_saved_taskbar_state(" 2 "), Some(2));
    assert_eq!(parse_saved_taskbar_state("3"), Some(3));
    for bad in ["4", "999", "-1", "", "bad"] {
        assert_eq!(parse_saved_taskbar_state(bad), None, "bad={bad:?}");
    }
}

#[test]
fn command_line_parser_matches_rust_explorer_first_arg_exact() {
    // Valid first-argument --desktop (quoted path with spaces, trailing args, escaped backslash before quote).
    assert!(is_desktop_cmdline(r#""C:\Program Files\rust-explorer\rust-explorer.exe" --desktop"#));
    assert!(is_desktop_cmdline(r#""C:\Program Files\rust-explorer\rust-explorer.exe" --desktop --from-session-user"#));
    assert!(is_desktop_cmdline(r"C:\wsb-app\rust-explorer.exe --desktop"));
    assert!(is_desktop_cmdline(r#""C:\Program Files\rust-explorer\rust-explorer.exe"   "--desktop" extra"#));
    // Misplaced, wrong-case, partial, or unrelated arguments must NOT match.
    assert!(!is_desktop_cmdline(r#""C:\Program Files\rust-explorer\rust-explorer.exe" C:\Windows --desktop"#));
    assert!(!is_desktop_cmdline(r#""C:\Program Files\rust-explorer\rust-explorer.exe" --other --desktop"#));
    assert!(!is_desktop_cmdline(r#""C:\Program Files\rust-explorer\rust-explorer.exe" --DESKTOP"#));
    assert!(!is_desktop_cmdline(r#""C:\Program Files\rust-explorer\rust-explorer.exe" --desktop=1"#));
    assert!(!is_desktop_cmdline(r#"rust-explorer.exe "C:\Users\me\my--desktop""#));
    assert!(!is_desktop_cmdline(r"rust-explorer.exe C:\Windows"));
    assert!(!is_desktop_cmdline(r#""C:\Program Files\rust-explorer\rust-explorer.exe""#));
    assert!(!is_desktop_cmdline(""));
}

#[test]
fn desktop_identity_policy_fails_closed_on_missing_or_mismatched_metadata() {
    let expected = vec![
        PathBuf::from(r"C:\Program Files\rust-explorer\rust-explorer.exe"),
        PathBuf::from(r"C:\wsb-app\rust-explorer.exe"),
    ];
    let mine = id(Some(1), Some(1001), None, None);
    let good = id(
        Some(1),
        Some(1001),
        Some(r"\\?\c:\program files\rust-explorer\rust-explorer.exe"),
        Some(r#""C:\Program Files\rust-explorer\rust-explorer.exe" --desktop"#),
    );
    assert!(should_terminate_desktop(&mine, &good, &expected));

    // Any inaccessible metadata field fails closed.
    assert!(!should_terminate_desktop(&id(None, Some(1001), None, None), &good, &expected));
    assert!(!should_terminate_desktop(&id(Some(1), None, None, None), &good, &expected));
    assert!(!should_terminate_desktop(&mine, &id(None, Some(1001), good.exe_path.as_deref(), good.cmdline.as_deref()), &expected));
    assert!(!should_terminate_desktop(&mine, &id(Some(1), None, good.exe_path.as_deref(), good.cmdline.as_deref()), &expected));
    assert!(!should_terminate_desktop(&mine, &id(Some(1), Some(1001), None, good.cmdline.as_deref()), &expected));
    assert!(!should_terminate_desktop(&mine, &id(Some(1), Some(1001), good.exe_path.as_deref(), None), &expected));

    // Session, SID, path, or misplaced arg mismatches fail closed.
    assert!(!should_terminate_desktop(&mine, &id(Some(2), Some(1001), good.exe_path.as_deref(), good.cmdline.as_deref()), &expected));
    assert!(!should_terminate_desktop(&mine, &id(Some(1), Some(1002), good.exe_path.as_deref(), good.cmdline.as_deref()), &expected));
    assert!(!should_terminate_desktop(&mine, &id(Some(1), Some(1001), Some(r"C:\wsb-spoof\rust-explorer.exe"), good.cmdline.as_deref()), &expected));
    assert!(!should_terminate_desktop(&mine, &id(Some(1), Some(1001), good.exe_path.as_deref(), Some(r"rust-explorer.exe C:\Windows --desktop")), &expected));
}

#[test]
fn sid_bytes_survives_move_and_rejects_invalid_buffers() {
    let copied = {
        let mut stack_sid = [1u8, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0]; // S-1-5-18 (SYSTEM)
        let res = unsafe { SidBytes::copy_from_bounded(stack_sid.as_ptr(), stack_sid.len()) };
        stack_sid.fill(0xAA); // Overwrite source buffer before returning to confirm owned heap copy.
        res.expect("valid SID")
    };
    let moved = copied.clone();
    assert_eq!(moved, sample_sid(18));
    assert_ne!(moved, sample_sid(19));

    // Reject null, empty, truncated, and invalid-revision/count SID buffers safely within bounds.
    assert_eq!(unsafe { SidBytes::copy_from_bounded(std::ptr::null(), 0) }, None);
    let short = [1u8, 1, 0, 0];
    assert_eq!(unsafe { SidBytes::copy_from_bounded(short.as_ptr(), short.len()) }, None);
    let trunc = [1u8, 1, 0, 0, 0, 0, 0, 5, 18, 0];
    assert_eq!(unsafe { SidBytes::copy_from_bounded(trunc.as_ptr(), trunc.len()) }, None);
    let bad_rev = [2u8, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
    assert_eq!(unsafe { SidBytes::copy_from_bounded(bad_rev.as_ptr(), bad_rev.len()) }, None);
    let bad_count = [1u8, 16, 0, 0, 0, 0, 0, 5];
    assert_eq!(unsafe { SidBytes::copy_from_bounded(bad_count.as_ptr(), bad_count.len()) }, None);

    // Current process token identity reads consistently and survives move/heap reallocation.
    let first = unsafe { read_process_identity(GetCurrentProcess(), true) };
    let second = unsafe { read_process_identity(GetCurrentProcess(), true) };
    assert!(first.session_id.is_some());
    assert!(first.user_sid.is_some());
    assert_eq!(first.session_id, second.session_id);
    assert_eq!(first.user_sid, second.user_sid);
    assert!(first.cmdline.is_some_and(|c| !c.is_empty()), "ProcessCommandLineInformation must read current process cmdline");
}

#[test]
fn conditional_restore_only_touches_taskbar_when_valid_backup_exists() {
    use std::cell::RefCell;
    let actions = RefCell::new(Vec::new());
    // Missing or corrupt backup must neither alter ABM_SETSTATE nor show a third-party-hidden native tray.
    for raw in [None, Some(""), Some("999"), Some("bad")] {
        actions.borrow_mut().clear();
        let ok = restore_from_backup_with(
            raw,
            |_| { actions.borrow_mut().push("set"); true },
            || actions.borrow_mut().push("show"),
            || actions.borrow_mut().push("rm"),
        );
        assert!(!ok && actions.borrow().is_empty(), "raw={raw:?} actions={:?}", actions.borrow());
    }
    // Valid saved=0 or saved=1 applies, shows, and removes backup only when verification succeeds.
    for raw in [Some("0"), Some("1\n")] {
        actions.borrow_mut().clear();
        assert!(restore_from_backup_with(
            raw,
            |_| { actions.borrow_mut().push("set"); true },
            || actions.borrow_mut().push("show"),
            || actions.borrow_mut().push("rm"),
        ));
        assert_eq!(*actions.borrow(), vec!["set", "show", "rm"]);
    }
    // Verification failure leaves backup in place and does not force ShowWindow.
    actions.borrow_mut().clear();
    assert!(!restore_from_backup_with(
        Some("0"),
        |_| { actions.borrow_mut().push("set"); false },
        || actions.borrow_mut().push("show"),
        || actions.borrow_mut().push("rm"),
    ));
    assert_eq!(*actions.borrow(), vec!["set"]);
}
