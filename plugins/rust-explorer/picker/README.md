# WinRust file picker

Opens a file, or chooses a folder, in a window that looks and works like WinRust Explorer: Quick access and drives on the left, the path as clickable parts, a list with name, date, type and size that sorts by a click on a column, and a field that filters the open folder.

| Key | Does |
|---|---|
| Enter, Esc | open or choose, cancel |
| Alt+Left, Alt+Right, Backspace or Alt+Up | back, forward, the folder above (also the thumb buttons of a mouse) |
| Ctrl+L, F4 or Alt+D | the path as text; a wrong one stays to be corrected |
| Ctrl+F or F3 | filter the open folder; `*.txt` typed as the file name filters by it |
| F5 | read the folder again |
| Ctrl+Shift+N | new folder, when a folder is chosen; its name can be typed at once |
| Ctrl+H | show hidden files, in this window only |
| letters in the list | jump to a name; the menu key sorts |

Shortcuts are Explorer's from WinRust Shortcuts. Every control has a name for screen readers, a contrast theme of Windows is followed, and the window keeps its size. A folder is read away from the window: a network share that does not answer does not block it.

**Windows dialog** returns to the app's own picker for multiple selection, shell locations, cloud providers or app-specific controls. Save As stays native.

`choose_folder` lists folders only. The open folder is the choice until another is selected. It is used while WinRust Explorer replaces Windows Explorer (`replacement_file_manager`). Otherwise, and from **Windows dialog**, the caller gets the folder chooser of Windows.

## WinRust applications

The workspace links the picker directly into WinTools (Notepad, media, subtitles and registry imports), the Settings picture and video wallpaper choosers, Task Manager's empty Browse prompt and Explorer's program chooser. Folders are chosen with it in Settings (Defender exclusion and scan, screenshot folder), Explorer (start folder, a desktop icon group that shows a folder) and the topbar's settings (screenshot folder). There is no background process on this path. The picker returns an existing file to its caller. Each application remains responsible for opening it. The last folder is kept in memory on the calling UI thread.

## Optional desktop companion

Build the companion with the commands below. Run `target\release\winrust-picker.exe` from a regular, non-elevated terminal to enable it for your desktop session. Use `target\release\winrust-picker.exe --stop` to stop listening after the active picker closes. It does not add a startup task.

The companion is opt-in because it adds latency. Windows creates its own dialog first. An out-of-process [WinEvent listener](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook) looks for standard desktop Open controls, an empty filename, a local drive path and a recognizable file mask. After explicit selection it rechecks the same controls and folder, supplies the chosen path and invokes the application's Open button. The host keeps its validation and may reject the selection. Use **Windows dialog** to change an external app's file type.

The listener hides the original Open dialog while you use the picker. A short flash is possible because Windows shows the dialog before notifying the listener. **Windows dialog** restores the same window. Cancellation goes back to the host. A busy application can keep its own dialog. Task Manager will show two companion processes. The second waits on a private pipe and can restore the marked window if the listener crashes. It receives only a window handle. Stop the companion with `--stop` so the recovery process can exit with it.

Some browsers, including Vivaldi, display the user profile name in the folder address instead of a drive path. The listener recognizes the local profile name and the English labels Desktop, Documents, Downloads, Pictures, Music and Videos. Windows supplies the actual known folder paths, including local redirects. Network shares and unknown locations stay native.

Custom, elevated, sandboxed, prefilled or unrecognized dialogs may stay native. If you need a virtual folder or multiple files, use the native fallback. The listener never patches applications or changes file associations.

## Development

From the repository root, run the following in PowerShell.

```powershell
cargo build --release --locked -p winrust-picker
cargo test --locked -p winrust-picker
cargo test --locked -p winrust-picker --bin winrust-picker -- --ignored
cargo test --locked -p winrust-picker --lib -- --ignored
cargo test --locked --release -p winrust-picker --test desktop -- --ignored --nocapture
```

The last test creates an isolated desktop and temporary fixtures. It measures time to a responsive window and to the complete filtered list, checks Open, cancel and fallback, then reports handles, graphics objects and peak working set. Set `PICKER_FILES`, `PICKER_RUNS` and `PICKER_FILTER` (text, images, programs, exe, video, registry, subtitles or media) to vary the workload.
