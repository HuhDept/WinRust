// name: Clean Link
// author: jamesismos
// description: Remove tracking parameters from copied URLs.
// permissions: clipboard
//
// Privacy-first URL cleaner.
// No network access, telemetry or external dependencies.
// Only modifies the clipboard when explicitly requested.

fn clean_url(url) {
    let url = url.trim();

    if !url.starts_with("https://") &&
       !url.starts_with("http://") {
        return url;
    }

    let fragment_parts = url.split("#", 2);
    let base = fragment_parts[0];
    let fragment = "";

    if fragment_parts.len() > 1 {
        fragment = "#" + fragment_parts[1];
    }

    let parts = base.split("?", 2);

    if parts.len() < 2 {
        return url;
    }

    let tracking = [
        "fbclid",
        "gclid",
        "dclid",
        "msclkid",
        "ttclid",
        "twclid",
        "igshid",
        "mc_cid",
        "mc_eid",
        "_ga",
        "_gl",
        "gbraid",
        "wbraid",
        "yclid",
        "srsltid"
    ];

    let kept = [];

    for param in parts[1].split("&") {
        let key = param.split("=")[0].to_lower();

        if !key.starts_with("utm_") &&
           !tracking.contains(key) {
            kept.push(param);
        }
    }

    if kept.len() == 0 {
        return parts[0] + fragment;
    }

    parts[0] + "?" + kept.join("&") + fragment
}

fn clean_clipboard() {
    let original = paste();
    let cleaned = clean_url(original);

    if cleaned != original {
        copy(cleaned);
        say("Clean link copied!");
    } else {
        say("No tracking parameters found.");
    }
}

command "Clean Link" {
    clean_clipboard();
}

command "Clean Link: About" {
    say("Remove URL tracking parameters locally.");
}

hotkey "Win+Shift+L" {
    clean_clipboard();
}
