# ADR-0003: Taskbar Buttons Separate by Default

Status: Proposed
Date: 2027-01-01

## Context

The taskbar groups the windows of one app into buttons through `Opt::NeverCombine` (`topbar-never-combine.txt`). The setting has three modes:

- `0` (`Combined`): one icon-only button per app; its windows show in the hover preview.
- `1` (`Titles`): one button per window with its title.
- `2` (`Icons`): one button per window, icon only.

Two problems came with that model:

1. The setting was named "Never combine taskbar buttons" and its first choice was "Off (combine)". Users read "Off" as "grouping is off", though it meant grouping is on. The option names described the absence of a feature instead of the resulting taskbar.
2. The default was `Combined` only because an absent file read as `0`, and zero-valued choices deleted the file. An absent setting and an explicit `Combined` choice were indistinguishable. Changing the default to another mode would silently turn an explicit `Combined` choice into that new default unless zero values became persistable.

## Decision

1. **Default to `Icons`**: when `topbar-never-combine.txt` is absent, unreadable or invalid, the taskbar uses separate icon-only buttons, one per window (`ButtonMode::Icons`, stored value `2`).
2. **Persist explicit choices, including `Combined`**: `topbar` and `rust-settings` keep the file for every valid mode, including `0`. An absent file means "use the default"; a stored `0` means the user chose `Combined`.
3. **Resets restore `Icons`**: both the Buttons section reset and the full settings reset write the default mode instead of clearing the option to zero.
4. **Describe the taskbar, not the negation**: the setting is presented as "Taskbar buttons" with the choices "Combine into one button", "Separate, with titles" and "Separate, icons only". The labels and hint match the three stored modes without an "Off" state.

## Consequences

- A fresh install shows one icon-only button per window by default. The hover preview no longer appears on an unmodified taskbar because each button already stands for a single window.
- Users who previously picked `Titles` or `Icons` keep their stored mode. Users who never touched the setting move to `Icons`, including anyone who selected `Combined` under a build that deleted the file on `0`; they can choose "Combine into one button" once to restore the old behavior.
- The stored encoding stays compatible (`0/1/2`); no migration of existing non-zero files is needed.
- Styles that always labeled grouped buttons (Windows 7, wide side bars) lose those labels in the default `Icons` mode. Choosing `Titles` restores labels; `Combined` keeps the old style-driven behavior.
- Tests cover the absent-file default, persistence of explicit `0`, section and full reset behavior, and the unchanged mapping of the three stored values.
