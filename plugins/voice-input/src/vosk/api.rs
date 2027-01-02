use std::{ffi::{c_char, c_void, CStr, CString}, os::windows::ffi::OsStrExt, path::Path};

type Handle = *mut c_void;
type ModelNew = unsafe extern "C" fn(*const c_char) -> Handle;
type Free = unsafe extern "C" fn(Handle);
type RecognizerNew = unsafe extern "C" fn(Handle, f32) -> Handle;
type Accept = unsafe extern "C" fn(Handle, *const c_char, i32) -> i32;
type ResultFn = unsafe extern "C" fn(Handle) -> *const c_char;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, reserved: Handle, flags: u32) -> Handle;
    fn GetProcAddress(module: Handle, name: *const c_char) -> *mut c_void;
    fn FreeLibrary(module: Handle) -> i32;
    fn GetACP() -> u32;
    fn WideCharToMultiByte(cp: u32, flags: u32, wide: *const u16, len: i32,
        out: *mut u8, size: i32, default: *const u8, used_default: *mut i32) -> i32;
}

struct Library(Handle);
impl Drop for Library {
    fn drop(&mut self) { unsafe { FreeLibrary(self.0); } }
}

pub struct Api {
    _library: Library,
    model_new: ModelNew,
    model_free: Free,
    recognizer_new: RecognizerNew,
    recognizer_free: Free,
    accept: Accept,
    result: ResultFn,
    final_result: ResultFn,
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

// The Windows Vosk C API accepts a narrow filesystem path.
fn model_path(path: &Path) -> Result<CString, String> {
    let source = wide(path);
    let cp = unsafe { GetACP() };
    let flags = if cp == 65001 { 0 } else { 0x400 };
    let mut used = 0;
    let used_ptr = if cp == 65001 { std::ptr::null_mut() } else { &mut used };
    let len = unsafe { WideCharToMultiByte(cp, flags, source.as_ptr(), -1, std::ptr::null_mut(), 0, std::ptr::null(), used_ptr) };
    if len <= 0 { return Err(t!("Не удалось закодировать путь к модели Vosk", "Cannot encode Vosk model path", tw: "無法編碼 Vosk 模型路徑", zh: "无法编码 Vosk 模型路径").into()); }
    let mut bytes = vec![0; len as usize];
    let written = unsafe { WideCharToMultiByte(cp, flags, source.as_ptr(), -1, bytes.as_mut_ptr(), len, std::ptr::null(), used_ptr) };
    if written != len || used != 0 { return Err(t!("Путь к модели не поддерживается кодовой страницей Windows", "Vosk cannot represent the model path in the Windows code page", tw: "Windows 字碼頁無法表示模型路徑", zh: "Windows 代码页无法表示 Vosk 模型路径").into()); }
    CString::from_vec_with_nul(bytes).map_err(|e| e.to_string())
}

impl Api {
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.is_absolute() { return Err(t!("Путь к библиотеке Vosk должен быть абсолютным", "Vosk library path must be absolute", tw: "Vosk 程式庫路徑必須是絕對路徑", zh: "Vosk 库路径必须是绝对路径").into()); }
        let module = unsafe { LoadLibraryExW(wide(path).as_ptr(), std::ptr::null_mut(), 0x100 | 0x800) };
        if module.is_null() { return Err(tf!("Не удалось загрузить Vosk: {}", "Cannot load Vosk: {}", tw: "無法載入 Vosk：{}", zh: "无法加载 Vosk：{}", std::io::Error::last_os_error())); }
        let library = Library(module);
        macro_rules! symbol {
            ($name:literal, $ty:ty) => {{
                let p = unsafe { GetProcAddress(module, concat!($name, "\0").as_ptr().cast()) };
                if p.is_null() { return Err(tf!("Отсутствует символ Vosk {}", "Missing Vosk symbol {}", tw: "缺少 Vosk 符號 {}", zh: "缺少 Vosk 符号 {}", $name)); }
                unsafe { std::mem::transmute::<*mut c_void, $ty>(p) }
            }};
        }
        Ok(Self {
            _library: library,
            model_new: symbol!("vosk_model_new", ModelNew),
            model_free: symbol!("vosk_model_free", Free),
            recognizer_new: symbol!("vosk_recognizer_new", RecognizerNew),
            recognizer_free: symbol!("vosk_recognizer_free", Free),
            accept: symbol!("vosk_recognizer_accept_waveform", Accept),
            result: symbol!("vosk_recognizer_result", ResultFn),
            final_result: symbol!("vosk_recognizer_final_result", ResultFn),
        })
    }

    pub fn recognize(&self, path: &Path, samples: &[u8]) -> Result<String, String> {
        if !samples.len().is_multiple_of(2) { return Err(t!("Неверная длина 16-битного PCM", "Invalid 16-bit PCM length", tw: "16 位元 PCM 長度無效", zh: "16 位 PCM 长度无效").into()); }
        let path = model_path(path)?;
        let model = unsafe { (self.model_new)(path.as_ptr()) };
        if model.is_null() { return Err(t!("Vosk не удалось загрузить модель", "Vosk could not load the model", tw: "Vosk 無法載入模型", zh: "Vosk 无法加载模型").into()); }
        struct ModelGuard<'a>(&'a Api, Handle);
        impl Drop for ModelGuard<'_> {
            fn drop(&mut self) { unsafe { (self.0.model_free)(self.1); } }
        }
        let _model = ModelGuard(self, model);
        let rec = unsafe { (self.recognizer_new)(model, 16000.0) };
        if rec.is_null() { return Err(t!("Vosk не удалось создать распознаватель", "Vosk could not create a recognizer", tw: "Vosk 無法建立辨識器", zh: "Vosk 无法创建识别器").into()); }
        struct RecGuard<'a>(&'a Api, Handle);
        impl Drop for RecGuard<'_> {
            fn drop(&mut self) { unsafe { (self.0.recognizer_free)(self.1); } }
        }
        let _rec = RecGuard(self, rec);
        let mut parts = Vec::new();
        for chunk in samples.chunks(8000) {
            let status = unsafe { (self.accept)(rec, chunk.as_ptr().cast(), chunk.len() as i32) };
            if status < 0 { return Err(t!("Vosk отклонил аудио", "Vosk rejected the audio", tw: "Vosk 拒絕音訊", zh: "Vosk 拒绝了音频").into()); }
            if status == 1 { append_result(unsafe { (self.result)(rec) }, &mut parts)?; }
        }
        append_result(unsafe { (self.final_result)(rec) }, &mut parts)?;
        Ok(parts.join(" "))
    }
}

fn append_result(ptr: *const c_char, parts: &mut Vec<String>) -> Result<(), String> {
    if ptr.is_null() { return Err(t!("Vosk вернул недопустимый результат", "Vosk returned an invalid result", tw: "Vosk 傳回無效結果", zh: "Vosk 返回的结果无效").into()); }
    let bytes = unsafe { CStr::from_ptr(ptr) }.to_bytes();
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| t!("Vosk вернул недопустимый результат", "Vosk returned an invalid result", tw: "Vosk 傳回無效結果", zh: "Vosk 返回的结果无效").to_owned())?;
    let text = value.get("text").and_then(|v| v.as_str()).ok_or(t!("Vosk вернул недопустимый результат", "Vosk returned an invalid result", tw: "Vosk 傳回無效結果", zh: "Vosk 返回的结果无效"))?.trim();
    if !text.is_empty() { parts.push(text.to_owned()); }
    Ok(())
}
