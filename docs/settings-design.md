# Settings design tokens

Settings and Shortcuts draw their Win32 controls using GDI+, DirectWrite and a GDI fallback. The
[token file](../common/src/ui/tokens.rs) defines the shared measurements and type
roles. [Common style](../common/src/style/mod.rs) owns user-selected fonts, palettes and corner
preferences. Both apps resolve them into [Theme](../common/src/ui/mod.rs)
and apply [contrast rules](../common/src/ui/contrast.rs). See the
[Shortcuts and font picker audit](shortcuts-audit.md) for interaction checks.

## Audit of the reviewed redesign

The comparison starts at the approved accessibility and borderless design. It measures the
subsequent token refactor. The [visual review](ui-audit.md) covers the earlier redesign.

| Source signal in Settings | Before | After | What to review |
| --- | ---: | ---: | --- |
| Literal text or icon size passed to Ink | 140 | 0 | All three drawing methods now require typed roles. |
| Single integer passed to a scaling helper | 581 | 441 | Check shared alignment, hit areas and repeated spacing first. |
| Integer passed directly to the corner helper | 71 | 51 | Check whether a new shape is an existing control. |
| Numeric RGB calls | 61 | 61 | Distinguish theme inputs, artwork, samples and tests from functional UI. |
| GDI font creation sites | 5 | 5 | Main cache, family sample, security title fitting and two test fonts. |

Run `python scripts/audit-ui-tokens.py --details` for the repo inventory and per-file
Settings breakdown. It scans Rust source, including tests, prototypes, artwork and comments.
It counts matches, so two calls on one line count twice. It misses arithmetic, other helper
names, hex colors and resource templates. A zero count alone cannot establish consistency.

## Which value to use

Dimensions are logical pixels at 96 DPI. Convert once at the point where a rectangle is
constructed. Keep the source of the rectangle common to painting, hit testing and focus.

| Area | Rule |
| --- | --- |
| Page | Center the content column with 24 px gutters and an 860 px maximum. Use the shared 264 px sidebar and 84 px header. |
| Navigation | Use the same 36 px icon slot in the title and page list. Use the selected fill and accent glyph. Keep the keyboard indicator separate. |
| External destinations | Place the external-link glyph in the trailing icon slot. Launch the destination on click or explicit keyboard activation and keep the current page selected. Page traversal skips external links. Search results for individual shortcuts open the corresponding tool in WinRust Shortcuts. |
| Forms | Use one surface for related controls. Align captions and labels. A 52 px row centers a 32 px control, leaving 10 px above and below. The group adds 8 px to reach 18 px on every side. Gaps are outside the clickable rows. |
| Row highlights | Hover, focus and search use the same rectangle. In groups, the side inset equals the group edge plus the vertical highlight inset. At 150% scaling that leaves 18 physical pixels to the group’s outer edge. Keep the full click target. |
| Explorer context menu | Keep app switches visible. Group Windows commands and other extensions behind counted disclosures. Use the leading chevron and Enter for details, the trailing switch and Space for enablement. Search includes collapsed entries and their registered names. |
| Overview | Keep independent subjects grouped. At 600 px of content width Display spans the height of Sound, the 14 px gap and Power. Each group has 16 px of inset. The Taskbar grid switches at 620 px to fit its labels. |
| Text | Use PAGE 25, SECTION 17, BODY 14.5, COMPACT 13.5, HELPER 12.5 and CAPTION 12. Use regular 400 or semibold 600. Reserve preview sizes for simulated content. |
| Glyphs | Use glyph_size roles such as NAV, CHEVRON and CHECK. The type system distinguishes these from text sizes. |
| Inputs | Use combo_rect for the trigger and popup anchor. Both share the field fill, 12 px text inset and 34 px trailing slot. Popup rows are 36 px high with 6 px outer padding. Use item_edge for both drawing and clicks at fractional DPI. |
| Sliders and switches | Use track for slider layout, including the value column. The 10 px thumb radius also defines the drag grab distance. Switches measure 40 × 20 with a 4 px inset. |
| Drive usage | The shared meter in `draw/storage.rs` fills the occupied fraction. Power & storage shows free and total space. System overview and About show used and total space. Skip the bar if capacity is unknown. |
| Scrollbars | Use `chrome::scroll_indicator` for both panes. Scale the 3 px width once, inset it 5 px and retain the main pane’s 13 px drag strip. Dropdowns use the same width. |
| Outer edge | Windows chooses frame thickness. The window edge blends 8% foreground into the background, with the system foreground preserved in high contrast. |
| Shape and motion | Corner values are diameters. Respect square themes. The popup uses a 3 px offset, a 10 px falloff and a 180 ms reveal. Omit the shadow in contrast mode. Skip the reveal when motion is disabled. |
| Color | Use Theme roles for foreground, secondary text, status, surface and selection. Settings and Shortcuts derive cards, fields, segmented controls and popups from the chosen background while preserving explicit palette choices. Form tests check 4.5 to 1 for text and 3 to 1 for tracks on preset and custom backgrounds. |

## Remaining work in order of impact

1. **Settings forms and navigation.** The [dialog review](settings-dialogs.md) covers popups and search. Status chips and several overview
   interiors still position details locally. Extract geometry when a second component needs the
   same rule. Check long labels and keyboard focus before changing the type scale. The GDI
   fallback still approximates DirectWrite with a smaller cache of font sizes.
2. **Taskbar and previews.** The real bar has separate layout and theme modules. The Settings
   previews use local coordinates and sample colors. Share underlying layout ratios before
   adjusting the bar or preview again. Keep icon artwork and monitor simulations proportional.
3. **Explorer and pickers.** Explorer already models density in `compact.rs`. Its picker and
   the Settings font dialog use separate layouts. Check selection, font scaling, focus and
   spacing at each density. Preserve native dialog units in resource templates.
4. **Search, Shortcuts and WinTools.** Search has multiple GDI font creation paths.
   Shortcuts now shares Settings rows and type roles. WinTools has a shared theme
   alongside per-tool font sizes. Consolidate text roles before changing component heights.
5. **Installer and other plugins.** The installer has its own padding, font factory and
   color literals. Task Manager and media widgets also resolve independent themes.
   Move a role into common style when two implementations agree on its purpose and units.
   A plugin's content density and artwork can stay local.

## Review a change

- Prefer an existing row and its layout helper. When adding a shared measurement, name it
  for the purpose it serves. Derive dependent values and keep one-off drawing coordinates local.
- Run `scripts\check.ps1 -p rust-settings` and compare the inventory. Check narrow and wide
  windows at 100%, 125%, 150%, 175% and 200% scaling. Include custom DPI for boundary tests.
- Inspect regular, hover, keyboard focus, selected and disabled states. Include light, dark,
  contrast, square corners and reduced motion. Check long translated text and custom fonts.
- Compare matching captures including open menus and nested pages. The refactor check used
  19 offscreen renders. Eighteen matched exactly. The only changed pixels were in the live
  clock digits. For the follow-up Windows checks, see the [dialog review](settings-dialogs.md).
