//! Golden fixtures for the layered style resolution (`resolved()` / `resolved_bar()`): legacy `.txt` mirrors,
//! `overrides.txt`, `themes.txt`, `windows-looks.txt`, Oxid's `glass.txt`, atmos, Caelestia, the Oxid accents and
//! `folder-style.txt`.
//!
//! The fixtures run in a child test process with `data_dir()` pointed at a temp folder and `APPDATA`/`LOCALAPPDATA`
//! at a synthetic profile, so the user's real %ProgramData%\WinRust and profile are never read or written.
//! Golden values are the current a6cda22a behaviour; any engine change that alters them must update this file.

use super::*;
use std::path::PathBuf;

const CHILD: &str = "WINRUST_GOLDEN_CHILD";
const CHILD_TEST: &str = "style::style_tests::golden_fixtures_child";

/// Effective `bar_opacity` for the Win7 `bar-opacity.txt=76` fixture. B0 migrates the legacy opacity token: if that
/// migration changes the effective Win7 value, update this single constant instead of the fixture.
const EXPECTED_TOKEN_MIGRATION: u8 = 76;

/// `ACCENTS` of plugins/oxid-settings/src/accent.rs (0xRRGGBB, Blue..Graphite). Keep in sync with that table.
const OXID_ACCENTS: [u32; 8] = [0x0A84FF, 0xBF5AF2, 0xFF375F, 0xFF453A, 0xFF9F0A, 0xFFD60A, 0x30D158, 0x8E8E93];

/// The fields of a `ResolvedTheme` the goldens pin down (everything except the display-derived booleans that are
/// not part of this fixture set).
#[derive(Debug, PartialEq)]
struct Snap {
    style: Style,
    pal: Pal,
    light: bool,
    palette_source: PaletteSource,
    on_accent: OnAccentMode,
    card_anchor: CardAnchor,
    bar_surface: BarSurfaceKind,
    window_chrome: ChromeKind,
    backdrop: BackdropKind,
    bar_opacity: u8,
    opaque_maximized: bool,
    corners: CornerMode,
    font: FontSpec,
    icon_look: IconLook,
    side: Side,
    layout_mode: BarLayoutMode,
    tools_placement: ToolsPlacement,
    label_combine: LabelCombineMode,
    search_mode: SearchMode,
    align_left: bool,
    start_left: bool,
    floating: bool,
    show_desktop_sliver: bool,
    gear_on_bar: bool,
    start_mode: StartMenuKind,
    start_logo: StartLogoKind,
    dock_shelf: bool,
    desktop_frame: bool,
    island_dashboard: bool,
}

impl Snap {
    fn of(r: &ResolvedTheme) -> Self {
        Snap {
            style: r.style,
            pal: r.pal,
            light: r.light,
            palette_source: r.palette_source,
            on_accent: r.on_accent,
            card_anchor: r.card_anchor,
            bar_surface: r.bar_surface,
            window_chrome: r.window_chrome,
            backdrop: r.backdrop,
            bar_opacity: r.bar_opacity,
            opaque_maximized: r.opaque_maximized,
            corners: r.corners,
            font: r.font.clone(),
            icon_look: r.icon_look,
            side: r.side,
            layout_mode: r.layout_mode,
            tools_placement: r.tools_placement,
            label_combine: r.label_combine,
            search_mode: r.search_mode,
            align_left: r.align_left,
            start_left: r.start_left,
            floating: r.floating,
            show_desktop_sliver: r.show_desktop_sliver,
            gear_on_bar: r.gear_on_bar,
            start_mode: r.start_mode,
            start_logo: r.start_logo,
            dock_shelf: r.dock_shelf,
            desktop_frame: r.desktop_frame,
            island_dashboard: r.island_dashboard,
        }
    }

    /// Replaces the expected `align_left`; presets with `align_left: None` default to `!crate::win11()`, which depends
    /// on the machine the tests run on.
    fn align(self, align_left: bool) -> Self {
        Snap { align_left, ..self }
    }
}

fn base_normal() -> Snap {
    Snap {
        style: Style::Normal,
        pal: PALS[0],
        light: false,
        palette_source: PaletteSource::Static,
        on_accent: OnAccentMode::Auto,
        card_anchor: CardAnchor::MixBgText,
        bar_surface: BarSurfaceKind::Frosted,
        window_chrome: ChromeKind::Modern,
        backdrop: BackdropKind::None,
        bar_opacity: 100,
        opaque_maximized: false,
        corners: CornerMode::Round,
        font: FontSpec::SystemSans,
        icon_look: IconLook::Fluent,
        side: Side::Bottom,
        layout_mode: BarLayoutMode::FullWidth,
        tools_placement: ToolsPlacement::LeftLead,
        label_combine: LabelCombineMode::Combined,
        search_mode: SearchMode::Icon,
        align_left: os_align(),
        start_left: false,
        floating: false,
        show_desktop_sliver: false,
        gear_on_bar: true,
        start_mode: StartMenuKind::Win11,
        start_logo: StartLogoKind::Win11,
        dock_shelf: false,
        desktop_frame: false,
        island_dashboard: false,
    }
}

fn base_terminal() -> Snap {
    Snap {
        style: Style::Terminal,
        pal: PALS[1],
        corners: CornerMode::Square,
        font: FontSpec::Monospace,
        icon_look: IconLook::Terminal,
        start_logo: StartLogoKind::Terminal,
        ..base_normal()
    }
}

fn base_tiling() -> Snap {
    Snap {
        style: Style::Tiling,
        pal: PALS[3],
        icon_look: IconLook::Tiling,
        side: Side::Top,
        layout_mode: BarLayoutMode::TopStrip,
        ..base_normal()
    }
}

fn base_win98() -> Snap {
    Snap {
        style: Style::Win98,
        pal: PALS[6],
        light: true,
        on_accent: OnAccentMode::AlwaysWhite,
        card_anchor: CardAnchor::PureWhite,
        bar_surface: BarSurfaceKind::Win98Bevel,
        window_chrome: ChromeKind::Win98Bevel,
        corners: CornerMode::Square,
        font: FontSpec::Tahoma,
        icon_look: IconLook::Classic98,
        start_logo: StartLogoKind::Win98Flag,
        ..base_normal()
    }
}

fn base_win7() -> Snap {
    Snap {
        style: Style::Win7,
        pal: PALS[7],
        bar_surface: BarSurfaceKind::Win7Aero,
        window_chrome: ChromeKind::Win7Gloss,
        bar_opacity: EXPECTED_TOKEN_MIGRATION,
        icon_look: IconLook::Aero7,
        tools_placement: ToolsPlacement::Win7Dropdown,
        label_combine: LabelCombineMode::Titles,
        align_left: true,
        start_left: true,
        show_desktop_sliver: true,
        gear_on_bar: false,
        start_mode: StartMenuKind::Win7,
        start_logo: StartLogoKind::Win7Orb,
        ..base_normal()
    }
}

fn base_road() -> Snap {
    Snap {
        style: Style::Road,
        pal: PALS[4],
        light: true,
        on_accent: OnAccentMode::AlwaysWhite,
        card_anchor: CardAnchor::PureWhite,
        backdrop: BackdropKind::RoadFaceted,
        icon_look: IconLook::Road,
        ..base_normal()
    }
}

fn base_ruby() -> Snap {
    Snap {
        style: Style::Ruby,
        pal: PALS[5],
        on_accent: OnAccentMode::AlwaysWhite,
        backdrop: BackdropKind::RubyGradient,
        icon_look: IconLook::Ruby,
        ..base_normal()
    }
}

fn base_mac() -> Snap {
    Snap {
        style: Style::Mac,
        pal: PALS[11],
        palette_source: PaletteSource::Adaptive,
        on_accent: OnAccentMode::AlwaysWhite,
        bar_surface: BarSurfaceKind::LiquidGlass,
        window_chrome: ChromeKind::Glass,
        backdrop: BackdropKind::LiquidGlass,
        font: FontSpec::Inter,
        icon_look: IconLook::Oxid,
        layout_mode: BarLayoutMode::MacDock,
        tools_placement: ToolsPlacement::DockMinimal,
        search_mode: SearchMode::Pill,
        floating: true,
        start_mode: StartMenuKind::Mac,
        start_logo: StartLogoKind::Mac,
        dock_shelf: true,
        ..base_normal()
    }
}

fn base_caelestia() -> Snap {
    Snap {
        style: Style::Caelestia,
        pal: PALS[14],
        palette_source: PaletteSource::WallpaperDynamic,
        bar_surface: BarSurfaceKind::CaelestiaBar,
        side: Side::Left,
        layout_mode: BarLayoutMode::VerticalRail,
        tools_placement: ToolsPlacement::CaelestiaVertical,
        align_left: true,
        start_left: true,
        desktop_frame: true,
        island_dashboard: true,
        ..base_normal()
    }
}

fn base_win11(light: bool) -> Snap {
    Snap {
        style: if light { Style::Win11Light } else { Style::Win11Dark },
        pal: if light { PALS[9] } else { PALS[10] },
        light,
        on_accent: if light { OnAccentMode::AlwaysWhite } else { OnAccentMode::Auto },
        card_anchor: if light { CardAnchor::PureWhite } else { CardAnchor::MixBgText },
        ..base_normal()
    }
}

/// `align_left` a preset with `align_left: None` resolves to on this machine.
fn os_align() -> bool {
    !crate::win11()
}

struct Fixture {
    data: PathBuf,
    profile: PathBuf,
}

impl Fixture {
    fn new(data: PathBuf, profile: PathBuf) -> Self {
        Fixture { data, profile }
    }

    fn reset(&self) {
        let _ = std::fs::remove_dir_all(&self.data);
        let _ = std::fs::remove_dir_all(&self.profile);
        std::fs::create_dir_all(&self.data).unwrap();
        std::fs::create_dir_all(self.profile.join("WinRust")).unwrap();
        set_own_style(OwnStyle::Bar);
        reload();
    }

    fn data_file(&self, name: &str, text: &str) {
        std::fs::write(self.data.join(name), text).unwrap();
    }

    fn profile_file(&self, rel: &str, text: &str) {
        let p = self.profile.join(rel);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(p, text).unwrap();
    }

    fn refresh(&self) {
        reload();
    }
}

#[test]
fn golden_fixtures_match_a6cda22a() {
    if std::env::var_os(CHILD).is_some() {
        return; // the child process runs golden_fixtures_child itself
    }
    let root = std::env::temp_dir().join(format!("winrust-style-golden-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let data = root.join("ProgramData").join("WinRust");
    let profile = root.join("profile");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(profile.join("WinRust")).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", CHILD_TEST, "--ignored", "--nocapture"])
        .env(CHILD, "1")
        .env("WINRUST_GOLDEN_DATA", &data)
        .env("WINRUST_GOLDEN_PROFILE", &profile)
        .env("APPDATA", &profile)
        .env("LOCALAPPDATA", &profile)
        .env_remove("WINRUST_STYLE")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&root);
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && stdout.contains("1 passed"), "golden fixture child failed:\n{stdout}\n{stderr}");
}

#[test]
#[ignore = "run by golden_fixtures_match_a6cda22a in an isolated child process"]
fn golden_fixtures_child() {
    let data = PathBuf::from(std::env::var_os("WINRUST_GOLDEN_DATA").expect("child needs WINRUST_GOLDEN_DATA"));
    let profile = PathBuf::from(std::env::var_os("WINRUST_GOLDEN_PROFILE").expect("child needs WINRUST_GOLDEN_PROFILE"));
    super::storage::set_test_data_dir(Some(data.clone()));
    let f = Fixture::new(data, profile);

    // (1) colors.txt: empty / bg=202020 / accent=0A84FF / 8 slots / icon-only.
    f.reset();
    assert_eq!(Snap::of(&resolved()).align(os_align()), base_normal());
    assert_eq!(Snap::of(&resolved_bar()).align(os_align()), base_normal());

    f.data_file("colors.txt", "bg=202020\n");
    f.refresh();
    let bg_only = Pal {
        bg: rgb(0x20, 0x20, 0x20),
        line: rgb(0x3A, 0x3A, 0x3A),
        hover: rgb(0x2F, 0x2F, 0x2F),
        active: rgb(0x3A, 0x3A, 0x3A),
        accent: rgb(0x0A, 0x84, 0xFF),
        text: rgb(0xF5, 0xF5, 0xF7),
        dim: rgb(0x95, 0x95, 0x96),
    };
    assert_eq!(Snap::of(&resolved()).align(os_align()), Snap { pal: bg_only, ..base_normal() });

    f.reset();
    f.data_file("style.txt", "terminal");
    f.data_file("colors.txt", "accent=0A84FF\n");
    f.refresh();
    let terminal_accent = Pal { accent: rgb(0x0A, 0x84, 0xFF), ..PALS[1] };
    assert_eq!(Snap::of(&resolved_bar()).align(os_align()), Snap { pal: terminal_accent, ..base_terminal() });

    f.reset();
    f.data_file("colors.txt", "bg=101010;line=202020;hover=303030;active=404040;accent=0A84FF;text=F0F0F0;dim=909090;icon=00FF00\n");
    f.refresh();
    let eight_slots = Pal {
        bg: rgb(0x10, 0x10, 0x10),
        line: rgb(0x20, 0x20, 0x20),
        hover: rgb(0x30, 0x30, 0x30),
        active: rgb(0x40, 0x40, 0x40),
        accent: rgb(0x0A, 0x84, 0xFF),
        text: rgb(0xF0, 0xF0, 0xF0),
        dim: rgb(0x90, 0x90, 0x90),
    };
    assert_eq!(Snap::of(&resolved()).align(os_align()), Snap { pal: eight_slots, ..base_normal() });
    assert_eq!(custom_colors().unwrap()[7], rgb(0, 255, 0));
    assert_eq!(icon_ink(), rgb(0, 255, 0));

    f.reset();
    f.data_file("colors.txt", "icon=00FF00\n");
    f.refresh();
    assert_eq!(Snap::of(&resolved()).align(os_align()), base_normal());
    assert_eq!(custom_colors().unwrap(), [u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX, rgb(0, 255, 0)]);
    assert_eq!(icon_ink(), rgb(0, 255, 0));

    // (2) legacy mirrors matrix: corners x side x align-left x start-left x floating, bar-opacity.txt=85, ui-font.txt.
    f.reset();
    assert_eq!(Snap::of(&resolved_bar()).align(os_align()), base_normal());
    for (corners, expected) in [("round", CornerMode::Round), ("square", CornerMode::Square)] {
        f.reset();
        f.data_file("corners.txt", corners);
        f.refresh();
        assert_eq!(Snap::of(&resolved_bar()).align(os_align()), Snap { corners: expected, ..base_normal() }, "{corners}");
    }
    f.reset();
    f.data_file("style.txt", "win98");
    f.data_file("corners.txt", "round");
    f.refresh();
    assert_eq!(Snap::of(&resolved_bar()).align(os_align()), Snap { corners: CornerMode::Round, ..base_win98() });
    for (side, expected) in [("top", Side::Top), ("bottom", Side::Bottom), ("left", Side::Left), ("right", Side::Right)] {
        f.reset();
        f.data_file("side.txt", side);
        f.refresh();
        assert_eq!(Snap::of(&resolved_bar()).align(os_align()), Snap { side: expected, ..base_normal() }, "{side}");
    }
    f.reset();
    f.data_file("style.txt", "tiling");
    f.refresh();
    assert_eq!(Snap::of(&resolved_bar()).align(os_align()), base_tiling());
    for (raw, value) in [("0", false), ("1", true)] {
        f.reset();
        f.data_file("align-left.txt", raw);
        f.refresh();
        assert_eq!(Snap::of(&resolved_bar()).align(value), Snap { align_left: value, ..base_normal() });
        f.reset();
        f.data_file("start-left.txt", raw);
        f.refresh();
        assert_eq!(Snap::of(&resolved_bar()).align(os_align()), Snap { start_left: value, ..base_normal() });
        f.reset();
        f.data_file("floating.txt", raw);
        f.refresh();
        assert_eq!(Snap::of(&resolved_bar()).align(os_align()), Snap { floating: value, ..base_normal() });
    }
    f.reset();
    f.data_file("style.txt", "win7");
    f.data_file("align-left.txt", "0");
    f.data_file("start-left.txt", "0");
    f.refresh();
    assert_eq!(Snap::of(&resolved_bar()), Snap { align_left: false, start_left: false, ..base_win7() });
    f.reset();
    f.data_file("bar-opacity.txt", "85");
    f.data_file("ui-font.txt", "JetBrains Mono");
    f.refresh();
    assert_eq!(
        Snap::of(&resolved_bar()).align(os_align()),
        Snap { bar_opacity: 85, font: FontSpec::Custom("JetBrains Mono".into()), ..base_normal() }
    );
    f.reset();
    f.data_file("style.txt", "win7");
    f.data_file("bar-opacity.txt", "76");
    f.refresh();
    // B0 migrates the legacy opacity token: update EXPECTED_TOKEN_MIGRATION if the Win7 effective value changes.
    assert_eq!(
        Snap::of(&resolved_bar()),
        Snap { bar_opacity: EXPECTED_TOKEN_MIGRATION, ..base_win7() }
    );
    let combos = [
        ("combo1", "normal", "round", "top", "1", "0", "0", Some("JetBrains Mono")),
        ("combo2", "normal", "square", "bottom", "0", "1", "1", Some("JetBrains Mono")),
        ("combo3", "normal", "", "left", "1", "1", "0", None),
        ("combo4", "win7", "round", "right", "0", "0", "1", Some("JetBrains Mono")),
    ];
    for (tag, style, corners, side, align, start, floating, font) in combos {
        f.reset();
        if !style.is_empty() {
            f.data_file("style.txt", style);
        }
        if !corners.is_empty() {
            f.data_file("corners.txt", corners);
        }
        f.data_file("side.txt", side);
        f.data_file("align-left.txt", align);
        f.data_file("start-left.txt", start);
        f.data_file("floating.txt", floating);
        f.data_file("bar-opacity.txt", "85");
        if let Some(font) = font {
            f.data_file("ui-font.txt", font);
        }
        f.refresh();
        let (expected_side, expected_corners, expected_base) = match style {
            "win7" => (Side::Right, CornerMode::Round, base_win7()),
            _ => match side {
                "top" => (Side::Top, CornerMode::Round, base_normal()),
                "left" => (Side::Left, CornerMode::Round, base_normal()),
                _ => (Side::Bottom, CornerMode::Square, base_normal()),
            },
        };
        let expected = Snap {
            side: expected_side,
            corners: expected_corners,
            align_left: align == "1",
            start_left: start == "1",
            floating: floating == "1",
            bar_opacity: 85,
            font: font.map_or(FontSpec::SystemSans, |n| FontSpec::Custom(n.into())),
            ..expected_base
        };
        assert_eq!(Snap::of(&resolved_bar()), expected, "{tag}");
    }

    // (3) overrides.txt absent vs present (light=1; the foundation has no material_tier field yet).
    f.reset();
    assert_eq!(Snap::of(&resolved()).align(os_align()), base_normal());
    f.data_file("overrides.txt", "light=1\n");
    f.refresh();
    assert_eq!(
        Snap::of(&resolved()).align(os_align()),
        Snap { light: true, on_accent: OnAccentMode::AlwaysWhite, card_anchor: CardAnchor::PureWhite, ..base_normal() }
    );
    f.reset();
    f.data_file("style.txt", "oxid");
    f.data_file("overrides.txt", "light=1\n");
    f.refresh();
    assert_eq!(
        Snap::of(&resolved()).align(os_align()),
        Snap { pal: MAC_LIGHT, light: true, on_accent: OnAccentMode::AlwaysWhite, card_anchor: CardAnchor::PureWhite, ..base_mac() }
    );

    // (4) themes.txt one saved look + Theme::apply effect on the resolved snapshot.
    f.reset();
    f.data_file("themes.txt", "Night\troad\t74\tbg=101010;accent=FF8800;text=F0F0F0\n");
    f.refresh();
    let looks = themes();
    assert_eq!(looks.len(), 1);
    assert_eq!((looks[0].name.as_str(), looks[0].style, looks[0].opacity), ("Night", Style::Road, 74));
    assert_eq!(looks[0].colors[0], rgb(0x10, 0x10, 0x10));
    assert_eq!(looks[0].colors[4], rgb(0xFF, 0x88, 0x00));
    assert_eq!(looks[0].colors[5], rgb(0xF0, 0xF0, 0xF0));
    looks[0].apply();
    f.refresh();
    let applied = Pal {
        bg: rgb(0x10, 0x10, 0x10),
        line: rgb(0x2B, 0x2B, 0x2B),
        hover: rgb(0x20, 0x20, 0x20),
        active: rgb(0x2B, 0x2B, 0x2B),
        accent: rgb(0xFF, 0x88, 0x00),
        text: rgb(0xF0, 0xF0, 0xF0),
        dim: rgb(0x8B, 0x8B, 0x8B),
    };
    assert_eq!(Snap::of(&resolved()).align(os_align()), Snap { pal: applied, bar_opacity: 74, ..base_road() });
    assert_eq!(bar_style(), Style::Road);
    assert_eq!(themes(), looks);

    // (5) windows-looks.txt active wins over colors.txt (built-in pair, then a saved look paired with itself).
    f.reset();
    f.data_file("colors.txt", "bg=010203\naccent=FF0000\n");
    f.data_file("bar-opacity.txt", "40");
    let names = WindowsLooks { light: WindowsLooks::builtin_key(Style::Win11Light), dark: WindowsLooks::builtin_key(Style::Win11Dark) };
    f.data_file("windows-looks.txt", &format!("light={}\ndark={}\n", names.light, names.dark));
    f.refresh();
    let light = super::windows_looks::windows_is_light();
    assert_eq!(Snap::of(&resolved_bar()).align(os_align()), base_win11(light).align(os_align()));
    assert_eq!(Snap::of(&resolved()).align(os_align()), base_win11(light).align(os_align()));
    assert_eq!(bar_style(), if light { Style::Win11Light } else { Style::Win11Dark });
    f.reset();
    f.data_file("colors.txt", "bg=010203\naccent=FF0000\n");
    f.data_file("themes.txt", "Day\troad\t88\tbg=101010;accent=00AA00;text=F0F0F0\nNight\truby\t66\tbg=200010;accent=FF0088;text=FFFFFF\n");
    f.data_file("windows-looks.txt", "light=Night\ndark=Night\n");
    f.refresh();
    let night = Pal {
        bg: rgb(0x20, 0x00, 0x10),
        line: rgb(0x3B, 0x1F, 0x2D),
        hover: rgb(0x30, 0x12, 0x21),
        active: rgb(0x3B, 0x1F, 0x2D),
        accent: rgb(0xFF, 0x00, 0x88),
        text: rgb(0xFF, 0xFF, 0xFF),
        dim: rgb(0x9B, 0x8C, 0x93),
    };
    assert_eq!(Snap::of(&resolved_bar()).align(os_align()), Snap { pal: night, bar_opacity: 66, ..base_ruby() });
    assert_eq!(bar_style(), Style::Ruby);

    // (6) glass.txt default / font=1 / liquid=1, and ui-font.txt precedence over glass.txt's font choice.
    f.reset();
    f.data_file("style.txt", "oxid");
    f.refresh();
    let mac_light = mac_light();
    let mac_expected = |light: bool| Snap {
        pal: if light { MAC_LIGHT } else { PALS[11] },
        light,
        card_anchor: if light { CardAnchor::PureWhite } else { CardAnchor::MixBgText },
        ..base_mac()
    };
    assert_eq!(Snap::of(&resolved()).align(os_align()), mac_expected(mac_light).align(os_align()));
    f.data_file("glass.txt", "font=1\n");
    f.refresh();
    assert_eq!(glass_cfg().font, 1);
    assert_eq!(custom_ui_font(), None);
    assert_eq!(Snap::of(&resolved()).align(os_align()), mac_expected(mac_light).align(os_align()));
    f.data_file("glass.txt", "liquid=1\n");
    f.refresh();
    assert!(glass_cfg().liquid);
    assert_eq!(Snap::of(&resolved()).align(os_align()), mac_expected(mac_light).align(os_align()));
    f.data_file("glass.txt", "font=1\n");
    f.data_file("ui-font.txt", "JetBrains Mono");
    f.refresh();
    assert_eq!(glass_cfg().font, 1);
    assert_eq!(custom_ui_font().as_deref(), Some("JetBrains Mono"));
    assert_eq!(
        Snap::of(&resolved()).align(os_align()),
        Snap { font: FontSpec::Custom("JetBrains Mono".into()), ..mac_expected(mac_light).align(os_align()) }
    );

    // (7) atmosphere.txt (%APPDATA%\WinRust) active: pal()/card() win over colors.txt.
    f.reset();
    f.data_file("colors.txt", "accent=FF0000\nbg=101010\n");
    f.profile_file(r"WinRust\atmosphere.txt", "theme=1\nscenery=true\ntransparency=0\ngrain=25\n");
    f.refresh();
    assert!(super::atmos::current().is_some());
    let matrix = Pal {
        bg: rgb(0x2B, 0x2B, 0x2B),
        line: rgb(0x46, 0x50, 0x48),
        hover: rgb(0x38, 0x41, 0x39),
        active: rgb(0x40, 0x53, 0x44),
        accent: rgb(0x53, 0xB5, 0x59),
        text: rgb(0xB8, 0xFF, 0xCA),
        dim: rgb(0x90, 0xBB, 0x9B),
    };
    assert_eq!(*pal(), matrix);
    assert_eq!(card(), rgb(0x32, 0x32, 0x32));
    assert_eq!(icon_ink(), rgb(0xB8, 0xFF, 0xCA));
    let atmos_resolved = Pal {
        bg: rgb(0x10, 0x10, 0x10),
        line: rgb(0x2B, 0x2B, 0x2C),
        hover: rgb(0x20, 0x20, 0x20),
        active: rgb(0x2B, 0x2B, 0x2C),
        accent: rgb(0xFF, 0x00, 0x00),
        text: rgb(0xF5, 0xF5, 0xF7),
        dim: rgb(0x8E, 0x8E, 0x8F),
    };
    assert_eq!(Snap::of(&resolved()).align(os_align()), Snap { pal: atmos_resolved, ..base_normal() });

    // (8) caelestia.ini + caelestia-colors.txt with style.txt=caelestia.
    f.reset();
    f.data_file("style.txt", "caelestia");
    f.profile_file("caelestia-colors.txt", "bg=1E1E2E\naccent=89B4FA\ntext=CDD6F4\n");
    f.profile_file("caelestia.ini", "mode=dark\nscheme=catppuccin\n");
    f.refresh();
    let ini = std::fs::read_to_string(f.profile.join("caelestia.ini")).unwrap();
    assert_eq!(caelestia_ini::value(&ini, "mode").as_deref(), Some("dark"));
    assert_eq!(super::scheme::colors()[0], rgb(0x1E, 0x1E, 0x2E));
    assert_eq!(super::scheme::colors()[4], rgb(0x89, 0xB4, 0xFA));
    assert_eq!(super::scheme::colors()[5], rgb(0xCD, 0xD6, 0xF4));
    let caelestia = Pal {
        bg: rgb(0x1E, 0x1E, 0x2E),
        line: rgb(0x33, 0x34, 0x46),
        hover: rgb(0x2A, 0x2B, 0x3C),
        active: rgb(0x33, 0x34, 0x46),
        accent: rgb(0x89, 0xB4, 0xFA),
        text: rgb(0xCD, 0xD6, 0xF4),
        dim: rgb(0x7E, 0x83, 0x9B),
    };
    assert_eq!(Snap::of(&resolved()), Snap { pal: caelestia, ..base_caelestia() });

    // (9) oxid ACCENTS -> colors.txt slot4 -> resolved pal.accent equals each.
    for (i, hex) in OXID_ACCENTS.iter().enumerate() {
        f.reset();
        let colorref = (i != 0).then(|| rgb((hex >> 16) as u8, (hex >> 8) as u8, *hex as u8));
        try_set_custom_color(4, colorref).unwrap();
        f.refresh();
        let accent = rgb((hex >> 16) as u8, (hex >> 8) as u8, *hex as u8);
        if i == 0 {
            assert_eq!(custom_colors(), None, "Blue leaves the accent unset");
            assert_eq!(Snap::of(&resolved()).align(os_align()), base_normal());
        } else {
            assert_eq!(custom_colors().unwrap()[4], accent, "accent {i}");
            assert_eq!(Snap::of(&resolved()).align(os_align()), Snap { pal: Pal { accent, ..PALS[0] }, ..base_normal() }, "accent {i}");
        }
    }

    // (10) folder-style.txt mapping and style.txt resolution.
    assert_eq!(OwnStyle::parse(""), OwnStyle::Bar);
    assert_eq!(OwnStyle::parse("bar"), OwnStyle::Bar);
    assert_eq!(OwnStyle::parse("windows"), OwnStyle::Windows);
    assert_eq!(OwnStyle::parse("win7"), OwnStyle::Fixed(Style::Win7));
    assert_eq!(OwnStyle::parse("win11-light"), OwnStyle::Fixed(Style::Win11Light));
    f.reset();
    assert_eq!(Snap::of(&resolved_bar()).align(os_align()), base_normal());
    f.data_file("style.txt", "win7");
    f.refresh();
    assert_eq!(Snap::of(&resolved_bar()), base_win7());
    assert_eq!(Snap::of(&resolved()), base_win7());
    // A program's own style (rust-explorer's folder-style.txt) changes resolved() but not resolved_bar().
    f.reset();
    set_own_style(OwnStyle::Fixed(Style::Win7));
    assert_eq!(Snap::of(&resolved()), base_win7());
    assert_eq!(Snap::of(&resolved_bar()).align(os_align()), base_normal());
    set_own_style(OwnStyle::Windows);
    let win_style = if super::windows_looks::windows_is_light() { Style::Win11Light } else { Style::Win11Dark };
    assert_eq!(resolved().style, win_style);
    set_own_style(OwnStyle::Bar);

    // Known first-write orphan bug (B0 owns the fix): once overrides.txt exists, legacy mirror writes are ignored.
    f.reset();
    f.data_file("corners.txt", "round");
    f.data_file("side.txt", "top");
    f.refresh();
    let before = resolved_bar();
    assert_eq!((before.corners, before.side), (CornerMode::Round, Side::Top));
    try_update_overrides(|o| o.bar_opacity = Some(85)).unwrap();
    let saved = std::fs::read_to_string(f.data.join("overrides.txt")).unwrap();
    assert!(saved.contains("corners=round") && saved.contains("side=top") && saved.contains("bar_opacity=85"), "{saved}");
    f.data_file("corners.txt", "square");
    f.refresh();
    let after = resolved_bar();
    assert_eq!(after.corners, CornerMode::Round, "CURRENT: a legacy mirror write after overrides.txt is ignored");
    assert_eq!(after.side, Side::Top);
    assert_eq!(after.bar_opacity, 85);
}

/// Post-B0 expectation for the orphan-mirror bug documented at the end of `golden_fixtures_child`: a write to a legacy
/// mirror after `overrides.txt` exists should still be honoured (or the mirrors cleared). Ignored until B0 lands; run
/// through `golden_fixtures_match_a6cda22a` (needs its fixture environment, never touches the live data dir).
#[test]
#[ignore = "post-B0 expectation: run with the golden fixture environment"]
fn legacy_mirror_write_after_overrides_is_honored_post_b0() {
    let Some(data) = std::env::var_os("WINRUST_GOLDEN_DATA") else {
        eprintln!("skipped: needs WINRUST_GOLDEN_DATA/WINRUST_GOLDEN_PROFILE from golden_fixtures_match_a6cda22a");
        return;
    };
    let profile = PathBuf::from(std::env::var_os("WINRUST_GOLDEN_PROFILE").expect("needs WINRUST_GOLDEN_PROFILE"));
    super::storage::set_test_data_dir(Some(PathBuf::from(data)));
    let f = Fixture::new(PathBuf::from(std::env::var_os("WINRUST_GOLDEN_DATA").unwrap()), profile);
    f.reset();
    f.data_file("corners.txt", "round");
    f.data_file("side.txt", "top");
    f.refresh();
    try_update_overrides(|o| o.bar_opacity = Some(85)).unwrap();
    f.data_file("corners.txt", "square");
    f.refresh();
    assert_eq!(resolved_bar().corners, CornerMode::Square, "post-B0: legacy mirror write must be honoured");
    assert_eq!(resolved_bar().side, Side::Top);
}
