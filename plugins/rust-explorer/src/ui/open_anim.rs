//! "Windows' opening animation" (#3603): a new window comes up with it instead of at once.
use super::*;

fn marker() -> PathBuf { crate::compact_marker().with_file_name("opening-animation") }

pub(crate) fn on() -> bool { marker().exists() }

/// For the next windows: this one is open already.
pub(crate) fn toggle() { crate::flip_marker(&marker()); }

pub(crate) fn label() -> &'static str { t!("Анимация Windows при открытии окна", "Windows' animation when a window opens", ar: "حركة Windows عند فتح نافذة", ja: "ウィンドウを開くときに Windows のアニメーションを使う", pt: "Animação do Windows ao abrir uma janela", zh: "打开窗口时使用 Windows 动画", cs: "Animace Windows při otevření okna", es: "Animación de Windows al abrir una ventana", de: "Windows-Animation beim Öffnen eines Fensters", fr: "Animation de Windows à l’ouverture d’une fenêtre", tr: "Pencere açılırken Windows animasyonu", tw: "開啟視窗時使用 Windows 動畫", ko: "창을 열 때 Windows 애니메이션 사용", uk: "Анімація Windows під час відкриття вікна", pl: "Animacja Windows przy otwieraniu okna") }
