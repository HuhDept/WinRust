# MSI Center and the desktop compatibility process

MSI Center 2.0.78.0 can stop before creating its main window when Windows Explorer
is absent. Its diagnostic log reports `wait for explorer.exe`; successful launches
continue after `explorer.exe has launched.` An already-open window can keep working
after WinRust takes over the desktop.

After `rust-explorer --desktop` has claimed its desktop instance and created the
desktop, it starts a small child named `explorer.exe`. This is WinRust's idle
compatibility helper, not Microsoft's Explorer. It creates no windows, shell
services, COM objects, desktop, or taskbar. It only waits on a pipe held by its
parent, without polling. Closing or terminating the desktop parent closes that
pipe and lets the helper exit. Folder windows, Recycle Bin mode, and unsuccessful
duplicate desktop launches do not start it.

The helper is compiled and embedded when rust-explorer is built. No separate
installer payload is needed. At runtime its verified bytes are cached under
`%LOCALAPPDATA%\WinRust\explorer-compat\<image-id>\explorer.exe`, away from the
Windows directory. Existing cache contents are checked before execution and held
read-only while in use. The private `--winrust-explorer-compat` argument keeps it
out of rs-shell's shell-Explorer cleanup. It never starts the real Windows shell.

If the helper cannot start, the desktop continues and writes a diagnostic to
`%LOCALAPPDATA%\WinRust\explorer-compat.log`. This is a process-presence workaround;
it does not supply Explorer APIs to applications that actually require them.

Regression tests use a different executable name so they do not release a real
MSI Center startup wait or alter the user's shell. Testing MSI Center itself still
requires a separately authorized live desktop session.
