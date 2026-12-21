# The input-language switcher is gone from topbar

## What was wrong

The right end of the bar still drew an input-language label (`ENG`, `DEU`, `中`…) and treated it as a
button: left click opened the input-language picker, right click switched to the next layout. The
`topbar-no-lang.txt` option could hide the label, but the user reported it showing again; the option's
toggle was not even in the current settings window (it exists only in `settings_backup.txt` and in the
sibling worktrees).

## What changed

The switcher UI is removed outright instead of hidden by an option:

- `main.rs`: the `LANG` hit id, the `SYS_LANG` slot, the two `LANG` click arms, the tooltip anchor and
  the label refresh worker's messages and timer wiring (the 80 ms timer stays as `DRAG_POLL_TIMER`
  because it also polls a drag held over the bar).
- `geometry.rs`: `lang_slot()` is gone; the system group is just wifi + volume + battery.
- `paint.rs` / `mac.rs`: the language slot, its hover glow and the `paint_language` call are gone in the
  horizontal, vertical and macOS dock styles.
- `buttons.rs`: no `LANG` hit region; the wifi hit region starts at the group's left edge.
- `popups.rs`: no "Input language: …" tooltip.
- `shelf.rs`: the notch no longer shows the two-letter language.
- `lang.rs` / `lang/profile.rs`: the label worker, the picker menu and the layout-name helpers it
  needed are gone. The Win+Space fallback (`next_lang`, `set_lang`, `choices`) stays, so switching
  layouts with the keyboard still works when Explorer is not the shell.
- `fly.rs`: `has_text_input`, only used by the removed label refresh, is gone.
- `Opt::NoLang` / `topbar-no-lang.txt` stays as a retired entry: removing it from `OPTS` would shift
  every option after it onto another option's file.

The UI language (i18n, `t!` / `tf!`, Bar settings → Language) is untouched.

## How it was verified

- `cargo check -p topbar` passes with no warnings.
- `cargo test -p topbar`: 347 passed, 5 ignored, 2 failed. Both failures
  (`tray::tests::icon_query_uses_the_drawn_slot_in_the_bar_or_overflow` and
  `tray_flyout_tests::overflow_stays_open_for_icon_clicks_and_the_apps_menu`) reproduce on unmodified
  `HEAD` on this machine (checked with a stash), so they are environment-dependent and pre-existing.
- `cargo clippy -p topbar --all-targets -- -D warnings` still reports pre-existing lints in
  `fly.rs`, `second.rs` and `apps.rs` that are also present on unmodified `HEAD` and outside this change.

## Follow-up fix (2026-12-21): the wifi/cable icon was dropped

The switcher removal also deleted the horizontal-path `net_icon()` draw call in
`paint.rs`, while `SYS_WIFI` width stayed reserved - an invisible 32 px hit region
(64 px at 200% DPI) between the Argus widgets and the volume icon, which read as a
gaping hole and made hover/click feel like it selected both icons.
Restored: `net_icon(dc, x + sc(SYS_WIFI) / 2, mid, icon_sc(17), f_glyph);`
Verified: rebuilt release topbar and reinstalled; the icon draws again.
