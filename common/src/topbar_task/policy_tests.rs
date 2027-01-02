use super::*;

#[test]
fn paused_always_skips_regardless_of_task_state() {
    for st in [
        TopbarTaskState::Enabled,
        TopbarTaskState::Disabled,
        TopbarTaskState::Missing,
        TopbarTaskState::Inaccessible,
    ] {
        assert_eq!(launch_action(true, st), LaunchAction::Skip(SkipReason::Paused));
    }
}

#[test]
fn unpaused_maps_each_task_state_distinctly() {
    assert_eq!(launch_action(false, TopbarTaskState::Enabled), LaunchAction::RunTask);
    assert_eq!(launch_action(false, TopbarTaskState::Missing), LaunchAction::DirectSpawn);
    assert_eq!(launch_action(false, TopbarTaskState::Disabled), LaunchAction::Skip(SkipReason::Disabled));
    assert_eq!(launch_action(false, TopbarTaskState::Inaccessible), LaunchAction::Skip(SkipReason::Inaccessible));
}

#[test]
fn query_hresult_only_treats_not_found_as_missing() {
    assert_eq!(classify_task_hresult(0x8007_0002), TopbarTaskState::Missing);
    assert_eq!(classify_task_hresult(0x8007_0003), TopbarTaskState::Missing);
    for hr in [0x8007_0005, 0x8007_06BA, 0x8007_0426, 0x8000_4005, 0x8004_1326] {
        assert_eq!(classify_task_hresult(hr), TopbarTaskState::Inaccessible, "hr={hr:#x}");
    }
}

#[test]
fn run_error_action_only_direct_spawns_when_task_is_missing() {
    assert_eq!(run_error_action(0), LaunchAction::RunTask);
    assert_eq!(run_error_action(1), LaunchAction::RunTask);
    assert_eq!(run_error_action(SCHED_E_ALREADY_RUNNING), LaunchAction::RunTask);
    assert_eq!(run_error_action(SCHED_E_TASK_DISABLED), LaunchAction::Skip(SkipReason::Disabled));
    assert_eq!(run_error_action(0x8007_0002), LaunchAction::DirectSpawn);
    assert_eq!(run_error_action(0x8007_0003), LaunchAction::DirectSpawn);
    for hr in [0x8007_0005, 0x8007_06BA, 0x8007_0426, 0x8000_4005, 0x8004_1318] {
        assert_eq!(run_error_action(hr), LaunchAction::Skip(SkipReason::Inaccessible), "hr={hr:#x}");
    }
}

#[test]
fn direct_shell_precheck_blocks_skip_and_missing_exe_on_direct_spawn() {
    assert!(precheck_blocks_direct_shell(LaunchAction::Skip(SkipReason::Paused), true));
    assert!(precheck_blocks_direct_shell(LaunchAction::Skip(SkipReason::Disabled), true));
    assert!(precheck_blocks_direct_shell(LaunchAction::Skip(SkipReason::Inaccessible), true));
    assert!(precheck_blocks_direct_shell(LaunchAction::DirectSpawn, false));
    assert!(!precheck_blocks_direct_shell(LaunchAction::DirectSpawn, true));
    assert!(!precheck_blocks_direct_shell(LaunchAction::RunTask, false));
}

#[test]
fn disabled_policy_keeps_desktop_when_not_replacing() {
    assert_eq!(disabled_policy(false), DisabledPolicy::KeepDesktopOnly);
    assert_eq!(disabled_policy(true), DisabledPolicy::FallbackToExplorer);
}

#[test]
fn xml_distinguishes_task_level_enabled_from_trigger_level_and_comments() {
    // Trigger disabled, task-level Enabled omitted (defaults to true).
    let trigger_disabled = r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger><Enabled>false</Enabled></LogonTrigger></Triggers>
  <Settings><Priority>4</Priority></Settings>
</Task>"#;
    assert_eq!(parse_task_level_enabled(trigger_disabled), Some(true));

    // Settings omitted completely -> default true.
    let no_settings = r#"<Task version="1.2"><Triggers><LogonTrigger><Enabled>false</Enabled></LogonTrigger></Triggers></Task>"#;
    assert_eq!(parse_task_level_enabled(no_settings), Some(true));

    // Commented-out disabled tag must not disable the task.
    let commented = r#"<Task><Settings><!-- <Enabled>false</Enabled> --><Priority>4</Priority></Settings></Task>"#;
    assert_eq!(parse_task_level_enabled(commented), Some(true));

    // Explicit false (mixed case / whitespace / numeric 0) disables the task.
    assert_eq!(parse_task_level_enabled(r#"<Task><Settings><Enabled> false </Enabled></Settings></Task>"#), Some(false));
    assert_eq!(parse_task_level_enabled(r#"<Task><Settings><Enabled>FALSE</Enabled></Settings></Task>"#), Some(false));
    assert_eq!(parse_task_level_enabled(r#"<Task><Settings><Enabled>0</Enabled></Settings></Task>"#), Some(false));

    // Explicit true / 1 enables the task.
    assert_eq!(parse_task_level_enabled(r#"<Task><Settings><Enabled>True</Enabled></Settings></Task>"#), Some(true));
    assert_eq!(parse_task_level_enabled(r#"<Task><Settings><Enabled>1</Enabled></Settings></Task>"#), Some(true));

    // Namespaced tags work identically.
    let ns = r#"<t:Task xmlns:t="http://example"><t:Settings><t:Enabled>false</t:Enabled></t:Settings></t:Task>"#;
    assert_eq!(parse_task_level_enabled(ns), Some(false));

    // Attributes with '>' do not confuse tag boundaries.
    let attr_gt = r#"<Task note="a>b"><Settings><Enabled>false</Enabled></Settings></Task>"#;
    assert_eq!(parse_task_level_enabled(attr_gt), Some(false));

    // BOM prefix handled.
    assert_eq!(parse_task_level_enabled("\u{feff}<Task><Settings><Enabled>false</Enabled></Settings></Task>"), Some(false));
}

#[test]
fn xml_rejects_malformed_or_invalid_enabled_values() {
    assert_eq!(parse_task_level_enabled(""), None);
    assert_eq!(parse_task_level_enabled("<NotATask/>"), None);
    assert_eq!(parse_task_level_enabled("<Task><Settings><Enabled>false"), None);
    assert_eq!(parse_task_level_enabled("<Task><Settings><Enabled>maybe</Enabled></Settings></Task>"), None);
    assert_eq!(parse_task_level_enabled("<Task><Settings><!-- unclosed"), None);
}

#[test]
fn classify_task_state_combines_com_and_xml_conservatively() {
    let en = r#"<Task><Settings><Enabled>true</Enabled></Settings></Task>"#;
    let dis = r#"<Task><Settings><Enabled>false</Enabled></Settings></Task>"#;
    assert_eq!(classify_task_state(Some(true), Some(en)), TopbarTaskState::Enabled);
    assert_eq!(classify_task_state(Some(false), Some(en)), TopbarTaskState::Disabled);
    assert_eq!(classify_task_state(Some(true), Some(dis)), TopbarTaskState::Disabled);
    assert_eq!(classify_task_state(Some(false), None), TopbarTaskState::Disabled);
    assert_eq!(classify_task_state(None, Some(en)), TopbarTaskState::Inaccessible);
    assert_eq!(classify_task_state(Some(true), None), TopbarTaskState::Inaccessible);
    assert_eq!(classify_task_state(Some(true), Some("<Task><Settings><Enabled>bad</Enabled>")), TopbarTaskState::Inaccessible);
}
