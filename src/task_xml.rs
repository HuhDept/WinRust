//! Pure XML parsing and verification helpers for Task Scheduler definitions.
use std::path::Path;

pub(crate) fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub(crate) fn unesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let Some(end) = rest.find(';') else {
            out.push('&');
            continue;
        };
        let ent = &rest[..end];
        let decoded = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(ch) => { out.push(ch); rest = &rest[end + 1..]; }
            None => out.push('&'),
        }
    }
    out.push_str(rest);
    out
}

fn local_name(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

fn find_tag_end(xml: &str, from: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (off, b) in xml.as_bytes()[from..].iter().enumerate() {
        match (quote, *b) {
            (Some(q), c) if c == q => quote = None,
            (None, b'"' | b'\'') => quote = Some(*b),
            (None, b'>') => return Some(from + off),
            _ => {}
        }
    }
    None
}

/// Extracts direct child elements `(local_name, body)` from an XML snippet, skipping declarations, comments, CDATA, and attributes.
fn child_tags(xml: &str) -> Vec<(&str, &str)> {
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let mut out = Vec::new();
    let mut i = 0;
    let bytes = xml.as_bytes();
    while i < bytes.len() {
        let Some(rel) = xml[i..].find('<') else { break };
        let start = i + rel;
        if xml[start..].starts_with("<!--") {
            let Some(end) = xml[start + 4..].find("-->") else { break };
            i = start + 4 + end + 3;
            continue;
        }
        if xml[start..].starts_with("<![CDATA[") {
            let Some(end) = xml[start + 9..].find("]]>") else { break };
            i = start + 9 + end + 3;
            continue;
        }
        if xml[start..].starts_with("<?") {
            let Some(end) = xml[start + 2..].find("?>") else { break };
            i = start + 2 + end + 2;
            continue;
        }
        if xml[start..].starts_with("</") {
            break;
        }
        let Some(open_end) = find_tag_end(xml, start + 1) else { break };
        let header = xml[start + 1..open_end].trim();
        let self_closing = header.ends_with('/');
        let header = header.trim_end_matches('/').trim_end();
        let name = local_name(header.split(|c: char| c.is_ascii_whitespace()).next().unwrap_or(""));
        if name.is_empty() {
            break;
        }
        if self_closing {
            out.push((name, ""));
            i = open_end + 1;
            continue;
        }
        let body_start = open_end + 1;
        let mut depth = 1usize;
        let mut pos = body_start;
        let mut body_end = None;
        while pos < bytes.len() {
            let Some(r) = xml[pos..].find('<') else { break };
            let tag_at = pos + r;
            if xml[tag_at..].starts_with("<!--") {
                let Some(e) = xml[tag_at + 4..].find("-->") else { break };
                pos = tag_at + 4 + e + 3;
                continue;
            }
            if xml[tag_at..].starts_with("<![CDATA[") {
                let Some(e) = xml[tag_at + 9..].find("]]>") else { break };
                pos = tag_at + 9 + e + 3;
                continue;
            }
            if xml[tag_at..].starts_with("<?") {
                let Some(e) = xml[tag_at + 2..].find("?>") else { break };
                pos = tag_at + 2 + e + 2;
                continue;
            }
            let Some(gt) = find_tag_end(xml, tag_at + 1) else { break };
            let inner = xml[tag_at + 1..gt].trim();
            if let Some(close) = inner.strip_prefix('/') {
                if local_name(close.trim()) == name {
                    depth -= 1;
                    if depth == 0 {
                        body_end = Some((tag_at, gt + 1));
                        break;
                    }
                }
            } else if !inner.starts_with('?') && !inner.ends_with('/') {
                let cname = local_name(inner.split(|c: char| c.is_ascii_whitespace()).next().unwrap_or(""));
                if cname == name {
                    depth += 1;
                }
            }
            pos = gt + 1;
        }
        let Some((end_at, next)) = body_end else { break };
        out.push((name, &xml[body_start..end_at]));
        i = next;
    }
    out
}

fn child_text(tags: &[(&str, &str)], name: &str) -> Option<String> {
    tags.iter().find(|(n, _)| *n == name).map(|(_, body)| unesc(body.trim()))
}

/// Checks whether the task XML contains a `<Task><Actions><Exec><Command>` element whose unquoted,
/// entity-decoded executable path matches `exe` (case-insensitively), ignoring comments and non-`<Exec>` tags.
pub fn exec_command_matches(xml: &str, exe: &Path) -> bool {
    let want_exe = exe.to_string_lossy();
    if want_exe.is_empty() {
        return false;
    }
    let root_tags = child_tags(xml);
    let Some((_, task_body)) = root_tags.iter().find(|(n, _)| *n == "Task") else { return false };
    let task_tags = child_tags(task_body);
    let Some((_, actions_body)) = task_tags.iter().find(|(n, _)| *n == "Actions") else { return false };
    child_tags(actions_body)
        .into_iter()
        .filter(|(n, _)| *n == "Exec")
        .any(|(_, exec_body)| {
            let exec_tags = child_tags(exec_body);
            child_text(&exec_tags, "Command").is_some_and(|cmd| {
                let unquoted = cmd.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(&cmd);
                unquoted.eq_ignore_ascii_case(&want_exe)
            })
        })
}

/// Validates that a registered logon task matches the intended executable, arguments, enabled state,
/// least-privilege interactive principal, user account, and logon trigger.
/// Windows Task Scheduler may serialize `<LogonTrigger><UserId>` as `DOMAIN\user` and omit default
/// `<Enabled>true</Enabled>` and `<RunLevel>LeastPrivilege</RunLevel>` tags on export.
pub fn verify_logon_task_xml_with(
    xml: &str,
    enabled: bool,
    exe: &Path,
    args: &str,
    user_sid: &str,
    mut matches_account: impl FnMut(&str, &str) -> bool,
) -> bool {
    if !enabled {
        return false;
    }
    let root_tags = child_tags(xml);
    let Some((_, task_body)) = root_tags.iter().find(|(n, _)| *n == "Task") else { return false };
    let task_tags = child_tags(task_body);
    if let Some((_, settings_body)) = task_tags.iter().find(|(n, _)| *n == "Settings") {
        let settings = child_tags(settings_body);
        if child_text(&settings, "Enabled").is_some_and(|v| v.eq_ignore_ascii_case("false")) {
            return false;
        }
    }
    let Some((_, principals_body)) = task_tags.iter().find(|(n, _)| *n == "Principals") else { return false };
    let principals: Vec<_> = child_tags(principals_body).into_iter().filter(|(n, _)| *n == "Principal").collect();
    if principals.len() != 1 {
        return false;
    }
    let p_tags = child_tags(principals[0].1);
    let principal_ok = child_text(&p_tags, "UserId").is_some_and(|u| matches_account(&u, user_sid))
        && child_text(&p_tags, "LogonType").is_some_and(|t| t.eq_ignore_ascii_case("InteractiveToken"))
        && child_text(&p_tags, "RunLevel").is_none_or(|r| r.eq_ignore_ascii_case("LeastPrivilege"));
    if !principal_ok {
        return false;
    }
    let Some((_, triggers_body)) = task_tags.iter().find(|(n, _)| *n == "Triggers") else { return false };
    let trigger_ok = child_tags(triggers_body).into_iter().filter(|(n, _)| *n == "LogonTrigger").any(|(_, body)| {
        let t_tags = child_tags(body);
        !child_text(&t_tags, "Enabled").is_some_and(|v| v.eq_ignore_ascii_case("false"))
            && child_text(&t_tags, "UserId").is_some_and(|u| matches_account(&u, user_sid))
    });
    if !trigger_ok {
        return false;
    }
    let Some((_, actions_body)) = task_tags.iter().find(|(n, _)| *n == "Actions") else { return false };
    let actions = child_tags(actions_body);
    if actions.len() != 1 || actions[0].0 != "Exec" {
        return false;
    }
    let exec_tags = child_tags(actions[0].1);
    let want_exe = exe.to_string_lossy();
    let cmd_ok = child_text(&exec_tags, "Command").is_some_and(|cmd| {
        let unquoted = cmd.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(&cmd);
        unquoted.eq_ignore_ascii_case(&want_exe)
    });
    let want_args = args.trim();
    let args_ok = match child_text(&exec_tags, "Arguments") {
        Some(actual) => actual == want_args,
        None => want_args.is_empty(),
    };
    cmd_ok && args_ok
}
