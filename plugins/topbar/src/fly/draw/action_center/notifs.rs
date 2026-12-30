//! Action Center notification grouping and dismissal helpers.
//! Pure, host-testable logic.

use super::*;

/// A single notification entry.
pub struct NotifEntry {
    pub id: u64,
    pub app_name: String,
    pub title: String,
    pub body: String,
}

/// Notifications grouped by app, preserving arrival order within each group.
pub struct NotifGroup {
    pub app_name: String,
    pub items: Vec<NotifEntry>,
    pub collapsed: bool,
}

/// Groups `entries` by `app_name`, preserving arrival order within each group and
/// first-appearance order of groups.
pub fn group_notifications(entries: Vec<NotifEntry>) -> Vec<NotifGroup> {
    let mut groups: Vec<NotifGroup> = Vec::new();
    let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for entry in entries {
        if let Some(&gi) = index.get(&entry.app_name) {
            groups[gi].items.push(entry);
        } else {
            index.insert(entry.app_name.clone(), groups.len());
            groups.push(NotifGroup {
                app_name: entry.app_name.clone(),
                items: vec![entry],
                collapsed: false,
            });
        }
    }
    groups
}

/// Dismiss the notification with `id` from `groups` in place; returns `true` if removed.
pub fn dismiss_id(groups: &mut Vec<NotifGroup>, id: u64) -> bool {
    let mut removed = false;
    for g in groups.iter_mut() {
        let before = g.items.len();
        g.items.retain(|e| e.id != id);
        if g.items.len() != before { removed = true; }
    }
    groups.retain(|g| !g.items.is_empty());
    removed
}

/// Dismiss every notification from every group.
pub fn clear_all(groups: &mut Vec<NotifGroup>) {
    for g in groups.iter_mut() {
        g.items.clear();
    }
    groups.retain(|g| !g.items.is_empty());
}

/// Toggle the collapsed state of the group whose index is `group_idx`.
pub fn toggle_group(groups: &mut Vec<NotifGroup>, group_idx: usize) -> bool {
    if let Some(g) = groups.get_mut(group_idx) {
        g.collapsed = !g.collapsed;
        return g.collapsed;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, app: &str) -> NotifEntry {
        NotifEntry { id, app_name: app.to_string(), title: format!("t{id}"), body: format!("b{id}") }
    }

    #[test]
    fn groups_preserve_arrival_order() {
        let e = vec![
            entry(1, "A"),
            entry(2, "B"),
            entry(3, "A"),
            entry(4, "C"),
            entry(5, "B"),
        ];
        let g = group_notifications(e);
        assert_eq!(g.len(), 3);
        assert_eq!(g[0].app_name, "A");
        assert_eq!(g[0].items.iter().map(|e| e.id).collect::<Vec<_>>(), vec![1, 3]);
        assert_eq!(g[1].app_name, "B");
        assert_eq!(g[1].items.iter().map(|e| e.id).collect::<Vec<_>>(), vec![2, 5]);
        assert_eq!(g[2].app_name, "C");
    }

    #[test]
    fn dismiss_id_removes_and_prunes_empty() {
        let e = vec![entry(1, "A"), entry(2, "A"), entry(3, "B")];
        let mut g = group_notifications(e);
        assert!(dismiss_id(&mut g, 2));
        assert_eq!(g[0].items.len(), 1);
        assert_eq!(g[0].items[0].id, 1);
        assert!(!dismiss_id(&mut g, 999));
        assert!(dismiss_id(&mut g, 1));
        assert!(dismiss_id(&mut g, 3));
        assert!(g.is_empty(), "all groups pruned when empty");
    }

    #[test]
    fn clear_all_empties_groups() {
        let mut g = group_notifications(vec![entry(1, "A"), entry(2, "B")]);
        clear_all(&mut g);
        assert!(g.is_empty());
    }

    #[test]
    fn toggle_group_flips() {
        let mut g = group_notifications(vec![entry(1, "A")]);
        assert!(!g[0].collapsed);
        assert!(toggle_group(&mut g, 0));
        assert!(g[0].collapsed);
        assert!(!toggle_group(&mut g, 0));
        assert!(!toggle_group(&mut g, 5));
    }
}
