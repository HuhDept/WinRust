//! OCR of the selected region in the Win+Shift+S overlay: Windows' own engine (`Windows.Media.Ocr`, the one Snipping
//! Tool uses), or Tesseract for a language Windows has no engine for (`text/tesseract.rs`). Runs on its own thread: the engine call waits.
mod tesseract;
use super::Rect;
use std::sync::{Mutex, atomic::{AtomicBool, Ordering::Relaxed}};
use windows::{
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

/// A word of the picture and where it is in it; the words of one line have the same top and bottom.
pub(crate) struct Word {
    pub(crate) line: usize,
    pub(crate) text: String,
    pub(crate) at: Rect,
}

/// Why there is no text.
pub(crate) enum Fault {
    Empty,
    Unavailable,
    Failed(String),
}

static READ: Mutex<Option<(usize, Result<Vec<Word>, Fault>)>> = Mutex::new(None);
static COPIED: AtomicBool = AtomicBool::new(false);

/// Starts OCR on `bgra` (top-down rows of `w × h` 32-bit pixels from `GetDIBits`) on its own thread; `overlay` is told
/// (`pick::READ`, with `id`) when `take` has the words.
pub(crate) fn start(overlay: HWND, id: usize, w: i32, h: i32, bgra: Vec<u8>) {
    let overlay = overlay as isize; // an HWND is a raw pointer: it crosses the thread as a number
    crate::shared::spawn(move || {
        let words = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            run(w, h, &bgra)
        };
        *READ.lock().unwrap_or_else(|e| e.into_inner()) = Some((id, words));
        unsafe { PostMessageW(overlay as HWND, super::pick::READ, id, 0) };
    });
}

/// The words of `id`; those of an earlier selection are not wanted any more.
pub(crate) fn take(id: usize) -> Option<Result<Vec<Word>, Fault>> {
    READ.lock().unwrap_or_else(|e| e.into_inner()).take_if(|r| r.0 == id).map(|r| r.1)
}

/// The text was `copied`, or could not be: the bar says so (`SNIP` 5).
pub(crate) unsafe fn tell(bar: HWND, copied: bool) {
    COPIED.store(copied, Relaxed);
    PostMessageW(bar, crate::SNIP, 5, 0);
}

impl Fault {
    pub(crate) fn text(&self) -> String {
        match self {
            Fault::Empty => t!("Текст не найден", "No text found", ar: "لم يُعثر على نص", ja: "テキストが見つかりません", pt: "Nenhum texto encontrado", zh: "未找到文本", es: "No se encontró texto", de: "Kein Text gefunden", fr: "Aucun texte trouvé", tr: "Metin bulunamadı", tw: "找不到文字", uk: "Текст не знайдено", pl: "Nie znaleziono tekstu").into(),
            Fault::Unavailable => t!("Распознавание текста Windows недоступно: не установлен языковой пакет OCR", "Windows text recognition is not available: no OCR language pack is installed", ar: "التعرّف على النص في Windows غير متاح: لم تُثبّت حزمة لغة OCR", ja: "Windows のテキスト認識を利用できません: OCR 言語パックがインストールされていません", pt: "O reconhecimento de texto do Windows não está disponível: nenhum pacote de idioma de OCR está instalado", zh: "Windows 文本识别不可用：未安装 OCR 语言包", es: "El reconocimiento de texto de Windows no está disponible: no hay ningún paquete de idioma de OCR instalado", de: "Die Texterkennung von Windows ist nicht verfügbar: Es ist kein OCR-Sprachpaket installiert", fr: "La reconnaissance de texte de Windows n’est pas disponible : aucun module linguistique OCR n’est installé", tr: "Windows metin tanıma kullanılamıyor: OCR dil paketi yüklü değil", tw: "Windows 文字辨識無法使用：未安裝 OCR 語言套件", uk: "Розпізнавання тексту Windows недоступне: не встановлено мовний пакет OCR", pl: "Rozpoznawanie tekstu Windows jest niedostępne: nie zainstalowano pakietu językowego OCR").into(),
            Fault::Failed(e) => tf!("Не удалось распознать текст: {e}", "Could not read the text: {e}", ar: "تعذّرت قراءة النص: {e}", ja: "テキストを認識できませんでした: {e}", pt: "Não foi possível ler o texto: {e}", zh: "无法识别文本：{e}", es: "No se pudo leer el texto: {e}", de: "Der Text konnte nicht gelesen werden: {e}", fr: "Impossible de lire le texte : {e}", tr: "Metin okunamadı: {e}", tw: "無法辨識文字：{e}", uk: "Не вдалося розпізнати текст: {e}", pl: "Nie udało się rozpoznać tekstu: {e}"),
        }
    }
}

/// The bar says above the taskbar that the text is on the clipboard, or that it is not.
pub(crate) unsafe fn notice(bar: HWND) {
    let msg = if COPIED.load(Relaxed) {
        t!("Текст скопирован", "Text copied", ar: "نُسخ النص", ja: "テキストをコピーしました", pt: "Texto copiado", zh: "已复制文本", es: "Texto copiado", de: "Text kopiert", fr: "Texte copié", tr: "Metin kopyalandı", tw: "已複製文字", uk: "Текст скопійовано", pl: "Skopiowano tekst")
    } else {
        t!("Не удалось скопировать текст", "Could not copy the text", ar: "تعذّر نسخ النص", ja: "テキストをコピーできませんでした", pt: "Não foi possível copiar o texto", zh: "无法复制文本", es: "No se pudo copiar el texto", de: "Der Text konnte nicht kopiert werden", fr: "Impossible de copier le texte", tr: "Metin kopyalanamadı", tw: "無法複製文字", uk: "Не вдалося скопіювати текст", pl: "Nie udało się skopiować tekstu")
    };
    crate::shot::forget_notice(); // the tip is no picture notice: a click on it opens nothing
    crate::shot::say(bar, msg.into());
}

unsafe fn run(w: i32, h: i32, bgra: &[u8]) -> Result<Vec<Word>, Fault> {
    let words = match tesseract::read(w, h, bgra) {
        Some(words) => words,
        None => {
            // no OCR language pack for any of the user's languages
            let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| Fault::Unavailable)?;
            read(&engine, w, h, bgra).map_err(|e| Fault::Failed(e.to_string()))?
        }
    };
    if words.is_empty() { Err(Fault::Empty) } else { Ok(words) }
}

unsafe fn read(engine: &OcrEngine, w: i32, h: i32, bgra: &[u8]) -> windows::core::Result<Vec<Word>> {
    // Ignore: the alpha byte from GetDIBits is 0, and a premultiplied bitmap would read as black
    let bitmap = SoftwareBitmap::CreateWithAlpha(BitmapPixelFormat::Bgra8, w, h, BitmapAlphaMode::Ignore)?;
    let writer = DataWriter::new()?;
    writer.WriteBytes(bgra)?;
    bitmap.CopyFromBuffer(&writer.DetachBuffer()?)?;
    let mut words = Vec::new();
    for (line, l) in engine.RecognizeAsync(&bitmap)?.join()?.Lines()?.into_iter().enumerate() {
        let first = words.len();
        for w in l.Words()? {
            let r = w.BoundingRect()?;
            let at = Rect { left: r.X as i32, top: r.Y as i32, right: (r.X + r.Width).ceil() as i32, bottom: (r.Y + r.Height).ceil() as i32 };
            words.push(Word { line, text: w.Text()?.to_string(), at });
        }
        even(&mut words[first..]);
    }
    Ok(words)
}

/// Gives the words of a line its top and bottom.
fn even(line: &mut [Word]) {
    let (top, bottom) = (line.iter().map(|w| w.at.top).min(), line.iter().map(|w| w.at.bottom).max());
    for w in line { (w.at.top, w.at.bottom) = (top.unwrap(), bottom.unwrap()); }
}
