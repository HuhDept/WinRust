# Shortcuts and the interface font picker

This review follows the [Settings redesign](settings-design.md). It covers the standalone
[editor](../plugins/rust-shortcuts/src/), the Settings handoff, and the
[font dialog](../plugins/rust-settings/src/font_picker/) reached from Personalization.
A top-level page capture missed the original picker. Include the actual child window
in future reviews and verify its keyboard, filtered and empty states.

## Findings and changes

| Area | Previous behavior | Current behavior |
| --- | --- | --- |
| Window and navigation | The editor repeated selection with a marker and colored tiles. Tool identifiers competed with the names. | Settings caption controls, sidebar geometry, single selected fill with a colored glyph, readable tool names and filtered counts. Executable names remain searchable. |
| Browsing | Each action had its own container, scope text and outlined keys. A long list mixed unrelated tasks. | One surface per group with aligned labels, right-aligned keycaps and a plain Disabled value. Scope appears once. The bar and desktop list separates capture, system, window and desktop actions. |
| Search | The painted search control lacked standard text editing. | A native edit supports selection and paste. Ctrl+K or Ctrl+F focuses search. Empty results and unavailable tools have distinct states. |
| Assigning keys | Recording competed with navigation. Conflict feedback could clip in narrow windows. | The active row shows recording, Win, Disable and Cancel controls. Keep the row visible. Refuse a conflicting binding and identify its owner. |
| Reset | A broad reset could discard custom bindings hidden by filters. | A row reset appears beside a changed binding. Bulk reset confirms the affected count and uses the matching actions. The [store](../common/src/shortcuts/store.rs) rechecks the saved state and conflicts under the write lock. |
| Font search | Sunken search border, dotted selection and a fixed list left a large blank area for three results. | Native edit and list controls use the shared field, focus and selection treatments. The top stays fixed as the list shrinks from six slots to a minimum of two. |
| Font preview | A large centered sample and repeated font name gave little sense of reading text. | A left-aligned heading and body sample show letters, numerals and punctuation in the highlighted face. Standard Apply and Cancel buttons sit below. An unchanged or absent selection disables Apply. |

## Design ownership

These are custom Win32 surfaces with DirectWrite and a GDI fallback. Both programs use
[shared tokens](../common/src/ui/tokens.rs), [type rendering](../common/src/ui/ink.rs),
[caption and scrolling geometry](../common/src/ui/chrome.rs), [edit hosting](../common/src/ui/edit.rs)
and [contrast rules](../common/src/ui/contrast.rs). At 96 DPI, navigation is 264 pixels wide,
group content is inset 18 pixels, rows are 52 pixels high, fields are 32 pixels high and
picker items are 36 pixels high. Use those roles for layout, hit testing and focus.

Run `python scripts/audit-ui-tokens.py --details` to review remaining literals.
Shortcuts went from 69 matched scaling calls, 25 corner calls, five RGB calls and one
GDI font creation site across eight Rust files to zero of each across twelve files.
The scan counts specific call patterns only. Shared code is listed separately.
Review geometry by eye as well, especially where a custom font changes ascenders.

## Windows regression checks

- At 150% scaling, search for Google in Personalization. The test machine returned three
  families from 754. Move to the next family and inspect both preview lines. Extend
  the query to zero matches, confirm Apply is disabled, then dismiss without saving.
- In a separate process, point `WINRUST_SHORTCUTS` at a disposable file containing
  `shell.open_files = Win+F`. Attempt to assign Print Screen to Open the file manager.
  Confirm Screenshot retains the binding and the file is unchanged.
- Disable Show the desktop, search for that action, confirm reset and verify the
  Win+F override remains. Check the confirmation count and the restored Win+D keycaps.
- Check the editor in dark and light themes. At minimum width, inspect the conflict
  message beside reset and the recording controls on the File manager page.
- Still to verify on additional systems are live Narrator interaction with painted rows,
  right-to-left layouts, extreme text scaling, and movement across mixed-DPI monitors.
  The isolated check does not exercise changing a user's active global hotkeys or font.
