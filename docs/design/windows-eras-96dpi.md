# Visual and Functional Design Specification for Native Windows Shells (XP through Windows 11) at 96 DPI

> All dimensional metrics are normalized to **96 DPI** (100% scale, `1 DIP = 1 EPX = 1 px`), applying $\text{px} = \text{pt} \times \frac{4}{3}$ and $\text{twips} = -15 \times \text{px}$.
> Evidence levels: `verified`, `accent_derived`, `approximate`, `community_extraction`, `community_shell_spec`, `msstyles_extract`.
>
> Companion machine-readable token schema: [windows-eras-tokens.json](./windows-eras-tokens.json).

---

## 1. Master Comparison Table Across Eras (96 DPI)

| Dimension | Windows XP (Luna) | Windows 7 (Aero Glass) | Windows 8 (Metro / Modern 1.0) | Windows 8.1 + Update 1 | Windows 10 (MDL2 → Fluent 1) | Windows 11 (Fluent 2 / WinUI 3) |
|---|---|---|---|---|---|---|
| **Visual language** | Luna (3D tactile plastic, UxTheme bitmaps) | Windows Aero (translucent, luminous DWM glass) | Metro / Modern UI (flat, orthogonal, dual environment) | Modern UI 1.5 (touch-desktop convergence) | MDL2 (2015) → Fluent Wave 1 (2017–2021) | Fluent 2 / WinUI 3 (calm, layered, rounded) |
| **Taskbar height** | 30 px (normal); resizable | 40 px (normal) / 30 px (small icons) | 40 px / 30 px | 40 px / 30 px | 40 px / 30 px | 48 px standard (32 / 72 px via `TaskbarSi` registry key) |
| **Radii (window / control / maximized)** | Top ~8 px / 1 px button / 0 px | 6 px window (5 px caption) / ~3 px control / 0 px | 0 / 0 / 0 px | 0 / 0 / 0 px | 0 / 0 (2 px late Fluent) / 0 px | 8 px window & flyout / 4 px control & tooltip / 0 px |
| **Dominant material** | Multi-stop plastic gradients (opaque, GDI sRGB) | Gaussian blur ($\sigma = 3.0$) + colorization + parallax reflections | Solid color + translucent taskbar without blur | Solid color + translucent taskbar without blur | Solid (2015) → 5-layer Acrylic + Reveal Highlight (2017+) | Mica / Mica Alt (windows), Desktop Acrylic (flyouts), Smoke (modals) |
| **Base typography (96 DPI)** | Tahoma 8 pt (~10.7 px); title Trebuchet MS Bold 10 pt (~13.3 px) | Segoe UI 9 pt (12 px) DirectWrite/ClearType | Desktop Segoe UI 9 pt; Metro Segoe UI Light 42 pt / 20 pt | Same as Win8 (Per-Monitor DPI up to 200%) | Segoe UI (14 epx body, 12 epx tooltips; MDL2 Assets) | Segoe UI Variable (`wght` + `opsz`), 14/20 epx body; Fluent Icons |
| **Start menu / Tiles** | Fixed 2-column menu; no tiles | 2-column Aero menu with search; no tiles | No Start button; fullscreen Start; 2 tile sizes (150, 310×150) | Start button restored; fullscreen Start; 4 tile sizes (70, 150, 310×150, 310) | Resizable 3-area menu + Live Tiles and folders | Centered floating panel (640×720 ref.); no Live Tiles |
| **Caption buttons (Min/Max/Close)** | Square jewels 21×21 px; Close red `#DE5C2F` | Joined capsule: 29×19–20 px, Close 48×19–20 px with glow | Flat ~26/45×20 px; Close `#C75050` / hover `#E04343` | Same as Win8 + auto-hide bar on Modern apps | Flat 46×32 px; Close hover `#E81123` | Flat 46×32 px; top-right corner 8 px; Snap Layouts |
| **Shadows** | No DWM shadow; desktop icons 135°, 2 px, 75% | DWM ambient shadow (`2 2 10 1 rgba(0,0,0,0.702)`) | Minimal desktop / 0 Metro | Minimal desktop / 0 Metro | Subtle directional shadow + minimal border | ThemeShadow: Layer 1, Control 2, Card 8, Tooltip 16, Flyout 32, Dialog/Window 128 + 1 px stroke |

---

## 2. Technical Summary by Era

### 2.1 Windows XP — Luna (Blue, Olive Green, Silver) + Royale / Zune

- **Palette (Luna Blue):** client `#FFFFFF`, dialogs `#ECE9D8`, Explorer side pane `#6487DC → #8CAAE6`, task cards `#D6DFF5`, taskbar `#245DDA` (gradient `#081BCB`, `#0062EA`, `#4977B4`), systray `#14A5F4`/`#5DB3FF`, Start button `#31A431` (`#008D00`/`#5EDB5E`), active titlebar `#0062EA`/`#081BCB`/`#0046D5` (text `#FFFFFF`), inactive ~`#8EB6D9`, text `#000000`, disabled `#A1A192`/`#808080`, input border `#7F9DB9`, selection `#316AC5`, orange hover `#F2C977`/`#E68B2C`, close `#DE5C2F`/`#FF3300`.
- **Geometry and material:** taskbar 30 px, titlebar 28 px, visible border ~3–4 px, caption buttons 21×21 px, push button 75×23 px (1 px indent), checkbox 13×13 px. Multi-stop vertical gradient in **sRGB** space or 9-slice bitmaps; Windows Classic fallback (`#D4D0C8`, `#0A246A`) when visual styles are disabled.
- **Typography and motion:** Tahoma 8/9/11 pt, Trebuchet MS Bold 10 pt (titlebars), Verdana Bold 8 pt (tool/palette titles), Franklin Gothic (>14 pt). Control state transitions are instantaneous (`0 ms`).

### 2.2 Windows 7 — Aero Glass (+ Aero Opaque / Aero Basic)

- **Palette:** client `#FFFFFF`, dialogs `#F0F0F0`, Sky glass `#74B8FC` (`rgba(116,184,252,0.42)`), `7.css` reference tint `#4580C4`, Aero Basic active `#99B4D1` / inactive `#D7E4F2`, text `#000000`, disabled `#6D6D6D`, outer window border `rgba(0,0,0,0.702)`, inner rim bevel `rgba(255,255,255,0.667–0.867)`, selection `#3399FF`, hover glow `#5DC4F0`, close `#D54F36` / hover `#D42809` (glow `#E68E75`) / pressed `#7D0D01`.
- **Material (6 GPU steps):** Gaussian blur $\sigma = 3.0$ (8.84 px measured SP1 transition span) → `ColorBalance` / `AfterglowBalance` / `BlurBalance` blend (inactive attenuation: color 40%, afterglow 60%, blur 65%) → diagonal `SQUEEGEREFLECTIONMAP` texture (~54°) with parallax → double 1 px bevel → white `TextGlowSize = 15` halo behind title text → DWM window shadow.
- **Geometry:** Superbar 40 px (30 px compact), Start Orb 54×54 px, app button 60 px (32 px icon), Show Desktop sliver ~15 px, window corner radius 6 px / caption capsule bottom radius 5 px, caption buttons 29×20 px and Close 48×20 px.
- **Typography and motion:** Segoe UI 9 pt (12 px) + Consolas (libre fallback `Selawik`). Hover/menu delay 400 ms; Aero Peek, Flip 3D, Aero Snap, Aero Shake.

### 2.3 Windows 8 — Metro / Modern UI 1.0

- **Palette:** desktop `#FFFFFF` / `#F0F0F0`, brand accent `#00ADEF`, active titlebar follows accent (centered title text), inactive ~`#EBEBEB`, close `#C75050` / hover `#E04343`, 8 Live Tile pairs with 2-stop horizontal gradients:
  - Teal `#008299 → #00A0B1`
  - Blue `#2672EC → #2E8DEF`
  - Purple `#8C0095 → #A700AE`
  - Dark Purple `#5133AB → #643EBF`
  - Red `#AC193D → #BF1E4B`
  - Orange `#D24726 → #DC572E`
  - Green `#008A00 → #00A600`
  - Sky `#094AB2 → #0A5BC4`
- **Geometry and material:** 0 px corner radius across every hierarchy; taskbar 40/30 px with flat alpha and no blur, **no Start button** (bottom-left hot corner instead); Metro grid 20×20 px; 2 tile sizes (150×150, 310×150, 10 px gap); Charms Bar ~86 px; fixed 320 px Modern Snap sidebar.
- **Typography and motion:** Segoe UI 9 pt (desktop) + Segoe UI Light 42 pt / 20 pt + Segoe UI Symbol. WinJS curve `cubic-bezier(0.1, 0.9, 0.2, 1)` over 367 ms + linear fade 83 ms.

### 2.4 Windows 8.1 + Update 1 (KB2919355) — Modern UI 1.5

- **Differences relative to Windows 8:**
  - Start button restored on the taskbar.
  - 4 Live Tile sizes (`70×70`, `150×150`, `310×150`, `310×310`, 10 px gap).
  - Metro layout grid tightened to 5×5 px.
  - Persistent Power and Search buttons on the Start screen.
  - Mouse right-click opens a classic context menu on tiles.
  - Modern apps gain an auto-hiding titlebar with Min/Close and can be pinned to the taskbar.
  - Continuous Modern Snap resizing without the fixed 320 px minimum.
  - Boot-to-desktop supported.
  - Per-Monitor DPI scaling up to 200%.
  - Built-in wallpaper resource range in `imageres.dll`: 20001–22101.

### 2.5 Windows 10 — MDL2 (2015) → Fluent Wave 1 (2017–2021) + Light Theme (1903+)

- **Dark palette:** base `#000000`, Explorer main `#202020` / Nav `#191919` / Status `#333333`, Chrome `#171717` / `#1F1F1F` / `#2B2B2B`, text `#FFFFFF` / secondary `rgba(255,255,255,0.60)` / disabled `#666666`, accent `#0078D7` (+ `Light1–3` / `Dark1–3` ramp), close hover `#E81123`, semantics: success `#128B44`, info `#2C71B9`, warning `#FDC214`, error `#D82429`.
- **Light palette (1903+):** `#FFFFFF`, Chrome `#F2F2F2` / `#E6E6E6`, text `#000000` / placeholder `rgba(0,0,0,0.671)` / disabled `#666666`.
- **Materials:** 5-layer Acrylic (backdrop → blur ~30 px → Exclusion / `TintLuminosityOpacity` 0.5 → 60–80% tint → ~4% noise; solid fallback on unfocused, battery saver, or accessibility) + Reveal Highlight (2 px pointer-lit border).
- **Geometry and typography:** 4 epx base grid, taskbar 40/30 px, titlebar 32 px, caption buttons 46×32 px, corner radius 0 px (2 px in late Fluent), hybrid 3-column Start menu with 48 px icon rail + Live Tiles, Action Center ~396 px. Segoe UI (14 epx body, 12 epx tooltip, line-height 1.25) + Segoe MDL2 Assets + Consolas.

### 2.6 Windows 11 — Fluent 2 / WinUI 3 (Light, Dark, and 4 High Contrast Themes)

- **Light palette (`Common_themeresources_any.xaml`):** base `#F3F3F3`, Alt `#DADADA`, Layer `rgba(255,255,255,0.502)`, Card `rgba(255,255,255,0.702)`, text `rgba(0,0,0,0.894)` / `0.620` / `0.447` / `0.361`, Control rest/hover/pressed `rgba(255,255,255,0.702)` / `rgba(249,249,249,0.502)` / `0.302`, stroke `rgba(0,0,0,0.059)` / `0.161`, accent `#0078D4`, semantics `#0F7B0F` (`#DFF6DD`), `#9D5D00` (`#FFF4CE`), `#C42B1C` (`#FDE7E9`), Smoke `rgba(0,0,0,0.302)`.
- **Dark palette:** base `#202020`, Alt `#0A0A0A`, Layer `rgba(58,58,58,0.298)`, Card `rgba(255,255,255,0.051)`, text `#FFFFFF` / `0.773` / `0.529` / `0.365`, Control rest/hover/pressed `rgba(255,255,255,0.059)` / `0.082` / `0.031`, stroke `rgba(255,255,255,0.071)` / `0.094`, accent `#60CDFF`, semantics `#6CCB5F` (`#393D1B`), `#FCE100` (`#433519`), `#FF99A4` (`#442726`).
- **High Contrast themes:** Aquatic (`#202020` / `#FFFFFF` / `#75E9FC`), Desert (`#FFFAEF` / `#202020` / `#903909`), Dusk (`#2D3236` / `#FFFFFF` / `#0063B3`), Night Sky (`#000000` / `#FFFFFF` / `#D5B4FD`).
- **Materials:** Mica (samples wallpaper once; falls back to `SolidBackgroundFillColorBase` when inactive), Mica Alt (tabbed windows; falls back to `BaseAlt`), Desktop Acrylic (transient flyouts only), Smoke (`rgba(0,0,0,0.302)` modal scrim), `ControlElevationBorderBrush` (3 px vertical gradient border).
- **Geometry and typography:** corner radii 8 px (windows/flyouts), 4 px (controls/tooltips), 0 px (maximized); taskbar 48 px (24 px icons, 3 px indicator, centered by default); titlebar 32/48 px; caption buttons 46×32 px; Segoe UI Variable (`wght` 100–700, `opsz` 8–36 pt, 9 ramp styles from 12 to 68 epx) + Segoe Fluent Icons + Consolas (libre fallbacks: `Selawik` + `Fluent UI System Icons`, MIT).
- **Motion curves (60 Hz):** Direct In `(0, 0, 0, 1)` 167 / 250 / 333 ms; Point-to-Point `(0.55, 0.55, 0, 1)` 167 / 250 / 333 ms; Direct Out `(0, 0, 0, 1)` 167 ms + fade; Smooth Out `(1, 0, 1, 1)` 167 ms; Fade `linear` 83 ms; Elastic In 667 ms (3 keyframes).

---

## 3. Unified Design Token Schema (6 Eras)

The full machine-readable token schema covering `win_xp_luna_blue`, `win_7_aero_glass`, `win_8_metro`, `win_8_1_update1`, `win_10_fluent_dark`, and `win_11_fluent2` is stored in [windows-eras-tokens.json](./windows-eras-tokens.json) (`schema_version: "1.1.0"`, `reference_dpi: 96`, `color_format: "standard_hex_rgb_and_straight_alpha_0_to_1"`).

Each era entry follows the same top-level structure:

- `meta`: display name, design language, variants, blending color space (`srgb` or `linear`), and compositor mode.
- `palette` (or `palette_modes` for light/dark dual palettes in Windows 11): hex RGB values, straight alpha (`0.0–1.0`), and evidence tag (`source`).
- `materials`: chrome, shell surface, flyout, modal scrim, and shadow definitions including inactive/accessibility fallbacks.
- `geometry`: base grid, taskbar, window frame/radii, control dimensions, and Start surface metrics at 96 DPI.
- `typography`: font families, libre fallbacks, icon font, sizes, weights, and rendering mode.
- `motion`: easing curves, durations, and era-specific shell transitions/features.

`win_8_1_update1` declares `"inherits": "win_8_metro"` and applies `geometry_overrides` and `motion_overrides` to capture only its deltas cleanly.

---

## 4. Rust Architecture Checklist (Win32 / Direct2D / WGPU)

### A. Parameterizable `ThemeEngine` Properties

- Semantic role resolution (`ColorRole`, `MaterialId`, `CornerRadiusClass`, `ElevationLevel`, `TypographyStyle`).
- Reactive subscriptions to `WM_DWMCOLORIZATIONCOLORCHANGED`, `WM_THEMECHANGED`, `WM_SETTINGCHANGE` (`ImmersiveColorSet`), `WM_DPICHANGED`, `WM_ACTIVATE`, `SPI_GETHIGHCONTRAST`, and Battery Saver state.
- Automatic accent ramp derivation (`Light1–3` / `Dark1–3` for Windows 10/11; `ColorBalance` / `AfterglowBalance` / `BlurBalance` for Windows 7).
- Per-era blending color space (`Srgb` for XP/7 vs. `Linear` for Fluent 10/11).
- Separation between visual border thickness (0–1 px) and outer resize hit-testing margin (7–8 px), plus left vs. centered title alignment.
- Policy-driven motion engine (`0 ms` XP, `367 ms` Win8/8.1, `167–333 ms` Win11) respecting reduced-motion settings.

### B. GPU Passes (WGPU / Direct2D / DirectComposition)

- **Pass 0:** Wallpaper cache for Mica / Mica Alt (single blurred texture sampled by `frag_coord / monitor_size`).
- **Pass 1:** Dual Kawase pyramid / `D2D1_EFFECT_GAUSSIAN_BLUR` ($\sigma = 3.0$ for Aero; ~30 px for Acrylic).
- **Pass 2A/2B/2C/2D:** Aero Glass shader (colorization + `SQUEEGEREFLECTIONMAP` + double bevel + `TextGlowSize = 15`), 5-layer Acrylic shader (Exclusion + tint + 4% noise), Reveal Highlight shader (radial spotlight on 2 px border), and SDF / 9-slice sRGB renderer for XP / Basic / Win8.
- **Pass 3:** `ThemeShadow` elevation passes (levels 1–128) + `ControlElevationBorderBrush` (3 px vertical gradient border).
- **Pass 4:** DirectWrite (`opsz` axis on Segoe UI Variable) + multi-resolution icon assets (16 / 20 / 24 / 32 / 48 / 256 px).

### C. 6 Critical Pitfalls to Avoid

1. **ClearType on alpha-channel render targets:** composite the glass or opaque surface first, or use grayscale antialiasing / dual-source blending over Acrylic.
2. **Straight vs. premultiplied alpha:** always convert to premultiplied alpha before bilinear sampling in Direct2D or WGPU.
3. **WCAG ≥ 4.5:1 contrast over glass/Acrylic:** always validate worst-case composited contrast **without blur**.
4. **Fractional DPI (125% / 150% / 175%) without pixel snapping:** round 1-DIP strokes with `max(1.0, (px * scale).round())` and center odd-width strokes on `0.5` pixel centers.
5. **`0xAARRGGBB` vs. `0x00BBGGRR` channel inversion:** encapsulate both formats in distinct Rust newtypes (`ArgbU32` and `ColorRef`).
6. **Ignoring the inactive window state:** switch `MaterialState` on `WM_ACTIVATE` (Windows 11 → `SolidBackgroundFillColorBase`; Windows 7 → inactive balance factors).
