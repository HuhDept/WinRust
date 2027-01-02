//! Voice Input (TinyASR) language picker and on-demand model manager inside Sound settings.

use crate::*;
use flate2::read::GzDecoder;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MODELS_JSON: &str = include_str!("../../voice-input/models.json");
const RUNTIME_VERSION: u32 = 11;

#[derive(Clone)]
struct LangEntry {
    code: String,
    name: String,
    pack_file: String,
    url: String,
}

struct Catalog {
    vad_file: String,
    vad_url: String,
    langs: Vec<LangEntry>,
}

struct VoiceState {
    selected: Option<usize>,
    downloading: Option<String>,
}

static STATE: Mutex<VoiceState> = Mutex::new(VoiceState {
    selected: None,
    downloading: None,
});

fn txt(ru: &'static str, en: &'static str, tw: &'static str, zh: &'static str) -> &'static str {
    match lang!() {
        winrust_common::Lang::Ru => ru,
        winrust_common::Lang::ZhTw => tw,
        winrust_common::Lang::Zh => zh,
        _ => en,
    }
}

const LANG_NAMES: &[(&str, &str)] = &[
    ("af", "Afrikaans"), ("am", "Amharic"), ("ar", "Arabic"), ("as", "Assamese"), ("az", "Azerbaijani"),
    ("ba", "Bashkir"), ("be", "Belarusian"), ("bg", "Bulgarian"), ("bn", "Bengali"), ("bs", "Bosnian"),
    ("cs", "Czech"), ("da", "Danish"), ("de", "German"), ("el", "Greek"), ("en", "English"),
    ("es", "Spanish"), ("et", "Estonian"), ("fa", "Persian"), ("fi", "Finnish"), ("fr", "French"),
    ("gu", "Gujarati"), ("he", "Hebrew"), ("hi", "Hindi"), ("hr", "Croatian"), ("hu", "Hungarian"),
    ("hy", "Armenian"), ("id", "Indonesian"), ("is", "Icelandic"), ("it", "Italian"), ("ja", "Japanese"),
    ("ka", "Georgian"), ("kk", "Kazakh"), ("km", "Khmer"), ("kn", "Kannada"), ("ko", "Korean"),
    ("ku", "Kurdish"), ("ky", "Kyrgyz"), ("lo", "Lao"), ("lt", "Lithuanian"), ("lv", "Latvian"),
    ("mk", "Macedonian"), ("ml", "Malayalam"), ("mn", "Mongolian"), ("mr", "Marathi"), ("ms", "Malay"),
    ("my", "Burmese"), ("nl", "Dutch"), ("no-Bokmål", "Norwegian (Bokmål)"), ("no-Nynorsk", "Norwegian (Nynorsk)"),
    ("or", "Odia"), ("pa", "Punjabi"), ("pl", "Polish"), ("pt", "Portuguese"), ("ro", "Romanian"),
    ("ru", "Russian"), ("si", "Sinhala"), ("sk", "Slovak"), ("sl", "Slovenian"), ("sq", "Albanian"),
    ("sr", "Serbian"), ("sv", "Swedish"), ("ta", "Tamil"), ("te", "Telugu"), ("tg", "Tajik"),
    ("th", "Thai"), ("tk", "Turkmen"), ("tr", "Turkish"), ("tt", "Tatar"), ("uk", "Ukrainian"),
    ("ur", "Urdu"), ("uz", "Uzbek"), ("vi", "Vietnamese"), ("yue", "Cantonese"),
    ("zh-Hans", "Chinese (Simplified)"), ("zh-Hant", "Chinese (Traditional)"),
];

fn display_name(code: &str) -> String {
    LANG_NAMES.iter().find(|(k, _)| *k == code).map_or(code, |(_, v)| *v).to_owned()
}

fn unpacked_name(url: &str) -> Option<String> {
    let base = url.rsplit('/').next()?;
    let stripped = base.strip_suffix(".gz").unwrap_or(base);
    (!stripped.is_empty() && !stripped.contains(['\\', '/', ':']) && !stripped.starts_with('.'))
        .then(|| stripped.to_owned())
}

fn extract_str(line: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let rest = line.split_once(&needle)?.1;
    let q1 = rest.find('"')? + 1;
    let after = &rest[q1..];
    let q2 = after.find('"')?;
    Some(after[..q2].to_owned())
}

fn extract_u32(line: &str, key: &str) -> Option<u32> {
    let needle = format!("\"{key}\"");
    let rest = line.split_once(&needle)?.1;
    let digits: String = rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn extract_array(line: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\"");
    let Some((_, rest)) = line.split_once(&needle) else { return Vec::new(); };
    let Some((_, after_open)) = rest.split_once('[') else { return Vec::new(); };
    let Some((inside, _)) = after_open.split_once(']') else { return Vec::new(); };
    let mut out = Vec::new();
    let mut it = inside.split('"');
    let _ = it.next();
    while let Some(item) = it.next() {
        out.push(item.to_owned());
        let _ = it.next();
    }
    out
}

fn parse_catalog(json: &str) -> Catalog {
    let mut vad_file = String::new();
    let mut vad_url = String::new();
    let mut vad_ver = 0u32;
    let mut best: BTreeMap<String, (u32, usize, usize, Vec<String>, String, String)> = BTreeMap::new();

    for (idx, line) in json.lines().enumerate() {
        let line = line.trim();
        if !line.starts_with('{') { continue; }
        let Some(ver) = extract_u32(line, "version") else { continue; };
        if ver > RUNTIME_VERSION { continue; }
        let Some(url) = extract_str(line, "model") else { continue; };
        let tags = extract_array(line, "languages");
        if tags.iter().any(|t| t == "silero-vad") {
            if let Some(f) = unpacked_name(&url) && ver >= vad_ver {
                vad_ver = ver;
                vad_file = f;
                vad_url = url;
            }
            continue;
        }
        if !url.ends_with(".tzf.gz") { continue; }
        let Some(pack) = unpacked_name(&url) else { continue; };
        let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for tag in tags {
            let base = tag.split(['-', '_']).next().unwrap_or(&tag).to_ascii_lowercase();
            grouped.entry(base).or_default().push(tag);
        }
        for (base, variants) in grouped {
            let replace = match best.get(&base) {
                None => true,
                Some((v, count, prev_idx, _, _, _)) => {
                    (ver, variants.len(), usize::MAX - idx) > (*v, *count, usize::MAX - *prev_idx)
                }
            };
            if replace {
                best.insert(base, (ver, variants.len(), idx, variants, pack.clone(), url.clone()));
            }
        }
    }

    let mut langs = Vec::new();
    for (base, (_, _, _, variants, pack_file, url)) in best {
        let split = (base == "zh" && variants.iter().any(|v| v == "zh-Hans") && variants.iter().any(|v| v == "zh-Hant"))
            || (base == "no" && variants.iter().any(|v| v == "no-Bokmål") && variants.iter().any(|v| v == "no-Nynorsk"));
        if split {
            for tag in variants {
                langs.push(LangEntry { name: display_name(&tag), code: tag, pack_file: pack_file.clone(), url: url.clone() });
            }
        } else {
            langs.push(LangEntry { name: display_name(&base), code: base, pack_file, url });
        }
    }
    langs.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.code.cmp(&b.code)));
    Catalog { vad_file, vad_url, langs }
}

fn catalog() -> &'static Catalog {
    static CAT: OnceLock<Catalog> = OnceLock::new();
    CAT.get_or_init(|| parse_catalog(MODELS_JSON))
}

fn root_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|b| PathBuf::from(b).join("WinRust").join("VoiceInput"))
}

fn non_empty(p: &Path) -> bool {
    fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0)
}

fn is_installed(e: &LangEntry) -> bool {
    let Some(r) = root_dir() else { return false; };
    let models = r.join("models");
    non_empty(&models.join(&catalog().vad_file)) && non_empty(&models.join(&e.pack_file))
}

fn active_code() -> Option<String> {
    let r = root_dir()?;
    let code = fs::read_to_string(r.join("active.txt")).ok()?.trim().to_owned();
    let entry = catalog().langs.iter().find(|e| e.code.eq_ignore_ascii_case(&code))?;
    is_installed(entry).then(|| entry.code.clone())
}

fn write_active(code: &str) -> Result<(), String> {
    let r = root_dir().ok_or_else(|| "LOCALAPPDATA is unavailable".to_owned())?;
    fs::create_dir_all(&r).map_err(|e| e.to_string())?;
    let p = r.join("active.txt");
    let tmp = p.with_extension(format!("tmp.{}", std::process::id()));
    fs::write(&tmp, format!("{code}\n")).map_err(|e| e.to_string())?;
    if fs::rename(&tmp, &p).is_err() {
        let _ = fs::remove_file(&p);
        fs::rename(&tmp, &p).map_err(|e| { let _ = fs::remove_file(&tmp); e.to_string() })?;
    }
    Ok(())
}

fn selected_index() -> usize {
    let cat = catalog();
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = st.selected && i < cat.langs.len() {
        return i;
    }
    let initial = active_code()
        .and_then(|c| cat.langs.iter().position(|e| e.code == c))
        .or_else(|| cat.langs.iter().position(|e| e.code == "en"))
        .unwrap_or(0);
    st.selected = Some(initial);
    initial
}

pub(crate) fn lang_text() -> String {
    let cat = catalog();
    let entry = &cat.langs[selected_index()];
    let badge = if active_code().as_deref() == Some(entry.code.as_str()) {
        txt("Активен", "Active", "使用中", "使用中")
    } else if is_installed(entry) {
        txt("Скачано", "Downloaded", "已下載", "已下载")
    } else {
        txt("Не скачано", "Not downloaded", "尚未下載", "未下载")
    };
    format!("{} ({}) · {badge}", entry.name, entry.code)
}

pub(crate) fn choices() -> (Vec<String>, Option<usize>) {
    let cat = catalog();
    let active = active_code();
    let items = cat.langs.iter().map(|e| {
        if active.as_deref() == Some(e.code.as_str()) {
            format!("{} ({}) · {}", e.name, e.code, txt("Активен", "Active", "使用中", "使用中"))
        } else if is_installed(e) {
            format!("{} ({}) · {}", e.name, e.code, txt("Скачано", "Downloaded", "已下載", "已下载"))
        } else {
            format!("{} ({})", e.name, e.code)
        }
    }).collect();
    (items, Some(selected_index()))
}

pub(crate) fn choose(idx: usize) {
    let cat = catalog();
    let Some(entry) = cat.langs.get(idx) else { return; };
    STATE.lock().unwrap_or_else(|e| e.into_inner()).selected = Some(idx);
    if is_installed(entry) {
        let _ = write_active(&entry.code);
    }
    ping();
}

pub(crate) fn rows() -> Vec<Row> {
    let cat = catalog();
    if cat.langs.is_empty() {
        return Vec::new();
    }
    let entry = &cat.langs[selected_index()];
    let downloading = STATE.lock().unwrap_or_else(|e| e.into_inner()).downloading.clone();
    let installed = is_installed(entry);
    let mut out = vec![
        Row::Header(txt("Голосовой ввод", "Voice input", "語音輸入", "语音输入").into()),
        Row::Cycle(txt("Язык", "Language", "語言", "语言").into(), lang_text, Op::VoiceLang),
    ];
    if let Some(name) = downloading {
        out.push(Row::Info(
            txt("Статус", "Status", "狀態", "状态").into(),
            txt("Скачивание {n}…", "Downloading {n}…", "正在下載 {n}…", "正在下载 {n}…").replace("{n}", &name),
        ));
    } else if !installed {
        out.push(Row::Item(
            txt("Скачать {n}", "Download {n}", "下載 {n}", "下载 {n}").replace("{n}", &entry.name),
            entry.pack_file.clone(),
            Cmd::VoiceDownload,
        ));
    } else {
        out.push(Row::Item(
            txt("Удалить {n}", "Remove {n}", "移除 {n}", "移除 {n}").replace("{n}", &entry.name),
            entry.pack_file.clone(),
            Cmd::VoiceRemove,
        ));
    }
    out
}

fn fetch_and_unpack(url: &str, dest: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    if !url.starts_with("https://") || url.len() > 2048 || url.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err("Invalid model URL".to_owned());
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let gz = dest.with_extension(format!("gz.tmp.{}", std::process::id()));
    let out = Command::new("curl.exe")
        .creation_flags(0x08000000)
        .args(["--fail", "--location", "--silent", "--show-error", "--proto", "=https", "--proto-redir", "=https", "--output"])
        .arg(&gz).arg("--").arg(url)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped())
        .output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let _ = fs::remove_file(&gz);
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(if err.is_empty() { format!("curl failed: {}", out.status) } else { err });
    }
    let tmp = dest.with_extension(format!("tmp.{}", std::process::id()));
    let res = (|| -> io::Result<()> {
        let mut dec = GzDecoder::new(File::open(&gz)?);
        let mut f = File::create(&tmp)?;
        if io::copy(&mut dec, &mut f)? == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "empty model"));
        }
        f.flush()?;
        f.sync_all()
    })();
    let _ = fs::remove_file(&gz);
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    if fs::rename(&tmp, dest).is_err() {
        let _ = fs::remove_file(dest);
        fs::rename(&tmp, dest).map_err(|e| { let _ = fs::remove_file(&tmp); e.to_string() })?;
    }
    Ok(())
}

pub(crate) fn download() {
    let entry = catalog().langs[selected_index()].clone();
    {
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if st.downloading.is_some() { return; }
        st.downloading = Some(entry.name.clone());
    }
    ping();
    std::thread::spawn(move || {
        let result = (|| -> Result<(), String> {
            let root = root_dir().ok_or_else(|| "LOCALAPPDATA is unavailable".to_owned())?;
            let models = root.join("models");
            let vad = models.join(&catalog().vad_file);
            if !non_empty(&vad) {
                fetch_and_unpack(&catalog().vad_url, &vad)?;
            }
            let pack = models.join(&entry.pack_file);
            if !non_empty(&pack) {
                fetch_and_unpack(&entry.url, &pack)?;
            }
            write_active(&entry.code)
        })();
        STATE.lock().unwrap_or_else(|e| e.into_inner()).downloading = None;
        match result {
            Ok(()) => note(txt("Язык {n} готов к использованию", "{n} is ready for Voice Input", "{n} 已就緒，可供語音輸入使用", "{n} 已就绪，可用于语音输入").replace("{n}", &entry.name)),
            Err(e) => note(e),
        }
        ping();
    });
}

pub(crate) fn remove() {
    let entry = catalog().langs[selected_index()].clone();
    if let Some(root) = root_dir() {
        let models = root.join("models");
        let _ = fs::remove_file(models.join(&entry.pack_file));
        let remaining = catalog().langs.iter().find(|e| is_installed(e));
        if let Some(next) = remaining {
            let _ = write_active(&next.code);
        } else {
            let _ = fs::remove_file(root.join("active.txt"));
            let _ = fs::remove_file(models.join(&catalog().vad_file));
        }
    }
    ping();
}
