// name: Focus / DND toggle
// author: Resolutefemi
// description: Toggle Focus / Do Not Disturb status on the top bar with a hotkey or command
// permissions:

widget "Focus" 5.sec {
    if load("dnd", false) { "🌙 Focus" } else { "" }
}

command "Focus: Toggle Do Not Disturb" {
    let next = !load("dnd", false);
    save("dnd", next);
    say("Focus", if next { "Do Not Disturb enabled" } else { "Do Not Disturb disabled" });
}

hotkey "Win+Alt+F" {
    let next = !load("dnd", false);
    save("dnd", next);
}
