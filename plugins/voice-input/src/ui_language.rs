use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use winrust_common::Lang;

// 0 follows WinRust, 1 selects Russian, 2 selects English.
static CHOICE: AtomicU8 = AtomicU8::new(0);

fn path() -> Result<std::path::PathBuf, String> {
    Ok(crate::catalog::root()?.join("ui-language.txt"))
}

fn parse(text: &str) -> u8 {
    match text.trim() { "ru" => 1, "en-US" => 2, _ => 0 }
}

pub fn load() {
    let value = path().ok().and_then(|p| std::fs::read_to_string(p).ok());
    CHOICE.store(value.as_deref().map_or(0, parse), Relaxed);
}

pub fn choice() -> usize { CHOICE.load(Relaxed) as usize }

pub fn save(index: usize) -> Result<(), String> {
    let code = match index { 0 => "auto", 1 => "ru", 2 => "en-US", _ => return Err("Invalid language".into()) };
    let path = path()?;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(path, code).map_err(|e| e.to_string())?;
    CHOICE.store(index as u8, Relaxed);
    Ok(())
}

pub fn lang() -> Lang {
    match choice() {
        1 => Lang::Ru,
        2 => Lang::En,
        _ if cfg!(test) => Lang::Ru,
        _ => winrust_common::lang(),
    }
}

// Keep the WinRust translation syntax and its other languages when following WinRust.
macro_rules! t {
    ($ru:expr, $en:expr $(, $k:ident : $v:expr)* $(,)?) => {{
        let l = crate::ui_language::lang();
        #[allow(clippy::never_loop)]
        'text: loop {
            $( if l == winrust_common::__lang!($k) { break 'text $v; } )*
            break 'text if l == winrust_common::Lang::Ru { $ru } else { $en };
        }
    }};
}

macro_rules! tf {
    (@arms $ru:literal $en:literal [$($acc:tt)*] , $k:ident : $v:literal $($rest:tt)*) => {
        tf!(@arms $ru $en [$($acc)* ($k $v)] $($rest)*)
    };
    (@arms $ru:literal $en:literal $arms:tt $($args:tt)*) => {
        tf!(@pick $ru $en $arms [$($args)*])
    };
    (@pick $ru:literal $en:literal [$(($k:ident $v:literal))*] $args:tt) => {{
        let l = crate::ui_language::lang();
        #[allow(clippy::never_loop)]
        'text: loop {
            $( if l == winrust_common::__lang!($k) { break 'text tf!(@fmt $v $args); } )*
            break 'text if l == winrust_common::Lang::Ru { tf!(@fmt $ru $args) } else { tf!(@fmt $en $args) };
        }
    }};
    (@fmt $f:literal [$(, $a:expr)* $(,)?]) => { format!($f $(, $a)*) };
    ($ru:literal, $en:literal $($rest:tt)*) => { tf!(@arms $ru $en [] $($rest)*) };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_supported_choices() {
        assert_eq!(parse("ru\n"), 1);
        assert_eq!(parse("en-US"), 2);
        assert_eq!(parse("unknown"), 0);
    }
}
