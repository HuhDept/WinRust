// name: ChatGPT Usage
// author: Reuz0201
// description: Remaining ChatGPT/Codex usage from the official local Codex app-server bridge.
// No permissions required. Local bridge updates the settings file.

widget "ChatGPT Usage" 5.sec {
    let expires = setting("until", "");
    if expires == "" || now() >= expires { return "GPT: --" }
    let five = setting("five", -1);
    let week = setting("week", -1);
    let parts = ["GPT"];
    if five >= 0 && five <= 100 {
        parts.push(#{ ring: five });
        parts.push(`5h ${five}%`);
    }
    if week >= 0 && week <= 100 {
        parts.push(#{ ring: week });
        parts.push(`7d ${week}%`);
    }
    if parts.len() == 1 { return "GPT: --" }
    #{ draw: parts }
}
command "ChatGPT usage details" {
    let expires = setting("until", "");
    if expires == "" || now() >= expires {
        say("ChatGPT / Codex", "Usage unavailable. Check your local Codex sign-in and the usage bridge.");
    } else {
        let f = setting("five", -1);
        let w = setting("week", -1);
        let text = "Remaining allowance";
        let fr = setting("five_reset", "Unknown");
        let wr = setting("week_reset", "Unknown");
        let updated = setting("updated", "");
        if f >= 0 { text += `\n5h: ${f}% (reset ${fr})`; }
        if w >= 0 { text += `\n7d: ${w}% (reset ${wr})`; }
        text += `\nUpdated: ${updated}`;
        say("ChatGPT / Codex", text);
    }
}
