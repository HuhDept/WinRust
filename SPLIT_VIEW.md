# Split view in Rust Explorer (fork)

This fork adds a two-pane folder window, the feature requested in
[WinRust issue #2190](https://github.com/HuhDept/WinRust/issues/2190).
It is **not an official WinRust feature** and has not been merged upstream.
The tab bar is gone: the top row shows the folder path and the toolbar below gets
the whole width, with a two-pane toggle next to the view button. A window started
without a folder opens This PC.

## Что это

Каждое обычное окно папки (`rust-explorer.exe`) открывается с двумя панелями:

- левая панель — обычный Rust Explorer (история, навигация, список файлов),
  которой управляет само окно;
- правая панель — такой же Rust Explorer со своей историей, путём,
  выделением и операциями с файлами.

Вкладок нет: верхняя строка каждого окна показывает путь к папке, поэтому под ней
вся ширина остаётся строке инструментов. Обе панели открываются в одной исходной
папке. Дальше они независимы: можно перейти в разные каталоги и
копировать/перемещать файлы обычными `Ctrl+C` / `Ctrl+X` / `Ctrl+V`.
Буфер обмена, контекстное меню, перетаскивание и пути — стандартные для WinRust.

- **Кнопка «Две панели»** в правой части панели инструментов (рядом с кнопкой вида)
  включает и выключает вторую панель. В правой панели та же кнопка закрывает её.
- **F6** (когда фокус в списке файлов) переключает фокус между левой и правой панелью.
  Если правой панели нет, F6 открывает её заново в текущей папке левой панели.
- **Ctrl+W** закрывает окно (в правой панели — эту панель). Сочетаний вкладок
  (`Ctrl+T`, `Ctrl+Tab`, `Ctrl+Shift+T`) больше нет, а `Ctrl+W` теперь просто
  «Закрыть окно» в настройках сочетаний.
- **`--no-split`** запускает окно с одной панелью; кнопка «Две панели» или F6 всё
  равно может открыть вторую. Чтобы все окна запускались с одной панелью, создайте
  пустой файл `%APPDATA%\rust-explorer\no-split`; удалите его, чтобы вернуть две
  панели при запуске.
- **Путь по умолчанию — «Этот компьютер»**: так открывается окно без аргументов,
  в том числе по Win+E и из кнопки файлового менеджера.

## How it works

The second pane is a separate `rust-explorer` process embedded in the host as a
`WS_CHILD` window. That gives each pane its own thread-local `State`, listing epochs
and file-operation state without rewriting the single-pane implementation. The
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
target\release\rust-explorer.exe --new-window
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
- At narrow window widths the toolbar still becomes cramped; the command buttons
  disappear as their room runs out. Maximize the window for the full layout.
- F6 is a fixed file-list shortcut; it is not listed in WinRust's configurable
  shortcuts yet.
