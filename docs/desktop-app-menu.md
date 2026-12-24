# Application commands in the desktop background menu

This optional menu applies only to the rust-explorer desktop, not folder windows or selected icons. It is empty by default. It does not use Windows Shell extensions.

Create a UTF-8 `.tsv` file in `%LOCALAPPDATA%\WinRust\desktop-menu.d`, one file per application group:

1. Group label.
2. Absolute drive-letter path to an `.exe`. Do not add surrounding quotes.
3. One line per action: its label, then a tab before each argument. Spaces stay part of the argument; quotes are literal. An action can have no arguments.

For example, with tabs separating the command label from its argument:

```text
Text tools
C:\Windows\System32\notepad.exe
Open Notepad
Open desktop notes	C:\Users\Example\Desktop\notes.txt
```

Remove the file to remove the group. Changes appear the next time the desktop menu opens. Only add commands you trust; they are launched as the desktop user and only when selected. Invalid files do not change the built-in menu. Keep the directory dedicated to menu files: WinRust scans at most 64 entries and displays up to 16 valid groups in filename order. Each file can contain up to 16 actions and 16 KiB, with labels up to 120 characters.

For an application that owns its entry only while running, append two tab-separated decimal numbers to the group label: the owning process ID and its window handle. WinRust checks that the window still belongs to that process both when showing the group and when the user selects its action. Write registrations via a temporary file and rename it into the menu directory so that the desktop never reads a partial group. Remove the file on exit; use a process-specific filename for temporary registrations.
