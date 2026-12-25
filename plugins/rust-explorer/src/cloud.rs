//! Google Drive's rows in the left pane, next to OneDrive. Google Drive for desktop shows the files as a virtual drive
//! (G: unless changed) or in a folder; it sets no environment variable as OneDrive does, so both are found by name.
use std::{collections::HashSet, path::{Path, PathBuf}};
use winrust_common::reg;

/// Cloud programs list themselves here for Explorer's pane; the folder is in the CLSID's property bag
/// (learn.microsoft.com/windows/win32/shell/integrate-cloud-storage).
const PANE: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Desktop\NameSpace";

fn is_google(name: &str) -> bool { name.to_lowercase().contains("google drive") }

/// (name, folder) of the programs in Explorer's pane; the ones without a folder of their own are left out.
pub fn pane_folders() -> Vec<(String, PathBuf)> {
    reg::subkeys(PANE).into_iter().filter_map(|id| {
        let name = reg::get_text(&format!(r"{PANE}\{id}"), "")?;
        let dir = reg::get_text(&format!(r"HKCU\Software\Classes\CLSID\{id}\Instance\InitPropertyBag"), "TargetFolderPath")?;
        Some((name, expand(&dir, |v| std::env::var(v).ok())))
    }).collect()
}

/// `%NAME%` replaced by its value; an unknown name stays as it is.
fn expand(s: &str, var: impl Fn(&str) -> Option<String>) -> PathBuf {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        let Some(len) = rest[a + 1..].find('%') else { break };
        match var(&rest[a + 1..a + 1 + len]) {
            Some(v) => { out += &rest[..a]; out += &v; rest = &rest[a + len + 2..]; }
            None => { out += &rest[..a + 1 + len]; rest = &rest[a + 1 + len..]; } // its closing % may open the next name
        }
    }
    (out + rest).into()
}

/// The rows (title, path): `drives` = (root, volume label), `folders` = `pane_folders`. One row for each place; a folder
/// on a Google drive is already behind that drive's row. With several accounts the titles say which is which.
pub fn google_rows<'a>(drives: impl Iterator<Item = (&'a str, &'a str)>, folders: &[(String, PathBuf)]) -> Vec<(String, PathBuf)> {
    let key = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let mut rows: Vec<(String, PathBuf)> = drives.filter(|(_, label)| is_google(label))
        .map(|(root, _)| (root.trim_end_matches('\\').into(), root.into())).collect();
    let roots: Vec<PathBuf> = rows.iter().map(|(_, p)| key(p)).collect();
    let mut seen = HashSet::new();
    for (_, dir) in folders.iter().filter(|(name, _)| is_google(name)) {
        let k = key(dir);
        if roots.iter().any(|r| k.starts_with(r)) || !seen.insert(k) { continue; }
        rows.push((dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy().into_owned(), dir.clone()));
    }
    let one = rows.len() == 1;
    rows.into_iter().map(|(which, p)| (if one { "Google Drive".into() } else { format!("Google Drive ({which})") }, p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(drives: &[(&str, &str)], folders: &[(&str, &str)]) -> Vec<(String, String)> {
        let folders: Vec<_> = folders.iter().map(|(n, p)| (n.to_string(), PathBuf::from(p))).collect();
        google_rows(drives.iter().copied(), &folders).into_iter().map(|(t, p)| (t, p.to_string_lossy().into_owned())).collect()
    }
    fn row(t: &str, p: &str) -> (String, String) { (t.into(), p.into()) }

    #[test]
    fn finds_the_virtual_drive_by_its_label() {
        assert_eq!(rows(&[("C:\\", ""), ("G:\\", "Google Drive")], &[]), [row("Google Drive", "G:\\")]);
        assert!(rows(&[("C:\\", ""), ("D:\\", "New Volume")], &[("OneDrive - Personal", r"C:\Users\me\OneDrive")]).is_empty());
    }

    #[test]
    fn finds_the_folder_when_there_is_no_drive() {
        assert_eq!(rows(&[("C:\\", "")], &[("Google Drive", r"C:\Users\me\My Drive")]), [row("Google Drive", r"C:\Users\me\My Drive")]);
    }

    #[test]
    fn a_place_gets_one_row() {
        let folders = [("Google Drive", r"g:\My Drive"), ("Google Drive", "G:\\"), ("Google Drive", r"D:\Cloud"), ("Google Drive", r"d:\cloud")];
        assert_eq!(rows(&[("G:\\", "Google Drive")], &folders), [row("Google Drive (G:)", "G:\\"), row("Google Drive (Cloud)", r"D:\Cloud")]);
    }

    #[test]
    fn several_accounts_say_which_drive() {
        assert_eq!(rows(&[("G:\\", "Google Drive"), ("H:\\", "me@example.com - Google Drive")], &[]),
            [row("Google Drive (G:)", "G:\\"), row("Google Drive (H:)", "H:\\")]);
    }

    #[test]
    fn expands_variables_and_keeps_the_rest() {
        let var = |v: &str| (v == "USERPROFILE").then(|| r"C:\Users\me".to_string());
        assert_eq!(expand(r"%USERPROFILE%\Drive", var), PathBuf::from(r"C:\Users\me\Drive"));
        assert_eq!(expand(r"D:\100% mine\%USERPROFILE%", var), PathBuf::from(r"D:\100% mine\C:\Users\me"));
        assert_eq!(expand(r"%NOPE%\x", var), PathBuf::from(r"%NOPE%\x"));
        assert_eq!(expand("D:\\50%", var), PathBuf::from("D:\\50%"));
    }

    #[test]
    fn the_registered_folders_are_whole_paths() {
        for (name, dir) in pane_folders() { assert!(dir.is_absolute(), "{name}: {}", dir.display()); }
    }
}
