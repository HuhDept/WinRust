//! Wallpapers from the web: two free collections opened in the browser, and the picture behind a link copied there.

use super::{address::{og_image, picture_url}, apply, download::{MAX_TIME, fetch, not_opened}, image::image_kind};
use crate::*;
use std::{sync::atomic::{AtomicBool, Ordering::SeqCst}, time::Instant};

/// Free wallpaper collections: name, host, address.
const SITES: [(&str, &str, &str); 2] = [("Unsplash", "unsplash.com", "https://unsplash.com/wallpapers"), ("Pexels", "pexels.com", "https://www.pexels.com/search/wallpaper/")];

/// How much of a web page is searched for its preview picture.
const PAGE_BYTES: usize = 512 << 10;

pub(crate) fn rows() -> Vec<Row> {
    let mut rows = vec![Row::Cycle(tr!("rust_settings.picture_from_a_copied_link").into(), link_text, Op::WallpaperLink)];
    rows.extend(SITES.map(|(name, host, url)| Row::Item(trf!("rust_settings.wallpapers_on", name), host.into(), Cmd::WallpaperSite(url))));
    rows
}

fn how() -> String {
    tr!("rust_settings.in_the_browser_right_click_a_picture_and").into()
}

/// Opens one of `SITES`. Through explorer.exe with the desktop user's token: the bar runs elevated and starts this window, and
/// the browser must not inherit that.
pub(crate) fn open_site(url: &'static str) {
    use winrust_common::launch::{executable_args, system_program};
    note(if executable_args(system_program("explorer.exe").as_ref(), &[url]) { how() } else { not_opened() });
}

static BUSY: AtomicBool = AtomicBool::new(false);

/// One download at a time; dropping it, on every way out of the thread, lets the next one start.
struct Busy;

impl Busy {
    fn take() -> Option<Busy> {
        (!BUSY.swap(true, SeqCst)).then_some(Busy)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, SeqCst);
    }
}

/// The value of the "Picture from a copied link" row. The window keeps the rows' values between paints and reads them again
/// after any message that may have changed one (draw/values.rs): the click that starts a download and the note that ends it do.
fn link_text() -> String {
    if BUSY.load(SeqCst) {
        tr!("rust_settings.downloading").into()
    } else {
        tr!("rust_settings.copy_a_picture_s_address_first").into()
    }
}

/// A click on the "Picture from a copied link" row. The download runs on a thread; the bottom bar gets its result.
pub(crate) fn start(hwnd: HWND) {
    let Some(url) = clipboard_text(hwnd).and_then(|s| picture_url(&s)) else { return note(how()) };
    let Some(busy) = Busy::take() else { return }; // the row says so
    std::thread::spawn(move || {
        let done = download_and_set(&url);
        drop(busy);
        note(done.unwrap_or_else(|e| e));
    });
}

fn clipboard_text(owner: HWND) -> Option<String> {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(owner) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT);
        let p = if h.is_null() { null() } else { GlobalLock(h) as *const u16 };
        let text = (!p.is_null()).then(|| {
            // never read past the block, even without a closing NUL
            let all = std::slice::from_raw_parts(p, GlobalSize(h) / 2);
            let text = String::from_utf16_lossy(&all[..all.iter().position(|&c| c == 0).unwrap_or(all.len())]);
            GlobalUnlock(h);
            text
        });
        CloseClipboard();
        text
    }
}

/// Downloads the picture `link` points to and makes it the wallpaper. A web page will do when it names a picture for link
/// previews. What is kept is decided by the content, not by the name or the type the server gives.
fn download_and_set(link: &str) -> Result<String, String> {
    let until = Instant::now() + MAX_TIME;
    let (url, mut data) = fetch(link, until)?;
    if image_kind(&data).is_none() && is_html(&data) {
        let page = String::from_utf8_lossy(&data[..data.len().min(PAGE_BYTES)]).into_owned();
        drop(data); // before the next download: one at a time in memory
        data = fetch(&og_image(&page, &url).ok_or_else(how)?, until)?.1;
    }
    let kind = image_kind(&data).ok_or_else(|| tr!("rust_settings.the_desktop_can_show_only_jpg_png_bmp_an"))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let file = apply(&format!("wallpaper-{stamp}"), kind, &data)?;
    Ok(trf!("rust_settings.wallpaper_changed_2", file.display()))
}

fn is_html(b: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&b[..b.len().min(2048)]).to_ascii_lowercase();
    ["<html", "<!doctype html", "<head"].iter().any(|t| head.contains(t))
}

#[cfg(test)]
mod tests {
    use super::{super::image::is_whole, *};

    #[test]
    fn a_web_page_is_told_from_a_file() {
        assert!(is_html(b"<!DOCTYPE html><html>") && !is_html(b"\0\0\0\x18ftypavif"));
    }

    #[test]
    fn a_panic_does_not_block_the_next_download() {
        let first = Busy::take().unwrap();
        assert!(Busy::take().is_none());
        drop(first);
        let _ = std::panic::catch_unwind(|| {
            let _busy = Busy::take().unwrap();
            panic!("on purpose");
        });
        assert!(Busy::take().is_some());
    }

    #[test]
    #[ignore] // downloads from the internet: cargo test -p rust-settings live_downloads -- --ignored --nocapture
    fn live_downloads() {
        for link in ["https://images.unsplash.com/photo-1506744038136-46273834b3fb?ixlib=rb-4.0.3&w=1200&q=80", "https://images.pexels.com/photos/417074/pexels-photo-417074.jpeg?auto=compress&cs=tinysrgb&w=1260"] {
            let (url, data) = fetch(&picture_url(link).unwrap(), Instant::now() + MAX_TIME).unwrap();
            println!("{url}: {} bytes", data.len());
            assert!(image_kind(&data) == Some("jpg") && is_whole("jpg", &data));
        }
        let (url, page) = fetch("http://en.wikipedia.org/wiki/Mount_Everest", Instant::now() + MAX_TIME).unwrap(); // redirects to https
        assert!(url.starts_with("https://"));
        let (url, data) = fetch(&og_image(&String::from_utf8_lossy(&page), &url).unwrap(), Instant::now() + MAX_TIME).unwrap();
        println!("{url}: {} bytes", data.len());
        assert!(image_kind(&data).is_some_and(|kind| is_whole(kind, &data)));
    }
}
