# Settings dialog and flyout review

This is the follow-up to the [Settings audit](ui-audit.md). The review covers native windows and the transient UI painted inside the main window. Start at the action and follow the call until the surface opens, including error and recovery paths. Checking the Settings page alone missed the font picker and the secondary media browser.

## Ownership and review coverage

| Surface | Implementation | Checks |
| --- | --- | --- |
| Interface font, resource 201 | [Family chooser](../plugins/rust-settings/src/font_picker/) | Native search, list, preview, no matches, Apply and Cancel. Verify the typed family stays legible independently of the sample. |
| Questions, warnings and errors, resource 202 | [Confirmation renderer](../plugins/rust-settings/src/confirm.rs) and [layout](../plugins/rust-settings/src/confirm/) | Uninstall, both cleanup actions, saved Wi-Fi password, Bluetooth PIN, Windows Update license and single-action errors. Review the action labels, default focus, scroll thumb and full text. |
| Developer channel decisions, resource 202 | [Channel dispatch](../plugins/rust-settings/src/rows/winrust_channel_io.rs) | Opt-in, return to Stable, sign-in consent, missing Git and missing credential manager. Worker requests still cross the UI queue. Release downloads, credentials and installation are outside the visual fixtures. |
| Custom colors, resource 203 | [Color chooser](../plugins/rust-settings/src/color_picker/) | Personalization and solid wallpaper use the same chooser. Test spectrum selection, hex and RGB, invalid input, Cancel and how the swatch relates to Hex. |
| Wallpaper, lock screen, video, Start icon and folders | [Media broker](../plugins/rust-settings/src/media_picker.rs) | Windows owns IFileOpenDialog. Pictures, videos and Start icons use distinct filters and history. The Start icon filter includes ICO. Defender and screenshot folders use the WinRust Explorer chooser when configured. Its Windows option and the default Windows path use the same native folder dialog. Cancel ends the action. Tests verify failure routing. |
| Picker recovery, resource 204 | [Recovery browser](../plugins/rust-settings/src/media_picker/) | Open only after a Windows dialog failure. Check typed paths, disabled Open, empty lists, selection, Back and Up, folders and file filters. It has a file list without thumbnails. |
| Network and schedule entry | [Prompts](../plugins/rust-settings/src/prompts.rs), [popup layout](../plugins/rust-settings/src/draw/popups.rs) | Hidden SSID, known and hidden network keys, enterprise username and password, hotspot name and key, proxy, PAC, DNS, IPv4, night light, invalid addresses and Escape. The [field title](../plugins/rust-settings/src/draw/prompt.rs) stays visible during validation. Inline hints and errors share the title baseline using the measured font metrics. Longer text wraps upward to leave the field in place. Use sample inputs. |
| Status and timed confirmation | [Popup layout](../plugins/rust-settings/src/draw/popups.rs), [input](../plugins/rust-settings/src/handlers.rs) | Temporary messages, validation, display countdown, Keep changes and Revert. Click targets and painting share the geometry. Use a simulated countdown for visual review. |
| Dropdowns | [Placement](../plugins/rust-settings/src/labels/picker.rs), [keyboard](../plugins/rust-settings/src/pick_keys.rs) | The shared list covers display, sound, power, network, appearance, wallpaper, language and taskbar options. Exercise a long list at minimum height. Verify trigger clearance and visible keyboard selection. |
| Search and launcher | [Fields](../plugins/rust-settings/src/fields.rs), [sidebar](../plugins/rust-settings/src/sidebar.rs), [compact view](../plugins/rust-settings/src/mini/) | Check both focused native edits, filtered results, the small launcher footer and keyboard order. Check inline second-click confirmations in their rows separately from dialogs. |
| Context menus | [Menu renderer](../plugins/rust-settings/src/context_popup.rs) | Wireless, Bluetooth and the compact launcher. Windows tracks input and draws the outer frame. Native menu painting is retained for system contrast themes. |

The [shared tokens](../common/src/ui/tokens.rs) define the modal width, fields, actions, spectrum, focus mark, popup insets, shadows, scrolling and banner geometry. Keep selection, edit focus and keyboard button focus visually distinct. In left-to-right layouts, actions precede Cancel or Close. Initial focus on a destructive decision goes to Cancel. The native dialog manager handles tab order and Escape.

Windows controls its own file browser, title bars, text-edit context menus, accessibility settings, adapter properties, sound control panel, Bluetooth transfer and UAC. Separate applications own uninstallers, Shortcuts, Taskbar file editors, browser sign-in, and the elevated installer. The Settings review covers the handoff. It does not certify those external windows or change system-wide styles.

## Repeating the checks

Run the package check and the shared UI tests. The interactive tests below open real controls with sample data. They discard the answer and never dispatch the action. Test builds use the repository's test language. Use the normal executable for final localization review.

```powershell
./scripts/check.ps1 -p rust-settings
cargo test --locked -p winrust-common --features ui --lib ui::
$env:WINRUST_REVIEW_DIALOG = 'saved'
cargo test --locked -p rust-settings --bin rust-settings dialog_review::review_modal -- --exact --ignored
$env:WINRUST_REVIEW_MEDIA = 'picture'
cargo test --locked -p rust-settings --bin rust-settings media_picker::fallback::tests::review_browser -- --exact --ignored
```

The [modal fixture](../plugins/rust-settings/src/dialog_review.rs) lists the available scenarios. The browser fixture also accepts video and folder modes. Use a sample directory through WINRUST_REVIEW_DIR. Check both mouse and keyboard cues and compare light and dark versions of the same state.

For frame inspection use the visible bounds from DWM on the foreground dialog. At 150% scaling, GetWindowRect included invisible resize margins of nine pixels on both sides and the bottom. PrintWindow returned black there. For custom client areas, request PW_CLIENTONLY. Do not infer frame thickness from an uncropped PrintWindow image.

The visual pass used 150% scaling, sample data for sensitive flows and focused geometry and contrast tests. Remaining manual coverage includes live Narrator announcements, mixed-monitor movement, right-to-left layouts and assistive input on painted controls. A visual fixture cannot verify pairing, installation, network, license acceptance, display switching or destructive side effects.
