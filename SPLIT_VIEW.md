# Split view in Rust Explorer (fork)

This fork adds a two-pane folder window, the feature requested in
[WinRust issue #2190](https://github.com/HuhDept/WinRust/issues/2190).
It is **not an official WinRust feature** and has not been merged upstream.

## Что это

Каждое обычное окно папки (`rust-explorer.exe`) открывается с двумя панелями:

- левая панель — обычный Rust Explorer (вкладки, история, навигация, список файлов),
  которой управляет само окно;
- правая панель — такой же Rust Explorer со своими вкладками, адресной строкой,
  историей, выделением и операциями с файлами.

Обе панели открываются в одной исходной папке. Дальше они независимы: можно перейти
в разные каталоги и копировать/перемещать файлы обычными `Ctrl+C` / `Ctrl+X` / `Ctrl+V`.
Буфер обмена, контекстное меню, перетаскивание и пути — стандартные для WinRust.

- **F6** (когда фокус в списке файлов) переключает фокус между левой и правой панелью.
  Если правой панели нет, F6 открывает её заново в текущей папке левой панели.
- **Ctrl+W** в правой панели на последней вкладке закрывает правую панель; окно
  возвращается к одной левой панели.
- **`--no-split`** запускает окно как обычный однопанельный Rust Explorer. Чтобы
  отключить две панели для всех окон, создайте пустой файл
  `%APPDATA%\rust-explorer\no-split`; удалите его, чтобы включить split view снова.

## How it works

The second pane is a separate `rust-explorer` process embedded in the host as a
`WS_CHILD` window. That gives each pane its own thread-local `State`, listing epochs,
tabs and file-operation state without rewriting the single-pane implementation. The
host adds a four-pixel gap and gives exactly half of its client area to each pane.
`pane::root_of` keeps window-targeted messages inside the pane instead of sending them
to the host's top-level window; F6 uses `AttachThreadInput` because the two panes live in
different GUI threads.

This is why the two panes are fully functional independently, but also why the window
uses one extra process while split view is open.

## Build and try

Needs Windows x64, Rust 1.88+ with the MSVC toolchain (the same prerequisites as
[README.md](README.md)).

```powershell
cd WinRust
cargo build --release -p rust-explorer
target\release\rust-explorer.exe --new-window C:\
```

`--new-window` is only needed when an installed Rust Explorer is already running; it
prevents this test copy from forwarding the folder to that window.

To replace an installed `rust-explorer.exe`, build the release binary and update the
installed plugin. Updating the plugin needs administrator rights and is a deliberate
system change:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\update-plugin.ps1 rust-explorer
```

The built-in WinRust updater can replace a fork's files with an official release later,
so disable the `WinRust-update` task if the fork must stay in place.

## Not done yet

- The split is fixed at 50/50; the divider is not draggable.
- The panes do not synchronize navigation (Total Commander does not synchronize by
  default either).
- Tabs can be moved between ordinary explorer windows, but dragging a tab from one
  embedded pane to the other is not wired up yet.
- The second pane brings its own tab bar and toolbars; at narrow window widths the
  toolbar becomes cramped. Maximize the window for the full layout; a more compact
  pane header would be a later UI change.
- F6 is a fixed file-list shortcut; it is not listed in WinRust's configurable
  shortcuts yet.
