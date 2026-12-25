# WinRust 个人版本更新记录

本文件记录本机这版 WinRust（fork `June6699/WinRust`）相对上游的更新、修改和修复。

- 上游仓库：https://github.com/HuhDept/WinRust
- Fork 仓库：https://github.com/June6699/WinRust
- 分支：`fix/desktop-shell-fixes`
- 上游基线：`f18cba51`（2026-12-25 重新 fetch 后 rebase；开始修改时的基线为 `8f0d4184`，期间上游新增 286 个提交）
- 提交总数：本分支共 20 个提交（18 个功能/修复提交 + 2 个文档提交）
- Pull Request：https://github.com/HuhDept/WinRust/pull/2566
- Release：https://github.com/June6699/WinRust/releases/tag/v0.8.9-june.1
- 冲突处理：rebase 到 `f18cba51` 时，`ui/list_draw.rs` 保留上游新增的 `USAGE_W` 与完整 `card_bg`，同时保留本分支的 `draw_link_arrows`；`fullscreen/detect.rs` 保留上游新增的 `is_capture_overlay` 判断并叠加 QQ 截图放宽条件；`state.rs` 中本分支的 `MENU_SHORTCUT_DESKTOP` 从 `0x9020` 改为 `0x9038`，避开上游新增的 `MENU_LABEL`（`0x9020`）。其余提交自动合并。

## 功能与修复

### 1. 桌面和文件夹快捷方式箭头（`113457ca`、`a7ae2fb8`）

- 桌面 `.lnk`、`.url` 图标左下角补回快捷方式箭头；拖拽残影同样叠加箭头。
- 资源管理器窗口的详情、缩略图、分组视图也绘制快捷方式箭头。
- 箭头图标取自 `imageres.dll` 的 `RT_GROUP_ICON 163`，按目标像素尺寸缩放缓存。
- 涉及文件：`plugins/rust-explorer/src/desk_arrow.rs`、`desk_icons.rs`、`desk_alpha/mod.rs`、`desk_alpha/render.rs`、`desk/drag.rs`、`desk/mod.rs`、`main.rs`、`ui/list_draw.rs`、`ui/groups.rs`。

### 2. 桌面图标布局备份与保护（`38a98415`）

- 更新或首次填充布局时优先恢复 `desktop-icons.backup.txt`，避免把手动分布的不连续布局重排。
- live 布局合法时同步写入备份；用户主动重排时同时删除 live 和 backup。
- 涉及文件：`plugins/rust-explorer/src/layouts/store.rs`、`plugins/rust-explorer/src/layouts/mod.rs`。
- 本机实测：多轮重启桌面与部署后，`desktop-icons.txt` 与 `desktop-icons.backup.txt` 的 SHA256 均为 `094976FEFFFAE4597EE39305FD2B5C07D329E809E714BB2ABD9DF48A70EA7739`，未发生变化。

### 3. 桌面重命名编辑框（`495af2ab`、`dda332d0`、`bb4f25cf`、`ff4b97c7`）

- 复用桌面标签现有的 GDI 字体测量与 `wrap_label` / `wrap_lines_ranges` 换行结果，编辑框宽度取图标标签的实际换行宽度，长文件名按标签规则多行完整显示，不再拉成一条横框。
- 文字、选区和光标使用同一套 GDI 测量并居中；530 ms 闪烁定时器（`WM_TIMER`，`BLINK_TIMER_ID = 0x0D57`）让光标持续闪烁。
- 打开重命名后按显示名的最后一个 `.` 选主文件名：`a.R` 选 `a`，`a.b.c.R` 选 `a.b.c`，无后缀或文件夹全选；选区通过 `WM_LABEL_FULL` 投递消息在列表填充编辑框后设置。
- 光标坐标取 `edit_span` 返回区间的终点 `( _, pref)`，左右方向键和上下方向键可以正常移动；修复前误取起点导致光标总在当前行行首，左右键看起来无效。
- 涉及文件：`plugins/rust-explorer/src/desk_alpha/font.rs`、`label.rs`、`rename.rs`、`render.rs`、`input.rs`、`mod.rs`、`plugins/rust-explorer/src/edits.rs`、`handlers/notify.rs`。

### 4. 桌面右键“发送到桌面快捷方式”（`025100c3`）

- 补回桌面和文件夹右键“发送到→桌面快捷方式”：通过 `MENU_SHORTCUT_DESKTOP` 在用户桌面目录直接调用 `make_shortcuts` 创建 `.lnk`，桌面 watcher 自动刷新，不再需要原地创建后手动移动。
- 命令 ID 使用 `0x9038`，与上游的 `MENU_LABEL`（`0x9020`）分开，避免触发重命名标签。
- 涉及文件：`plugins/rust-explorer/src/state.rs`、`actions/paste.rs`、`menus/mod.rs`。

### 5. rust-settings 右键菜单页处理器名可读化（`14b88987`）

- 右键菜单管理页不再只显示英文 CLSID/键名；增加 `canonical_clsid`、`expand_env`、`handler_dll`、`dll_label`（读取 `FileDescription` / `ProductName`，忽略系统 DLL）以及 `display_name` 缓存。
- 涉及文件：`plugins/rust-settings/src/menu.rs`。

### 6. 微信 4 公众号/小程序窗口进入任务栏和 Alt+Tab（`c7aed86c`、`81f05a9d`）

- 公众号/小程序窗口由 `WeChatAppEx.exe` 托管，类名 `Chrome_WidgetWin_0`，窗口标题经常为空（标签由页面自绘）。
- 不再把 `Chrome_WidgetWin_0` 直接当作 helper 过滤；改为依靠 `app_style` / 窗口框架规则过滤真正的 Chromium 消息窗和 tool 窗口，空标题的公众号窗口可以进入任务栏、Alt+Tab 和任务视图。
- 涉及文件：`plugins/topbar/src/apps/winfilter.rs`。

### 7. QQ 截图时任务栏保持不隐藏（`4cdb5fa9`、`2db83fc8`）

- 上游已有 `is_capture_overlay(exs)` 判断；在它之外增加 `qq_shot` 条件：`qq.exe` 的全屏置顶非任务栏窗口，满足 toolwindow / layered / owner / `WS_EX_NOREDIRECTIONBITMAP` / 无标题栏任一条件。
- 覆盖截图启动、选区调整、放大镜等临时层以及取消（Esc 或点击窗口外）全过程，任务栏不再反复消失和重新出现。
- 涉及文件：`plugins/topbar/src/fullscreen/detect.rs`。

### 8. 桌面完整右键菜单的属性修复（`a285f8d3`）

- 开启完整 Windows 右键菜单后，桌面项目右键点属性会报“此项目的属性未知”；现在桌面项目（以及回收站）的 `properties` verb 统一转给 `MENU_PROPERTIES`，走 `properties()` / `properties_many()` 的 `ShellExecuteEx` 路径，与 Alt+Enter 一致。
- 涉及文件：`plugins/rust-explorer/src/sh/menu.rs`。

### 9. Win 键状态残留自愈（`bce1a30b`）

- 修复按一次 Win+D 后后续输入被当作 Win 快捷键（`i` 打开设置、`e` 打开资源管理器、方向键变成 Win+方向键）的问题。
- 非 Win 键按下且 Windows 两个 Win 键都处于松开状态（`GetAsyncKeyState` 为 0）时，在进入快捷键匹配前清空内部的 `WIN_DOWN`、`WIN_ALONE`、`WIN_HELD`。
- 涉及文件：`plugins/topbar/src/run/hook.rs`。

### 10. 快速设置蓝牙卡片显示已连接设备（`5f876cee`）

- Wi-Fi 卡片副标题会显示当前 SSID，蓝牙卡片原先只显示“开/关”。现在打开快速设置时同时触发 `BT_READ`，把结果写入 `BT_ON` / `BT_DEVS`；蓝牙开启且存在已连接设备时，副标题显示设备名（多个设备用 `, ` 连接），否则仍显示“开/关”。
- 涉及文件：`plugins/topbar/src/fly/pos.rs`、`fly/sync.rs`、`fly/draw.rs`。

### 11. 开始菜单取消固定同名应用无反应（`f9001abc`）

- 本机 `%APPDATA%\topbar-start.txt` 同时固定了两个 SimpleLive 快捷方式：`C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Simple Live.lnk`（指向 `C:\softwares\SimpleLive_xuanxuan\simple_live_app.exe`）和 `C:\Users\June\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\simple_live.lnk`（指向 `C:\softwares\SimpleLive\simple_live_app.exe`）。
- 开始菜单应用目录按名称去重后两张固定磁贴显示成同一个 Simple Live；右键“从开始菜单移除”原先只按精确路径删除被点击的那一项，另一项仍留在原位置，所以看起来没有任何反应，菜单也继续显示“从开始菜单移除”。
- 现在 `same_start_app` 通过解析快捷方式目标、比较可执行文件名和归一化应用名判断是否为同一应用：取消固定时删除所有匹配项，固定时不重复添加同一应用的别名，任务栏右键菜单的“从开始菜单移除/添加到开始菜单”标签也按同一规则判断。
- 涉及文件：`plugins/topbar/src/fly/start/pins_io.rs`、`plugins/topbar/src/start_pins/mod.rs`；新增单元测试 `duplicate_shortcut_names_collapse_to_one_app` 通过。

### 12. 多显示器副屏任务栏与固定图标顺序（`acfbf898`）

- 副屏任务栏总开关是 rust-settings 的“多显示器 > 每个显示器显示任务栏”，对应标记 `%APPDATA%\topbar-primary-only.txt`：文件存在表示关闭，删除后 `second::enabled()` 才会创建副屏任务栏。“每个任务栏仅显示本显示器窗口”（`%APPDATA%\topbar-own-monitor.txt`）只决定任务栏显示哪些窗口，不会单独启用副屏任务栏。
- 修复开启“每个任务栏仅显示本显示器窗口”后，固定在任务栏的应用（例如 Edge）在主屏打开后把窗口移到副屏，副屏任务栏的运行按钮跑到 WeChat 等图标后面、没有占用其固定槽位的问题。
- 根因：`buttons/build.rs` 的 `by_monitor` 会把副屏上的运行窗口拆成新的按钮并追加到 `BTNS` 末尾；`second/layout.rs` 的 `pick` 先输出所有未运行的固定图标，再输出本显示器的条目，导致运行中的固定应用失去原固定顺序。
- 现在 `pick` 按主屏固定项的原有顺序逐槽处理：当前显示器存在同 `pin` 的运行条目时，用它占该固定槽位；否则用主屏固定项作为未运行图标；最后追加本显示器的未固定按钮。`mon_id` 失败返回 0 时保持旧逻辑。
- 涉及文件：`plugins/topbar/src/second/layout.rs`、`plugins/topbar/src/second/second_tests.rs`。
- 验证：`scripts/check.ps1 -p topbar` 通过；`second::second_tests` 19 项通过，覆盖 `pinned_apps_keep_their_slot_on_each_bar` 与 `without_pins_only_the_idle_ones_go`。

## 验证与本机状态

- 已验证：`scripts/check.ps1 -p topbar` 通过；`cargo check -p rust-explorer -p topbar -p rust-settings` 通过；`cargo test -p topbar duplicate_shortcut_names_collapse_to_one_app` 与 `cargo test -p topbar second::second_tests`（19 项）通过。
- 本机 `C:\Program Files\rust-explorer\rust-explorer.exe`（SHA256 `e72896f3a08a1bc5c409530e8fd4c77c8db7712d899457bdcab7f653b92c573d`）、`C:\Program Files\topbar\topbar.exe`（SHA256 `8c46b5329b076dbd6a276e7f8561e111372dda94081fd2e9f72fbb39a645a57e`）、`C:\Program Files\rust-settings\rust-settings.exe`（SHA256 `dcb59d8721fff87d1c22e3d6be982f27b72b1e2f9b4880dbb3a2d8de1ff37bd6`）均已替换为本分支对应构建，`topbar.exe` 包含副屏固定图标顺序修复。
- 本机双显示器状态：两个显示器均显示任务栏（`%APPDATA%\topbar-primary-only.txt` 已删除）；`%APPDATA%\topbar-own-monitor.txt` 内容为 `1`，每个任务栏只显示本显示器的窗口；副屏工作区已预留 48 px。
- 重启方式：关闭全部 rust-explorer 窗口和 topbar，由 rs-shell 重新拉起桌面与 topbar，避免旧文件夹窗口残留成白窗。
- 桌面布局文件 live/backup 哈希：`094976FEFFFAE4597EE39305FD2B5C07D329E809E714BB2ABD9DF48A70EA7739`。

## 已知限制与待办

- 桌面重命名框、桌面完整菜单属性、Win 状态自愈和多显示器固定图标顺序均通过代码检查与针对性单元测试，没有向桌面发送模拟按键或自动化拖动窗口做 UI 验证。
- 火绒右键管理启动慢尚未定位到具体原因，未修改注册表或右键 COM 扩展。
- 官方更新器可能覆盖 `Program Files` 下的本地二进制，更新前需要重新部署。