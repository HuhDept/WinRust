//! What a found name is to the person who searches: programs lead, then documents, Word and Excel files before the others,
//! loose .exe files follow, then what programs keep for themselves. A word like "report" is in thousands of names and a drive
//! answers with 100 of them, so this decides which ones are seen at all. The service walks records, the search window has
//! paths: both go by `Place::step`.
use winrust_common::search::{is_launchable_ext, path_tier};

/// What a hit is, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    /// A shortcut in the Start menu, on the desktop or in another folder somebody made. On the desktop a web link too: Steam puts games there as one.
    Program,
    /// A Word or Excel file in the user's own folders.
    OwnOffice,
    /// A Word or Excel file anywhere else.
    Office,
    /// Another document to read, such as a PDF or slides, in the user's own folders.
    OwnPaper,
    /// A folder in there, at the root of the drive or in the profile. After the documents: source code is full of folders with common names.
    OwnFolder,
    /// Another document to read anywhere else.
    Paper,
    /// Notes, mail, pictures, sound, video and archives in the user's own folders: many have the name of the document they came with.
    OwnLoose,
    /// The same anywhere else.
    Loose,
    /// A program without a shortcut, a script, a web link anywhere else.
    Executable,
    /// Any other file in the user's own folders, a folder one level below the root or the profile.
    OwnFile,
    Other,
    /// A part of something bigger, there by the thousand.
    Part,
}

/// Where a name lies, worked out folder by folder from the root of its drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Place {
    Root = 1,
    Users,
    Profile,
    /// In a folder that lies at the root or in the profile.
    Top,
    /// In one of the user's own folders.
    Own,
    Other,
    /// Among what Windows and the programs keep for themselves.
    Programs,
    Parts,
}

/// The user's own folders. These are their names on the disk, the same in every language.
const OWN: [&str; 6] = ["Desktop", "Documents", "Downloads", "Pictures", "Music", "Videos"];
/// At the root of a drive: Windows, and where programs and games are installed.
const INSTALLED: [&str; 11] = [
    "Windows", "Windows.old", "Program Files", "Program Files (x86)", "ProgramData", "Recovery", "SteamLibrary", "XboxGames", "EA Games", "Epic Games", "GOG Games",
];
const PARTS: [&str; 6] = ["node_modules", "site-packages", "__pycache__", "WinSxS", "WindowsApps", "$Recycle.Bin"];

fn is_one_of(name: &str, names: &[&str]) -> bool {
    names.iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// OneDrive, "OneDrive - Company": it can be moved to any folder.
fn is_onedrive(name: &str) -> bool {
    name.get(..8).is_some_and(|n| n.eq_ignore_ascii_case("OneDrive")) && (name.len() == 8 || name[8..].starts_with(" - "))
}

impl Place {
    /// The place of what lies in the folder `name`, which itself lies here.
    pub(crate) fn step(self, name: &str) -> Place {
        match self {
            Place::Parts => Place::Parts,
            _ if is_one_of(name, &PARTS) => Place::Parts,
            Place::Programs => Place::Programs,
            _ if name.starts_with(['.', '$']) || name.eq_ignore_ascii_case("AppData") => Place::Programs,
            Place::Root if is_one_of(name, &INSTALLED) => Place::Programs,
            Place::Own => Place::Own,
            _ if is_onedrive(name) => Place::Own,
            Place::Root if name.eq_ignore_ascii_case("Users") => Place::Users,
            Place::Users => Place::Profile,
            Place::Root | Place::Profile if is_one_of(name, &OWN) => Place::Own,
            Place::Root | Place::Profile => Place::Top,
            Place::Top | Place::Other => Place::Other,
        }
    }
}

/// The type at the end of a name, "" when there is none: a folder, or "Order no. 7", "1.2", "Rossi S.p.A. 2026".
fn extension(name: &str) -> &str {
    let type_like = |e: &str| (1..=12).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric()) && !e.bytes().all(|b| b.is_ascii_digit());
    name.rsplit_once('.').map(|(_, e)| e).filter(|e| type_like(e)).unwrap_or("")
}

/// What a person writes, scans, photographs, records or receives, not what a program or a build makes: what it is in the user's
/// own folders, and anywhere else. The row of the search card has types, too (rs-launcher/filter.rs): its test fails for one that is missing here.
fn document(name: &str, ext: &str) -> Option<(Kind, Kind)> {
    if name.starts_with("~$") {
        return None; // Office keeps it beside a file that is open, under that file's name and type
    }
    let mut lower = [0u8; 6];
    let e = lower.get_mut(..ext.len())?;
    e.copy_from_slice(ext.as_bytes());
    e.make_ascii_lowercase();
    match &*e {
        b"doc" | b"docx" | b"docm" | b"dot" | b"dotx" | b"rtf" | b"odt" | b"xls" | b"xlsx" | b"xlsm" | b"xlsb" | b"xltx" | b"ods" => Some((Kind::OwnOffice, Kind::Office)),
        b"pdf" | b"xps" | b"oxps" | b"epub" | b"one" | b"pages" | b"ppt" | b"pptx" | b"pptm" | b"pps" | b"ppsx" | b"odp" | b"p7m"
        | b"vsd" | b"vsdx" | b"drawio" | b"pub" | b"mpp" | b"mdb" | b"accdb" | b"dwg" | b"dxf" => Some((Kind::OwnPaper, Kind::Paper)),
        b"txt" | b"md" | b"csv" | b"rdp" | b"msg" | b"eml" | b"pst" | b"ics" | b"vcf"
        | b"jpg" | b"jpeg" | b"png" | b"gif" | b"bmp" | b"tif" | b"tiff" | b"webp" | b"heic" | b"psd" | b"ai"
        | b"mp3" | b"wav" | b"flac" | b"m4a" | b"aac" | b"ogg" | b"opus" | b"wma" | b"mp4" | b"m4v" | b"mkv" | b"avi" | b"mov" | b"wmv" | b"webm" | b"mpg" | b"mpeg"
        | b"zip" | b"rar" | b"7z" | b"iso" => Some((Kind::OwnLoose, Kind::Loose)),
        _ => None,
    }
}

/// `at`: where `name` lies. `path`: the whole path, asked for only when the name is a shortcut's.
pub(crate) fn kind(at: Place, name: &str, path: impl FnOnce() -> String) -> Kind {
    if at == Place::Parts {
        return Kind::Part;
    }
    let program = is_launchable_ext(name);
    if at == Place::Programs && !program {
        return Kind::Other; // most names of a drive: a single letter has millions of hits, so they are asked nothing else
    }
    let ext = extension(name);
    if ext.eq_ignore_ascii_case("lnk") {
        return match path_tier(&path().to_lowercase()) {
            0 => Kind::Program, // the Start menu lies among what programs keep for themselves
            1 if at != Place::Programs => Kind::Program,
            _ => Kind::Other,
        };
    }
    match at {
        Place::Own if ext.eq_ignore_ascii_case("url") && path().to_lowercase().contains("\\desktop\\") => Kind::Program,
        _ if program => Kind::Executable,
        _ if ext.is_empty() && is_one_of(name, &PARTS) => Kind::Part,
        Place::Own | Place::Root | Place::Users | Place::Profile if ext.is_empty() => Kind::OwnFolder,
        Place::Own => document(name, ext).map_or(Kind::OwnFile, |(own, _)| own),
        Place::Top if ext.is_empty() => Kind::OwnFile,
        _ => document(name, ext).map_or(Kind::Other, |(_, elsewhere)| elsewhere),
    }
}

/// The kind of a file or folder given by its whole path.
pub(crate) fn kind_of(path: &str) -> Kind {
    let (folder, name) = path.rsplit_once('\\').unwrap_or(("", path));
    let at = folder.split('\\').skip(1).fold(Place::Root, |at, n| at.step(n)); // without the drive
    kind(at, name, || path.to_string())
}

/// The files of a search as the window lists them. `ask_all` puts every .exe before every document, and sorts by name within that.
#[allow(dead_code)] // the search window's part
pub(crate) fn ordered(mut paths: Vec<String>) -> Vec<String> {
    paths.sort_by_cached_key(|p| kind_of(p));
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_has_its_kind() {
        for (want, paths) in [
            (Kind::Program, &[
                r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Word.lnk",
                r"C:\Users\me\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Tools\Word.LNK",
                r"C:\Users\me\Desktop\Word.lnk", r"C:\Users\Public\Desktop\Word.lnk",
                r"C:\Users\me\Desktop\Marvel Rivals.url", r"C:\Users\me\OneDrive\Desktop\Games\Marvel Rivals.URL",
                r"D:\Links\Word.lnk",
            ][..]),
            (Kind::OwnOffice, &[
                r"C:\Users\me\Documents\Offer.docx",
                r"C:\Users\me\OneDrive - Contoso\Clients\Rossi S.p.A\Offer.xlsx",
                r"D:\Documents\Offer.DOC",
            ]),
            (Kind::Office, &[
                r"C:\Users\me\house\costs.xls",
                r"C:\Work\2026\plan.docx",
            ]),
            (Kind::OwnPaper, &[
                r"C:\Users\me\OneDrive\Offer.PDF",
                r"C:\Users\me\Downloads\invoice.xml.p7m",
                r"C:\Users\me\Desktop\Slides.pptx",
            ]),
            (Kind::OwnLoose, &[
                r"D:\Cloud\onedrive - contoso\photo.jpg",
                r"C:\Users\me\Downloads\Offer.docx.zip",
                r"C:\Users\me\Documents\notes.txt",
                r"C:\Users\me\Documents\Export.csv",
                r"C:\Users\me\OneDrive\RE Offer.msg",
            ]),
            (Kind::OwnFolder, &[
                r"C:\Users\me\OneDrive - Contoso\Clients",
                r"C:\Users\me\Documents\Order no. 7",
                r"C:\Users\me\Documents\Release 1.2",
                r"C:\Users\me\projects",
                r"C:\Work",
            ]),
            (Kind::Paper, &[
                r"C:\Users\me\house\plan.pdf",
                r"C:\Work\2026\plan.pdf",
            ]),
            (Kind::Loose, &[
                r"D:\Old disk\Photos\sea.jpeg",
                r"C:\Work\2026\plan.zip",
            ]),
            (Kind::Executable, &[
                r"C:\Program Files\App\app.exe",
                r"C:\Users\me\AppData\Local\Programs\App\app.exe",
                r"C:\Users\me\Downloads\setup.exe",
                r"C:\Users\me\Downloads\Marvel Rivals.url",
                r"C:\Work\build.cmd",
                r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\App\Visit us.url",
            ]),
            (Kind::OwnFile, &[
                r"C:\Users\me\Documents\app\src\report.ts",
                r"C:\Users\me\Documents\~$Offer.docx",
                r"C:\Users\me\projects\app",
            ]),
            (Kind::Other, &[
                r"C:\Windows\System32\report.dll",
                r"C:\Program Files\App\readme.txt",
                r"C:\Users\me\AppData\Local\App\logo.png",
                r"C:\Users\me\AppData\Roaming\Microsoft\Windows\Recent\Offer.docx.lnk",
                r"C:\Users\me\AppData\Roaming\Microsoft\Office\Recent\Offer.docx.LNK",
                r"C:\Users\me\OneDrive - Contoso\app\.git\description.txt",
                r"D:\SteamLibrary\steamapps\common\Game\manual.pdf",
                r"C:\Users\me\projects\app\src\report.ts",
                r"C:\Users\me\projects\app\src",
                r"C:\Work\2026\~$plan.xlsx",
            ]),
            (Kind::Part, &[
                r"C:\Users\me\Documents\app\node_modules\pkg\README.md",
                r"C:\Users\me\Documents\app\node_modules",
                r"C:\Users\me\projects\app\node_modules\.bin\tool.cmd",
                r"C:\Windows\WinSxS\x\notepad.exe",
                r"C:\$Recycle.Bin\S-1-5-21\$R1.docx",
            ]),
        ] {
            for p in paths {
                assert_eq!(kind_of(p), want, "{p}");
            }
        }
    }

    #[test]
    fn names_that_only_look_like_it_are_not_the_users_folders() {
        for p in [r"C:\Users\me\OneDriveBackup\a.pdf", r"C:\Users\me\projects\Documents\a.pdf", r"C:\Users\Desktop\a.pdf", r"C:\Tools\Windows\a.pdf", r"C:\OneDrivé\a.pdf"] {
            assert_eq!(kind_of(p), Kind::Paper, "{p}");
        }
        assert_eq!(kind_of(r"C:\Users\me\AppData\Local\Microsoft\OneDrive\a.pdf"), Kind::Other);
    }

    #[test]
    fn word_and_excel_files_lead_the_documents_and_zips_end_them() {
        // one of each kind; by its name alone the .zip would be first
        let want = [
            r"C:\Users\me\Desktop\Offer.lnk",
            r"C:\Users\me\OneDrive - Contoso\The offers of 2026, final version.xlsx",
            r"C:\Work\All the offers of last year.docx",
            r"C:\Users\me\Documents\My offer.pdf",
            r"C:\Users\me\Documents\Offers",
            r"D:\Archive\An offer.pptx",
            r"C:\Users\me\Downloads\offer.zip",
            r"D:\Archive\offer.txt",
            r"C:\Program Files\Offer\offer.exe",
            r"C:\Users\me\OneDrive - Contoso\~$The offers of 2026, final version.xlsx",
            r"C:\Windows\offer.dll",
        ];
        let mut found = want.map(String::from).to_vec();
        found.reverse();
        assert_eq!(ordered(found), want);
    }

    #[test]
    fn the_window_lists_programs_and_documents_before_exe_files() {
        let found: Vec<String> = [
            r"C:\Users\me\Desktop\Budget.lnk",
            r"C:\Program Files\Budget\budget.exe",
            r"C:\Work\budget-tool.cmd",
            r"C:\Windows\System32\budget.dll",
            r"C:\Users\me\Documents\app\budget",
            r"C:\Users\me\OneDrive - Contoso\Budget 2026.xlsx",
            r"D:\Archive\budget.pdf",
            r"C:\Users\me\Documents\My budget.docx",
        ].map(String::from).to_vec();
        assert_eq!(ordered(found), [
            r"C:\Users\me\Desktop\Budget.lnk",
            r"C:\Users\me\OneDrive - Contoso\Budget 2026.xlsx",
            r"C:\Users\me\Documents\My budget.docx",
            r"C:\Users\me\Documents\app\budget",
            r"D:\Archive\budget.pdf",
            r"C:\Program Files\Budget\budget.exe",
            r"C:\Work\budget-tool.cmd",
            r"C:\Windows\System32\budget.dll",
        ]);
    }
}
