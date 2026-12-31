//! Programs that live inside explorer.exe (Stardock Fences and its kind): with Explorer replaced they have nothing to attach to (#1749).
use winrust_common::trf;

/// How their names in the list of installed programs start, without the maker's.
const GUESTS: [&str; 6] = ["Fences", "Start11", "StartAllBack", "StartIsBack", "ExplorerPatcher", "Open-Shell"];

/// Is it one of them? The name goes on with a version or nothing ("Stardock Fences 5", "StartIsBack++"), not with more letters.
fn is_guest(name: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    let name = name.strip_prefix("stardock ").unwrap_or(&name);
    GUESTS.iter().any(|g| name.strip_prefix(&g.to_ascii_lowercase()).is_some_and(|rest| !rest.starts_with(char::is_alphanumeric)))
}

/// The note for the question before the install; None when no such program is among the `installed` names.
pub(crate) fn note(installed: impl IntoIterator<Item = String>) -> Option<String> {
    let mut found: Vec<String> = installed.into_iter().filter(|n| is_guest(n)).map(|n| n.trim().to_string()).collect();
    found.sort();
    found.dedup(); // listed for the PC and for a user, or in both registry views
    (!found.is_empty()).then(|| trf!("installer.will_stop_working_programs_like_this_liv", found.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_programs_by_their_installed_names() {
        for n in ["Stardock Fences 4", "Stardock Fences 5", "Fences", " fences 3 ", "Stardock Start11", "StartAllBack", "StartIsBack++", "ExplorerPatcher", "Open-Shell"] {
            assert!(is_guest(n), "{n}");
        }
        for n in ["", "Stardock DeskScapes", "FencesBackup", "My Fences", "Start110", "Everything", "Notepad++"] {
            assert!(!is_guest(n), "{n}");
        }
    }

    #[test]
    fn the_note_names_each_program_once_and_is_absent_without_one() {
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(note(names(&["7-Zip", "Notepad++"])), None);
        let text = note(names(&["StartAllBack", "7-Zip", "Stardock Fences 5", "StartAllBack"])).unwrap();
        assert!(text.contains(": Stardock Fences 5, StartAllBack."), "{text}");
        assert!(!text.contains("7-Zip"), "{text}");
    }
}
