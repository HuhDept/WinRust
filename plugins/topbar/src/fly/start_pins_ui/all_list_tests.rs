use super::*;
use crate::start_index::profile_for;
use all_list::{AllListEntry, layout_all_list};

#[test]
fn chinese_apps_share_pinyin_headings_with_latin_apps() {
    let names = ["哔哩哔哩", "抖音", "控制面板", "命令提示符", "设置", "WeChat", "微信"];
    let entries: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(idx, &name)| AllListEntry { idx, name, is_open_folder_child: false })
        .collect();
    let mut nodes = Vec::new();
    layout_all_list(&entries, profile_for("zh-CN"), 560, 0, 12, &mut nodes);

    let headers: Vec<_> = nodes
        .iter()
        .filter_map(|n| match n {
            StartNode::LetterHeader { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(headers, ["B", "D", "K", "M", "S", "W"]);

    let (present, extra) = letters::collect_letter_buckets(&nodes);
    assert!(headers.iter().all(|&label| present.contains(label)));
    assert!(extra.is_empty());
}

#[test]
fn all_apps_keeps_native_headings_outside_pinyin() {
    let zh = profile_for("zh-CN");
    assert_eq!(zh.letter_bucket("  微信"), "W");
    assert_eq!(zh.letter_bucket("123云盘"), "#");
    assert_eq!(zh.letter_bucket("Яндекс"), "Я");
    assert_eq!(profile_for("ja-JP").letter_bucket("設定"), "設");
}
