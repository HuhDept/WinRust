//! Offer virtual ZIP entries before falling back to extraction on disk.
use super::*;

fn zip_data(hwnd: HWND, paths: &[PathBuf]) -> Option<IDataObject> {
    let (archive, _) = crate::actions::zip_names(paths)?;
    if !archive.extension()?.eq_ignore_ascii_case("zip") || paths.windows(2).any(|p| p[0].parent() != p[1].parent()) {
        return None;
    }
    let data = super::drop_util::drag_data(hwnd, paths).ok()?;
    // Query only. Asking for file contents here would start extraction before the drop.
    (super::fileop::has_virtual_files(&data) && !super::drop_util::has_hdrop_format(&data)).then_some(data)
}

/// None means the existing archive path should handle this selection. Once OLE starts,
/// cancellation or a rejected drop must never launch a second drag or touch the clipboard.
pub fn try_zip_drag(h: *mut c_void, list: *mut c_void, paths: &[PathBuf]) -> Option<Result<()>> {
    let hwnd = HWND(h);
    let data = zip_data(hwnd, paths)?;
    Some(super::drop_util::drag_object(hwnd, list, &data, DROPEFFECT_COPY).map(|_| ()))
}

#[test]
#[ignore = "requires the Windows compressed folders shell extension"]
fn zip_drag_to_folder() {
    use std::fs;
    unsafe { OleInitialize(None).unwrap() };
    let root = std::env::temp_dir().join(format!("winrust-ole-test-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dest = root.join("out");
    fs::create_dir(&dest).unwrap();
    let archive = root.join("test.zip");
    let mut w = crate::zipx::Writer::new(fs::File::create(&archive).unwrap());
    let bytes = vec![42; (32 << 20) + 1];
    w.add_prepared(crate::zipx::prepare_bytes("large.bin".into(), &archive, bytes.clone())).unwrap();
    w.add_prepared(crate::zipx::prepare_bytes("dir/test.txt".into(), &archive, b"test".to_vec())).unwrap();
    drop(w.finish().unwrap());
    let paths = [archive.join("large.bin"), archive.join("dir")];
    assert!(zip_data(HWND::default(), std::slice::from_ref(&archive)).is_none());
    assert!(zip_data(HWND::default(), &[archive.join("dir").join("test.txt"), paths[0].clone()]).is_none());
    let data = zip_data(HWND::default(), &paths).unwrap();
    assert!(super::fileop::has_virtual_files(&data));
    assert!(!super::drop_util::has_hdrop_format(&data));
    assert!(dest.read_dir().unwrap().next().is_none());
    assert!(super::fileop::paste_data_object(HWND::default(), &data, &dest).unwrap());
    assert!(fs::read(dest.join("large.bin")).unwrap() == bytes);
    assert_eq!(fs::read(dest.join("dir/test.txt")).unwrap(), b"test");
    drop(data);
    let nested = zip_data(HWND::default(), &[archive.join("dir").join("test.txt")]).unwrap();
    assert!(super::fileop::paste_data_object(HWND::default(), &nested, &dest).unwrap());
    assert_eq!(fs::read(dest.join("test.txt")).unwrap(), b"test");
    drop(nested);
    fs::remove_dir_all(root).unwrap();
    unsafe { OleUninitialize() };
}
