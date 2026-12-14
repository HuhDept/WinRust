// name: Agent status
// author: Tejas-MD
// description: shows what Claude Code is doing (thinking, a tool, idle) as a pill on the bar; needs the topbar-agent-status Claude mod

// The Claude half (install it in Claude Code): https://github.com/Tejas-MD/topbar-agent-status
// It writes `status = ...` into this mod's settings file
// (%APPDATA%\WinRust\mods\settings\agent-status.ini); setting() reads it fresh every time.
// The first run creates that file, empty, which hides the pill.
widget "Agent" 2.sec { setting("status", "") }
