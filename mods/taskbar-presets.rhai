// name: WinRust Taskbar Presets
// description: 55 native taskbar styles using the WinRust taskbar styling API.
// author: Swagi-REDACTED
// permissions: taskbar

// Choose a PRESET name below, save this file, and reopen WinRust Search (Alt+Space).
// Requires the expanded taskbar styling API from PR #1141.
const PRESET = "DockLike";

let presets = #{
    "TranslucentTaskbar": ["#171B23", "#474B52", "#3F424A", "#3E5065", "#99CAFF", "#F3F5F9", "#BABCC1", 4, "full", "solid", 0, 0, 44, 1, 0, "pill", false],
    "DockLike": ["#23252C", "#6C6E74", "#4D4F56", "#525D6E", "#B9D8FF", "#F3F5F9", "#BDBFC4", 6, "dock", "solid", 12, 3, 81, 1, 0, "dot", false],
    "SimplyTransparent": ["#151821", "#20232C", "#3D4048", "#4E5764", "#D3EAFF", "#F3F5F9", "#B9BCC1", 4, "clear", "solid", 0, 0, 0, 0, 0, "pill", false],
    "Squircle": ["#222222", "#5A5B5C", "#484849", "#676767", "#EDEDED", "#F3F5F9", "#BDBEC1", 5, "tiles", "solid", 0, 0, 82, 1, 1, "pill", true],
    "Squircle (Weather on the Right)": ["#202020", "#727375", "#4B4B4C", "#666666", "#EDEDED", "#F3F5F9", "#BCBEC1", 5, "split", "solid", 9, 3, 80, 1, 1, "pill", true],
    "Matter": ["#26282D", "#4F5156", "#4B4D52", "#4E5F74", "#9CCAFF", "#F3F5F9", "#BEC0C4", 11, "tiles", "solid", 0, 0, 78, 0, 1, "pill", true],
    "WinXP": ["#2356A2", "#5179B5", "#4873B2", "#49878C", "#8BDB66", "#F3F5F9", "#BDCCE2", 2, "full", "gradient", 0, 0, 100, 1, 1, "line", true],
    "WinXP (Zune)": ["#25262A", "#525458", "#4A4B4F", "#754D20", "#FF910E", "#F3F5F9", "#BDBFC3", 2, "full", "gradient", 0, 0, 100, 1, 1, "line", true],
    "Bubbles": ["#222328", "#414247", "#48494E", "#656670", "#DEDFF2", "#F3F5F9", "#BDBEC3", 24, "full", "solid", 0, 0, 88, 0, 1, "dot", true],
    "RosePine": ["#191724", "#454352", "#3D3B49", "#584851", "#EBBCBA", "#E0DEF4", "#ACAABE", 3, "full", "solid", 0, 0, 100, 1, 0, "pill", false],
    "WinVista": ["#182731", "#48545D", "#3F4C55", "#436C60", "#8EE2B2", "#F3F5F9", "#BABFC5", 2, "full", "gradient", 0, 0, 89, 1, 1, "line", true],
    "CleanSlate": ["#203955", "#5D7085", "#465B73", "#43678F", "#84BCFA", "#F3F5F9", "#BCC4CE", 24, "full", "glass", 0, 0, 67, 1, 1, "dot", true],
    "Lucent (Accented Bar)": ["#121716", "#535758", "#3A3F3F", "#2A503A", "#5CC684", "#F3F5F9", "#B8BBBE", 2, "full", "glass", 0, 0, 65, 1, 0, "line", false],
    "Lucent (Light Bar)": ["#232428", "#5F6165", "#484A4E", "#656568", "#EBEBEB", "#F3F5F9", "#BDBFC3", 2, "full", "glass", 0, 0, 65, 1, 0, "line", false],
    "SunValley": ["#292C34", "#55585F", "#4D5057", "#4A5E77", "#89C0FA", "#F3F5F9", "#BEC1C6", 4, "full", "solid", 0, 0, 92, 1, 1, "pill", true],
    "SunValley (Legacy)": ["#32343F", "#4F515B", "#555760", "#5F6D86", "#ABCFFF", "#F3F5F9", "#C1C3C9", 2, "full", "solid", 0, 0, 96, 0, 1, "line", true],
    "BottomDensy": ["#232322", "#747576", "#4C4C4C", "#6B6966", "#FEF9F0", "#F3F5F9", "#BDBEC1", 4, "split", "solid", 5, 2, 85, 1, 0, "line", false],
    "BottomDensy (NoInd)": ["#232322", "#747576", "#4C4C4C", "#6E6C68", "#FEF9F0", "#F3F5F9", "#BDBEC1", 4, "split", "solid", 5, 2, 85, 1, 0, "none", false],
    "TaskbarXII": ["#323742", "#8B8E96", "#595E67", "#51637B", "#9AC9FF", "#F3F5F9", "#C1C4C9", 4, "split", "glass", 7, 3, 58, 1, 0, "pill", false],
    "xdark": ["#13141A", "#585A5F", "#414247", "#40425E", "#A2A8F2", "#F3F5F9", "#B9BABF", 7, "inset", "solid", 13, 3, 94, 1, 0, "dot", false],
    "Windows7": ["#264A64", "#537085", "#4B697F", "#518299", "#9CE1F4", "#F3F5F9", "#BEC9D2", 3, "full", "gradient", 0, 0, 69, 1, 1, "line", true],
    "Aeris": ["#1E2835", "#5C636E", "#444D58", "#546172", "#D2E5FF", "#F3F5F9", "#BCC0C6", 5, "full", "glass", 0, 0, 55, 1, 0, "pill", false],
    "Plasma": ["#22262B", "#505458", "#484B50", "#325B73", "#4EB7EF", "#F3F5F9", "#BDBFC3", 0, "full", "solid", 0, 0, 89, 1, 1, "line", true],
    "WindowGlass": ["#2D3544", "#808690", "#555C69", "#636E7F", "#DAEAFF", "#F3F5F9", "#C0C3CA", 6, "dock", "glass", 12, 3, 57, 1, 0, "dot", false],
    "WindowGlass (Split)": ["#2D3544", "#888D97", "#555C69", "#636E7F", "#DAEAFF", "#F3F5F9", "#C0C3CA", 6, "split", "glass", 12, 3, 57, 1, 0, "dot", false],
    "WindowGlass (Full-Length)": ["#2D3544", "#787E89", "#555C69", "#636E7F", "#DAEAFF", "#F3F5F9", "#C0C3CA", 6, "inset", "glass", 12, 3, 57, 1, 0, "dot", false],
    "Surface": ["#303238", "#74767C", "#585A5F", "#57606E", "#ACC5E5", "#F3F5F9", "#C0C2C7", 9, "dock", "solid", 18, 3, 77, 1, 0, "dot", false],
    "Oversimplified & Accentuated": ["#253444", "#44515F", "#4A5765", "#426589", "#74B9FF", "#F3F5F9", "#BDC3CA", 1, "full", "solid", 0, 0, 91, 0, 1, "line", true],
    "Luminosity (Dock)": ["#2C354A", "#808694", "#555C6E", "#60708A", "#BFDBFF", "#F3F5F9", "#BFC3CC", 7, "dock", "glass", 14, 3, 69, 1, 1, "dot", true],
    "Luminosity (Classic)": ["#2C354A", "#666D7D", "#50586A", "#5E6D88", "#BFDBFF", "#F3F5F9", "#BFC3CC", 6, "full", "glass", 0, 0, 75, 1, 1, "pill", true],
    "Luminosity (Compact)": ["#2C354A", "#888D9A", "#585F70", "#60708A", "#BFDBFF", "#F3F5F9", "#BFC3CC", 5, "split", "glass", 11, 5, 69, 1, 1, "dot", true],
    "LayerMicaUI": ["#2E3441", "#6B707A", "#555A65", "#576680", "#A8C7FA", "#F3F5F9", "#C0C3C9", 6, "inset", "solid", 9, 2, 93, 1, 1, "pill", true],
    "Fluid": ["#252C36", "#737880", "#4D535C", "#516170", "#B8DCF9", "#F3F5F9", "#BDC1C6", 11, "inset", "glass", 11, 2, 69, 1, 0, "pill", false],
    "TintedGlass": ["#263344", "#616B78", "#4B5665", "#4B607C", "#A2CAFF", "#F3F5F9", "#BEC3CA", 5, "full", "glass", 0, 0, 64, 1, 0, "pill", false],
    "TaskbarToStatusbar": ["#191B22", "#3A3C42", "#404249", "#494E59", "#A6B0C2", "#F3F5F9", "#BABCC1", 2, "full", "solid", 0, 0, 78, 0, 0, "none", false],
    "UltraWideFriendly": ["#22252C", "#65686E", "#4B4E54", "#4D5668", "#B1C9F3", "#F3F5F9", "#BDBFC4", 4, "split", "solid", 8, 2, 85, 0, 0, "pill", false],
    "LiquidGlass": ["#354356", "#858E9A", "#5A6676", "#69788B", "#DCECFF", "#F3F5F9", "#C2C7CF", 24, "dock", "glass", 32, 2, 48, 1, 0, "dot", false],
    "LiquidGlass (Legacy)": ["#313A48", "#828992", "#59606C", "#637080", "#D1E5FA", "#F3F5F9", "#C1C4CB", 8, "dock", "glass", 16, 3, 61, 1, 0, "dot", false],
    "LiquidGlass (Legacy - Alternate)": ["#313A48", "#8A9099", "#59606C", "#637080", "#D1E5FA", "#F3F5F9", "#C1C4CB", 9, "split", "glass", 19, 3, 63, 1, 0, "dot", false],
    "Borderless": ["#262831", "#575961", "#4E5058", "#535B77", "#AABCFF", "#F3F5F9", "#BEC0C5", 3, "inset", "solid", 0, 2, 83, 0, 0, "none", false],
    "Command Center": ["#252935", "#757981", "#4F535D", "#476069", "#88CACD", "#F3F5F9", "#BDC0C6", 6, "split", "solid", 10, 3, 90, 1, 1, "pill", true],
    "FluentGlass": ["#303A48", "#7A818B", "#565F6B", "#58697F", "#B5D8FF", "#F3F5F9", "#C0C4CB", 7, "inset", "glass", 12, 2, 66, 1, 0, "pill", false],
    "OS26 Liquid Glass (Clear MacDock)": ["#40516A", "#8B96A6", "#637186", "#738499", "#E3F2FF", "#F3F5F9", "#C4CAD4", 11, "dock", "glass", 27, 2, 44, 1, 0, "dot", false],
    "OS26 Liquid Glass (Clear MacDock Compact)": ["#40516A", "#8B96A6", "#677589", "#738499", "#E3F2FF", "#F3F5F9", "#C4CAD4", 10, "dock", "glass", 27, 5, 44, 1, 0, "dot", false],
    "OS26 Liquid Glass (Clear Taskbar)": ["#40516A", "#848FA0", "#637186", "#738499", "#E3F2FF", "#F3F5F9", "#C4CAD4", 11, "full", "liquid_glass", 21, 0, 44, 1, 0, "dot", false],
    "OS26 Liquid Glass (Dark MacDock)": ["#1B2434", "#767C87", "#454D5B", "#505E72", "#C4DCFA", "#F3F5F9", "#BBBFC6", 11, "dock", "glass", 27, 2, 76, 1, 0, "dot", false],
    "OS26 Liquid Glass (Dark MacDock Compact)": ["#1B2434", "#767C87", "#4B525F", "#505E72", "#C4DCFA", "#F3F5F9", "#BBBFC6", 10, "dock", "glass", 27, 5, 76, 1, 0, "dot", false],
    "OS26 Liquid Glass (Dark Taskbar)": ["#1B2434", "#6D737F", "#454D5B", "#505E72", "#C4DCFA", "#F3F5F9", "#BBBFC6", 11, "inset", "glass", 21, 2, 76, 1, 0, "dot", false],
    "FrostyGlass": ["#3B4859", "#88919C", "#626D7B", "#6B7A8B", "#D5E6F8", "#F3F5F9", "#C3C8CF", 9, "dock", "glass", 16, 4, 72, 1, 0, "dot", false],
    "FrostedAcrylic": ["#28313C", "#858B93", "#515963", "#505F75", "#ADCAFA", "#F3F5F9", "#BEC2C8", 6, "split", "glass", 11, 3, 83, 1, 0, "pill", false],
    "Pills": ["#252933", "#757980", "#4F535B", "#5E687B", "#C7DBFF", "#F3F5F9", "#BDC0C6", 24, "split", "solid", 32, 3, 84, 1, 1, "dot", true],
    "Blob": ["#242335", "#5E5E6C", "#50505F", "#5E537A", "#D0B0FF", "#F3F5F9", "#BDBEC6", 24, "dock", "solid", 32, 4, 95, 0, 1, "pill", true],
    "Minecraft Hotbar": ["#302E29", "#7C7C7A", "#5B5A57", "#676C4E", "#C1D08B", "#F3F5F9", "#C0C1C3", 0, "split", "solid", 0, 5, 87, 1, 1, "none", true],
    "One UI 8.5 (Dock)": ["#292D38", "#70737C", "#52565F", "#556375", "#B5DAFA", "#F3F5F9", "#BEC1C7", 24, "dock", "solid", 32, 3, 90, 1, 0, "dot", false],
    "One UI 8.5 (Taskbar)": ["#292D38", "#686B74", "#51545E", "#556375", "#B5DAFA", "#F3F5F9", "#BEC1C7", 11, "inset", "solid", 18, 2, 90, 1, 0, "dot", false],
};

let style = presets[PRESET];
if style == () { throw "Unknown taskbar preset: " + PRESET; }

let options = #{
    background: style[0], border: style[1], hover: style[2], active: style[3],
    accent: style[4], text: style[5], muted: style[6], button_radius: style[7],
    layout: style[8], material: style[9], bar_radius: style[10], bar_inset: style[11],
    bar_opacity: style[12], border_width: style[13], button_inset: style[14],
    indicator: style[15],
    indicator_active: style[4], indicator_inactive: style[6]
};

if style[16] {
    options.button_background = style[0];
    options.button_border = style[1];
}
taskbar_style(options);
