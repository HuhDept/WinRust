use super::*;

pub(super) const VOICE_PLUGIN: Plugin = Plugin {
    name: "voice-input",
    title: Tr("Голосовой ввод", "Voice input", "音声入力", "Entrada de voz", "语音输入"),
    group: APPS,
    desc: Tr(
        "Локальное распознавание речи TinyASR. Значок микрофона появляется рядом с доступным текстовым полем. Язык и модели выбираются в настройках приложения.",
        "Local TinyASR speech recognition. A microphone button appears beside accessible text fields. Choose and download a language in the app settings.",
        "TinyASR で音声をローカル認識します。対応する入力欄の横にマイクが表示されます。アプリの設定で言語を選択してダウンロードします。",
        "Reconhecimento de fala local com TinyASR. Um microfone aparece ao lado dos campos de texto acessíveis. Escolha e baixe um idioma nas configurações do aplicativo.",
        "使用 TinyASR 在本地识别语音。可访问的文本框旁会显示麦克风按钮。请在应用设置中选择并下载语言。",
    ),
    warn: Tr(
        "Устанавливает приложение и ярлык «WinRust Voice Input». Модели скачиваются по выбору пользователя. Для запуска откройте ярлык в меню Пуск.",
        "Installs the app and a 'WinRust Voice Input' Start menu shortcut. Models are downloaded when you choose. Open the shortcut to start.",
        "アプリと「WinRust Voice Input」ショートカットをインストールします。モデルは選択してダウンロードします。スタート メニューから起動してください。",
        "Instala o aplicativo e o atalho 'WinRust Voice Input'. Os modelos são baixados por escolha do usuário. Abra o atalho para iniciar.",
        "安装应用和“WinRust Voice Input”开始菜单快捷方式。模型由用户选择下载。打开快捷方式即可启动。",
    ),
    installed: || voice_dir().join("voice-input.exe").is_file(),
    actions: Some((voice_install, voice_uninstall)),
    settings: false,
    bulk: false, // opt in to background focus polling
    glyph: "\u{E720}", // microphone
};

#[cfg(test)]
mod tests {
    use super::VOICE_PLUGIN;
    use winrust_common::{Lang, tables};

    #[test]
    fn registry_text_is_translated() {
        let languages = [Lang::Cs, Lang::Es, Lang::De, Lang::Fr, Lang::Tr, Lang::ZhTw, Lang::Ko, Lang::Uk, Lang::Ar, Lang::Pl];
        for lang in languages {
            for text in [VOICE_PLUGIN.title.1, VOICE_PLUGIN.desc.1, VOICE_PLUGIN.warn.1] {
                assert!(tables::text(lang, text).is_some(), "{lang:?}: {text}");
            }
        }
    }
}
