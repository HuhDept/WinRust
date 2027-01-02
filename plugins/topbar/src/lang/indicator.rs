//! One label per keyboard, shared by the tray and the input picker.
use super::*;
use windows_sys::Win32::Globalization::LOCALE_SISO639LANGNAME;

fn iso(lang: u16) -> Option<String> {
    // Default, invariant and custom LCIDs do not identify a specific input language.
    if matches!(lang, 0 | 0x7f | 0x400 | 0x800 | 0xc00 | 0x1000 | 0x1400) {
        return None;
    }
    let mut buf = [0u16; 8];
    let n = unsafe { GetLocaleInfoW(lang.into(), LOCALE_SISO639LANGNAME, buf.as_mut_ptr(), buf.len() as i32) };
    // Windows returns three letters where ISO 639-1 has no assignment. FIL is not FI.
    if !matches!(n, 3 | 4) {
        return None;
    }
    let tag = String::from_utf16(&buf[..n as usize - 1]).ok()?;
    tag.bytes().all(|b| b.is_ascii_alphabetic()).then(|| tag.to_ascii_uppercase())
}

fn code(layout: HKL) -> String {
    if layout.is_null() { return "—".into(); }
    iso(layout as u16).unwrap_or_else(|| {
        let legacy = unsafe { layout_names(layout).1 };
        if legacy.is_empty() { "—".into() } else { legacy }
    })
}

pub(super) struct Labels(Vec<(u32, String)>);

impl Labels {
    pub(super) fn new(layouts: impl IntoIterator<Item = HKL>) -> Self {
        let mut keys: Vec<_> = layouts.into_iter().collect();
        keys.sort_unstable_by_key(|&k| k as u32);
        keys.dedup(); // Multiple text services can share the same HKL.
        Self(keys.into_iter().map(|k| (k as u32, code(k))).collect())
    }

    pub(super) fn get(&self, layout: HKL) -> String {
        let key = layout as u32;
        let Some((_, tag)) = self.0.iter().find(|(k, _)| *k == key) else {
            return code(layout); // Foreground changed during enumeration.
        };
        // Rank by HKL, independent of the order returned after a layout switch.
        let mut rank = 0;
        let mut count = 0;
        for (k, other) in &self.0 {
            if other == tag {
                count += 1;
                if *k <= key { rank += 1; }
            }
        }
        if count > 1 { format!("{tag}{rank}") } else { tag.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn use_language_codes_instead_of_truncating_windows_abbreviations() {
        for (id, tag) in [(0x0419, "RU"), (0x0409, "EN"), (0x0407, "DE"), (0x0405, "CS"),
            (0x0411, "JA"), (0x0412, "KO"), (0x0408, "EL"), (0x0422, "UK"), (0x0401, "AR"),
            (0x0464, "FIL"), (0x040b, "FI"), (0x0804, "ZH")] {
            assert_eq!(iso(id).as_deref(), Some(tag), "{id:04x}");
        }
        for id in [0, 0x7f, 0x400, 0x1000] {
            assert_eq!(iso(id), None);
        }
    }

    #[test]
    fn variants_are_stable_across_order_changes_and_shared_profiles() {
        let [us, gb, alt, ru] = [0x04090409usize, 0x08090809, 0xf0020409, 0x04190419].map(|id| id as HKL);
        for list in [[gb, ru, alt, us, us], [us, alt, gb, gb, ru]] {
            let labels = Labels::new(list);
            assert_eq!([us, gb, alt, ru].map(|k| labels.get(k)), ["EN1", "EN2", "EN3", "RU"]);
        }
        assert_eq!(Labels::new([us, us]).get(us), "EN");
        assert_eq!(Labels::new([]).get(ru), "RU");
        assert_eq!(Labels::new([]).get(null_mut()), "—");
    }

    #[test]
    fn current_keyboards_have_nonempty_indicators() {
        let installed = unsafe { super::super::layouts::installed() };
        let labels = Labels::new(installed.iter().copied());
        for k in installed {
            let text = labels.get(k);
            assert!(!text.is_empty());
        }
    }
}
