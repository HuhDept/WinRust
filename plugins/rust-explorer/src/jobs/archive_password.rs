//! Native masked credential prompt. Passwords are kept only for the current attempt.
use std::{ffi::c_void, ptr::null_mut};
use winrust_common::t;

#[repr(C)]
struct CredUiInfo {
    size: u32,
    parent: *mut c_void,
    message: *const u16,
    caption: *const u16,
    banner: *mut c_void,
}

#[link(name = "credui")]
unsafe extern "system" {
    fn CredUIPromptForCredentialsW(info: *const CredUiInfo, target: *const u16,
        reserved: *mut c_void, error: u32, user: *mut u16, user_len: u32,
        password: *mut u16, password_len: u32, save: *mut i32, flags: u32) -> u32;
}

pub(super) fn prompt(parent: isize, retry: bool) -> Option<String> {
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let caption = wide(t!("Пароль архива", "Archive password", ar: "كلمة مرور الأرشيف", ja: "アーカイブのパスワード", pt: "Senha do arquivo", zh: "压缩包密码", es: "Contraseña del archivo", de: "Archivpasswort", fr: "Mot de passe de l’archive", tr: "Arşiv parolası", tw: "封存檔密碼", ko: "압축 파일 암호", uk: "Пароль архіву", pl: "Hasło archiwum"));
    let message = wide(if retry { t!("Неверный пароль. Повторите ввод.", "Incorrect password. Try again.", ar: "كلمة المرور غير صحيحة. حاول مجددًا.", ja: "パスワードが違います。もう一度入力してください。", pt: "Senha incorreta. Tente novamente.", zh: "密码错误，请重试。", es: "Contraseña incorrecta. Inténtelo de nuevo.", de: "Falsches Passwort. Erneut versuchen.", fr: "Mot de passe incorrect. Réessayez.", tr: "Yanlış parola. Tekrar deneyin.", tw: "密碼錯誤，請重試。", ko: "암호가 틀렸습니다. 다시 시도하세요.", uk: "Неправильний пароль. Спробуйте ще раз.", pl: "Nieprawidłowe hasło. Spróbuj ponownie.") }
        else { t!("Введите пароль для распаковки архива.", "Enter the password to extract the archive.", ar: "أدخل كلمة المرور لاستخراج الأرشيف.", ja: "展開するにはパスワードを入力してください。", pt: "Digite a senha para extrair o arquivo.", zh: "请输入密码以解压文件。", es: "Introduzca la contraseña para extraer el archivo.", de: "Passwort zum Entpacken des Archivs eingeben.", fr: "Saisissez le mot de passe pour extraire l’archive.", tr: "Arşivi çıkarmak için parolayı girin.", tw: "請輸入密碼以解壓縮封存檔。", ko: "압축을 풀려면 암호를 입력하세요.", uk: "Введіть пароль для розпакування архіву.", pl: "Wpisz hasło, aby rozpakować archiwum.") });
    let target = wide("WinRust archive extraction");
    let info = CredUiInfo { size: size_of::<CredUiInfo>() as u32, parent: parent as _, message: message.as_ptr(), caption: caption.as_ptr(), banner: null_mut() };
    let mut user = [0u16; 128];
    for (slot, c) in user.iter_mut().zip("WinRust".encode_utf16()) { *slot = c; }
    let mut password = [0u16; 256];
    let mut save = 0;
    // Keep the supplied label fixed, and never persist the password.
    let result = unsafe { CredUIPromptForCredentialsW(&info, target.as_ptr(), null_mut(), 0,
        user.as_mut_ptr(), user.len() as u32, password.as_mut_ptr(), password.len() as u32,
        &mut save, 0x40000 | 0x80 | 0x2 | 0x8 | 0x100000) };
    let value = (result == 0).then(|| String::from_utf16_lossy(&password[..password.iter().position(|&c| c == 0).unwrap_or(password.len())]));
    password.fill(0);
    value
}

pub(super) fn password_error(error: &str) -> bool {
    let e = error.to_ascii_lowercase();
    ["password", "passphrase", "encrypted", "decrypt", "checksum verification failed"].iter().any(|s| e.contains(s))
}

#[cfg(test)]
mod tests {
    use super::password_error;
    #[test]
    fn distinguishes_password_errors() {
        assert!(password_error("Incorrect passphrase"));
        assert!(!password_error("Access denied"));
    }
}
