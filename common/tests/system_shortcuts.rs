use winrust_common::{Lang, apps, tables};

#[test]
fn localized_system_link_preserves_identity_and_custom_names() {
    let root = &apps::own_start_menus()[0];
    let path = format!(r"{root}System Tools\Command Prompt.lnk");
    assert_eq!(tables::start_name("Command Prompt"), "Command Prompt");
    assert_eq!(apps::system_label(&path, Lang::ZhTw), Some("命令提示字元"));
    assert_eq!(apps::system_label(&path, Lang::De), Some("Eingabeaufforderung"));
    assert_eq!(apps::system_label(&path, Lang::En), Some("Command Prompt"));
    for p in [r"C:\Work\Command Prompt.lnk", r"C:\System Tools\Command Prompt.lnk",
              &format!(r"{root}System Tools\Developer Command Prompt.lnk"),
              &format!(r"{root}My Tools\Command Prompt.lnk"),
              &format!(r"{root}System Tools\Command Prompt.exe")] {
        assert_eq!(apps::system_label(p, Lang::ZhTw), None);
    }
}

#[test]
fn real_command_prompt_if_installed() {
    let Some(path) = apps::own_start_menus().iter()
        .map(|dir| format!(r"{dir}System Tools\Command Prompt.lnk"))
        .find(|p| std::path::Path::new(p).is_file()) else { return };
    for q in ["Command Prompt", "命令提示字元", "命令提示符", "cmd"] {
        let mut found = Vec::new();
        apps::include_system_links(&mut found, q);
        apps::include_system_links(&mut found, q);
        assert_eq!(found.iter().filter(|p| p.eq_ignore_ascii_case(&path)).count(), 1, "{q}");
    }
}
