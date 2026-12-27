//! Reads live Oxid Liquid Glass configuration directly from %ProgramData%\WinRust\
//! (glass.txt, colors.txt, ui-font.txt) so DeskGrid widgets mirror the user's Oxid setup.

use std::fs;
use std::path::PathBuf;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn argb(self, a: u8) -> u32 {
        ((a as u32) << 24) | ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeskTheme {
    pub liquid: bool,
    pub tint: u8,       // 0..100
    pub clarity: u8,    // 0..100
    pub appearance: u8, // 0=Light, 1=Dark, 2=Auto
    pub round: u8,      // 0..100
    pub font_idx: u8,
    pub is_light: bool,
    pub corner_radius: f32,
    pub accent: Rgb,
    pub font_name: String,
    pub signature: String,
}

impl DeskTheme {
    pub const APPLE_BLUE: Rgb = Rgb::new(0x0A, 0x84, 0xFF);
    pub const APPLE_GREEN: Rgb = Rgb::new(0x30, 0xD1, 0x58);
    pub const APPLE_ORANGE: Rgb = Rgb::new(0xFF, 0x9F, 0x0A);
    pub const APPLE_RED: Rgb = Rgb::new(0xFF, 0x45, 0x3A);
    pub const APPLE_CYAN: Rgb = Rgb::new(0x64, 0xD2, 0xFF);

    pub fn load_from_oxid() -> Self {
        let pd = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
        let dir = PathBuf::from(pd).join("WinRust");
        let glass_txt = fs::read_to_string(dir.join("glass.txt")).unwrap_or_default();
        let colors_txt = fs::read_to_string(dir.join("colors.txt")).unwrap_or_default();
        let ui_font = fs::read_to_string(dir.join("ui-font.txt")).unwrap_or_default();
        Self::parse(&glass_txt, &colors_txt, &ui_font, windows_light_theme())
    }

    pub fn parse(glass_txt: &str, colors_txt: &str, ui_font_txt: &str, win_light: bool) -> Self {
        let mut liquid = true;
        let mut tint: u8 = 25;
        let mut clarity: u8 = 37;
        let mut appearance: u8 = 2;
        let mut round: u8 = 37;
        let mut font_idx: u8 = 0;

        for raw in glass_txt.lines() {
            if let Some((k, v)) = raw.split_once('=') {
                let key = k.trim().to_ascii_lowercase();
                if let Ok(num) = v.trim().parse::<i32>() {
                    match key.as_str() {
                        "liquid" => liquid = num != 0,
                        "tint" => tint = num.clamp(0, 100) as u8,
                        "clarity" => clarity = num.clamp(0, 100) as u8,
                        "appearance" => appearance = num.clamp(0, 2) as u8,
                        "round" => round = num.clamp(0, 100) as u8,
                        "font" => font_idx = num.clamp(0, 3) as u8,
                        _ => {}
                    }
                }
            }
        }

        let mut accent = Self::APPLE_BLUE;
        for line in colors_txt.lines() {
            for seg in line.split(';') {
                if let Some((k, v)) = seg.split_once('=') {
                    if k.trim().eq_ignore_ascii_case("accent") {
                        if let Some(c) = parse_hex_rgb(v.trim()) {
                            accent = c;
                        }
                    }
                }
            }
        }

        let custom_font = ui_font_txt.trim();
        let font_name = if !custom_font.is_empty() {
            custom_font.to_string()
        } else {
            match font_idx {
                1 => "Segoe UI Variable Text".into(),
                2 => "Segoe UI".into(),
                _ => "Segoe UI Variable Display".into(),
            }
        };

        let is_light = appearance == 0 || (appearance == 2 && win_light);
        let corner_radius = (12.0 + (round as f32 / 100.0) * 16.0).round();
        let signature = format!(
            "{liquid}|{tint}|{clarity}|{is_light}|{round}|{font_idx}|{font_name}|{:02X}{:02X}{:02X}",
            accent.r, accent.g, accent.b
        );

        Self {
            liquid,
            tint,
            clarity,
            appearance,
            round,
            font_idx,
            is_light,
            corner_radius,
            accent,
            font_name,
            signature,
        }
    }

    pub fn text_primary(&self) -> u32 {
        if self.is_light { 0xFF14161A } else { 0xFFFAFAFC }
    }

    pub fn text_secondary(&self) -> u32 {
        if self.is_light { 0xB41C1E24 } else { 0xB9F2F2F7 }
    }

    pub fn text_tertiary(&self) -> u32 {
        if self.is_light { 0x781C1E24 } else { 0x80EBEBF5 }
    }

    pub fn subtle_fill(&self) -> u32 {
        if self.is_light { 0x18000000 } else { 0x1AFFFFFF }
    }

    pub fn hairline(&self) -> u32 {
        if self.is_light { 0x1E000000 } else { 0x20FFFFFF }
    }

    pub fn ring_track(&self) -> u32 {
        if self.is_light { 0x20000000 } else { 0x28FFFFFF }
    }
}

pub fn parse_hex_rgb(raw: &str) -> Option<Rgb> {
    let hex = raw.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Rgb::new(r, g, b))
}

fn windows_light_theme() -> bool {
    let sub: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let val: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut data: u32 = 0;
    let mut size: u32 = size_of::<u32>() as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    rc == 0 && data != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_oxid_glass_and_accent() {
        let th = DeskTheme::parse("liquid=1\ntint=21\nclarity=37\nappearance=2\nround=37\n", "accent=BF5AF2\n", "", false);
        assert!(th.liquid);
        assert_eq!((th.tint, th.clarity, th.round), (21, 37, 37));
        assert!(!th.is_light);
        assert_eq!(th.accent, Rgb::new(0xBF, 0x5A, 0xF2));
        assert_eq!(th.corner_radius, 18.0);
    }
}
