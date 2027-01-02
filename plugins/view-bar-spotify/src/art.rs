//! Обложка, которую не присылает плеер (например, Dotify): ищем в каталоге Apple по названию и исполнителю, а для Dotify ещё и в его локальном кэше.
use crate::{clip::{plain, short}, cover, media::Msg};
use std::{collections::HashMap, sync::{Arc, mpsc::Sender}, thread, time::{Duration, Instant}};
use windows::{Data::Json::JsonObject, Foundation::Uri, Storage::Streams::DataReader, Web::Http::HttpClient, Win32::{Globalization::*, System::Com::*}, core::*};

pub type Pic = Arc<cover::Pic>;

/// Текущий поиск и уже известные обложки, по ключу "название\tисполнитель\tисточник".
pub struct Lookup { known: HashMap<String, Option<Pic>>, busy: bool, again: Option<Instant> }

pub fn key(title: &str, artist: &str, dotify: bool) -> String { format!("{title}\t{artist}\t{}", dotify as u8) }

impl Lookup {
    pub fn new() -> Lookup { Lookup { known: HashMap::new(), busy: false, again: None } }

    /// Сохранённая обложка; если её нет, запускает поиск один раз и возвращает None до ответа.
    pub fn get(&mut self, title: &str, artist: &str, size: u32, tx: &Sender<Msg>, dotify: bool) -> Option<Pic> {
        let k = key(title, artist, dotify);
        match self.known.get(&k) {
            Some(Some(pic)) => return Some(pic.clone()),
            Some(None) if self.again.is_some_and(|a| a > Instant::now()) => return None,
            _ => {}
        }
        if title.is_empty() || self.busy || self.again.is_some_and(|a| a > Instant::now()) { return None }
        self.busy = true;
        let (tx, k2, t, a) = (tx.clone(), k, title.to_string(), artist.to_string());
        let sent = thread::Builder::new().stack_size(256 << 10).spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            let pic = search(&t, &a, size, dotify).map(Arc::new);
            let _ = tx.send(Msg::Art(k2, pic));
        }).is_ok();
        if !sent { self.busy = false }
        None
    }

    /// Поиск закончен: сохраняем результат (или помечаем повторить через 30 с).
    pub fn finish(&mut self, k: &str, pic: Option<Pic>) {
        self.busy = false;
        self.again = pic.is_none().then(|| Instant::now() + Duration::from_secs(30));
        self.known.insert(k.to_string(), pic);
    }
}

/// Сначала каталог Apple; если там трека нет, а играет Dotify — обложка из кэша Dotify.
fn search(title: &str, artist: &str, size: u32, dotify: bool) -> Option<cover::Pic> {
    if let Some(pic) = apple_pic(title, artist, size).ok().flatten() { return Some(pic) }
    if dotify { return crate::dotify_cache::cover(title, artist, size) }
    None
}

fn apple_pic(title: &str, artist: &str, size: u32) -> Result<Option<cover::Pic>> {
    let mut geo = [0u16; 8];
    unsafe { GetUserDefaultGeoName(&mut geo) };
    let local = if geo[0] >= 65 && geo[1] >= 65 && geo[2] == 0 { String::from_utf16_lossy(&geo[..2]) } else { "US".into() };
    // В локальном магазине не всегда есть трек (лицензии по странам): пробуем магазин США, если не нашли.
    let client = HttpClient::new()?;
    let term = Uri::EscapeComponent(&HSTRING::from(format!("{} {artist}", short(title))))?.to_string_lossy().to_string();
    let mut url = String::new();
    for country in if local == "US" { vec![local] } else { vec![local, "US".into()] } {
        let ask = format!("https://itunes.apple.com/search?country={country}&media=music&entity=song&limit=25&term={term}");
        let text = client.GetStringAsync(&Uri::CreateUri(&HSTRING::from(ask))?)?.join()?;
        url = pick(&text.to_string_lossy(), title, artist)?;
        if !url.is_empty() { break }
    }
    if url.is_empty() { return Ok(None) }
    let buf = client.GetBufferAsync(&Uri::CreateUri(&HSTRING::from(url))?)?.join()?;
    let n = buf.Length()? as usize;
    if n == 0 || n > (16 << 20) { return Ok(None) }
    let r = DataReader::FromBuffer(&buf)?;
    let mut bytes = vec![0u8; n];
    r.ReadBytes(&mut bytes)?;
    Ok(Some(cover::Pic::decode(&bytes, size)?))
}

/// Адрес обложки в большом размере из первого результата с тем же названием и исполнителем.
fn pick(json: &str, title: &str, artist: &str) -> Result<String> {
    let (name, who) = (plain(&short(title)), plain(artist));
    if name.is_empty() || who.is_empty() { return Ok(String::new()) }
    let all = JsonObject::Parse(&HSTRING::from(json))?.GetNamedArray(h!("results"))?;
    // На втором проходе достаточно одного из исполнителей: Spotify сообщает всех, Apple иногда только основного
    for turn in 0..2 {
        for i in 0..all.Size()? {
            let Ok(v) = all.GetObjectAt(i) else { continue };
            let get = |k: &HSTRING| v.GetNamedString(k).map(|s| s.to_string_lossy()).unwrap_or_default();
            let by = plain(&get(h!("artistName")));
            let same = if turn == 0 { format!(" {by} ").contains(&format!(" {who} ")) } else { format!(" {who} ").contains(&format!(" {by} ")) };
            if by.is_empty() || !same || plain(&short(&get(h!("trackName")))) != name { continue }
            let url = big(&get(h!("artworkUrl100")));
            if !url.is_empty() { return Ok(url) }
        }
    }
    Ok(String::new())
}

/// Только картинка из каталога Apple, в максимальном размере, который позволяет адрес.
fn big(url: &str) -> String {
    let Some(host) = url.strip_prefix("https://").and_then(|u| u.split('/').next()) else { return String::new() };
    if !(host == "apple.com" || host.ends_with(".apple.com") || host == "mzstatic.com" || host.ends_with(".mzstatic.com")) { return String::new() }
    url.replace("100x100bb", "600x600bb")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artwork_address() {
        assert_eq!(big("https://is1-ssl.mzstatic.com/image/thumb/a/b.jpg/100x100bb.jpg"), "https://is1-ssl.mzstatic.com/image/thumb/a/b.jpg/600x600bb.jpg");
        assert_eq!(big("https://evil.example/a/100x100bb.jpg"), "");
        assert_eq!(big("http://is1-ssl.mzstatic.com/a/100x100bb.jpg"), "");
    }

    #[test]
    fn choice() {
        let j = r#"{"results":[{"trackName":"Song (Live)","artistName":"Ana","artworkUrl100":"https://is1.mzstatic.com/live/100x100bb.jpg"},{"trackName":"Song","artistName":"Ana","artworkUrl100":"https://is1.mzstatic.com/a/100x100bb.jpg"},{"trackName":"Song","artistName":"Bia","artworkUrl100":"https://is1.mzstatic.com/b/100x100bb.jpg"},{"trackName":"Song","artistName":"Caio","artworkUrl100":"https://evil.example/c/100x100bb.jpg"}]}"#;
        assert_eq!(pick(j, "Song", "Ana").unwrap(), "https://is1.mzstatic.com/a/600x600bb.jpg");
        assert_eq!(pick(j, "Song", "Bia, Léo").unwrap(), "https://is1.mzstatic.com/b/600x600bb.jpg");
        assert_eq!(pick(j, "Song", "Caio").unwrap(), "");
        assert_eq!(pick(j, "Other", "Ana").unwrap(), "");
    }

    #[test]
    #[ignore]
    fn the_real_catalog_answers() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        for (title, artist) in [("Disparate Youth", "Santigold"), ("I Really Want to Stay at Your House", "Rosa Walton, Hallie Coggins")] {
            let pic = apple_pic(title, artist, 192).unwrap().unwrap_or_else(|| panic!("cover: {title}"));
            assert_eq!((pic.w, pic.h), (192, 192));
        }
    }

    #[test]
    #[ignore]
    fn the_dotify_cache_is_the_fallback() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let pic = search("vintage vuitton", "earfzilla", 192, true).expect("cover from Dotify cache");
        assert_eq!(pic.w, pic.h);
        assert!(pic.w >= 96);
    }
}
