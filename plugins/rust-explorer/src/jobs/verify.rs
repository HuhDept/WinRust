//! The check that follows a move to another volume: before a source is deleted its copy is read back and compared byte
//! for byte. Over a network share that reads every byte again, so the dialog says so and counts it as a phase of its own.
use super::*;
use winrust_common::t;

impl Progress {
    /// Starts the check phase: the counters begin again from zero, so the bar and the speed describe the check.
    pub(super) fn begin_verify(&self) {
        self.verifying.store(true, Relaxed);
        self.bytes.store(0, Relaxed);
        self.files.store(0, Relaxed);
    }

    pub(super) fn is_verifying(&self) -> bool {
        self.verifying.load(Relaxed)
    }

    /// The operation line of the dialog and the status bar.
    pub(super) fn title(&self) -> String {
        if self.is_verifying() { verify_title() } else { self.what.clone() }
    }
}

fn verify_title() -> String {
    t!("Проверка копии перед удалением оригинала", "Verifying the copy before removing the original", id: "Memverifikasi salinan sebelum menghapus aslinya", ar: "التحقق من النسخة قبل حذف الأصل", ja: "元のファイルを削除する前にコピーを検証中", pt: "Verificando a cópia antes de remover o original", zh: "删除原文件前正在校验副本", es: "Verificando la copia antes de eliminar el original", de: "Kopie wird geprüft, bevor das Original entfernt wird", fr: "Vérification de la copie avant suppression de l’original", tr: "Orijinal silinmeden önce kopya doğrulanıyor", tw: "刪除原始檔前正在驗證複本", uk: "Перевірка копії перед видаленням оригіналу", pl: "Sprawdzanie kopii przed usunięciem oryginału").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_phase_restarts_the_counters_and_renames_the_job() {
        let p = Progress::new("Moving".into());
        p.bytes.store(500, Relaxed);
        p.files.store(3, Relaxed);
        assert_eq!(p.title(), "Moving");
        p.begin_verify();
        assert_eq!((p.bytes.load(Relaxed), p.files.load(Relaxed)), (0, 0));
        assert_ne!(p.title(), "Moving");
    }

    #[test]
    fn reading_back_counts_every_byte_once() {
        let d = std::env::temp_dir().join(format!("rx-verify-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a"), d.join("b"));
        let data = vec![7u8; (3 << 20) + 11];
        std::fs::write(&a, &data).unwrap();
        std::fs::write(&b, &data).unwrap();
        let mut seen = 0;
        assert!(!super::super::copy::changed_since_copy_counting(&a, &b, |n| seen += n));
        assert_eq!(seen, data.len() as u64);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
