//! Menu rows and owner-drawn rendering for packaged app extensions, including app icons.

use super::modern_icon::{IconBitmaps, MenuIcon};
use crate::menu;
use windows::Win32::{
    System::Com::IBindCtx,
    UI::{
        Shell::{ECS_DISABLED, ECS_HIDDEN, IExplorerCommand, IShellItemArray},
        WindowsAndMessaging::{CreatePopupMenu, DestroyMenu, HMENU},
    },
};

pub(super) struct ModernItem {
    pub(super) title: String,
    pub(super) enabled: bool,
    pub(super) checked: bool,
    pub(super) icon: Option<MenuIcon>,
    pub(super) command: IExplorerCommand,
    pub(super) selection: IShellItemArray,
}

pub(super) enum ModernRow {
    Sep,
    Item(ModernItem),
    Submenu { title: String, icon: Option<MenuIcon>, children: Vec<ModernRow> },
}

/// Rows collected for one configured packaged extension before menu IDs are assigned.
pub(super) struct ModernRows {
    rows: Vec<ModernRow>,
    icon: Option<MenuIcon>,
}

impl ModernRows {
    pub(super) fn new(rows: Vec<ModernRow>) -> Self {
        let icon = rows.iter().find_map(|row| match row {
            ModernRow::Item(item) => item.icon.clone(),
            ModernRow::Submenu { icon, .. } => icon.clone(),
            ModernRow::Sep => None,
        });
        Self { rows, icon }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The app icon for the extension's own submenu row, taken from its first command.
    pub(super) fn icon(&self) -> Option<MenuIcon> {
        self.icon.clone()
    }
}

struct ModernNode {
    id: u32,
    command: IExplorerCommand,
    selection: IShellItemArray,
}

/// Commands kept alive for the open quick menu and invoked by their menu IDs.
#[derive(Default)]
pub(super) struct ModernCommands {
    nodes: Vec<ModernNode>,
    icons: IconBitmaps,
    _keep_alive: Vec<IExplorerCommand>,
}

impl ModernCommands {
    pub(super) fn is_id(&self, id: u32) -> bool {
        self.nodes.iter().any(|n| n.id == id)
    }

    pub(super) fn invoke(&self, id: u32) {
        let Some(node) = self.nodes.iter().find(|n| n.id == id) else { return };
        if let Ok(state) = unsafe { node.command.GetState(&node.selection, true) }
            && state & (ECS_HIDDEN.0 as u32 | ECS_DISABLED.0 as u32) != 0
        {
            return;
        }
        let _ = unsafe { node.command.Invoke(&node.selection, None::<&IBindCtx>) };
    }

    pub(super) fn append(&mut self, target: HMENU, rows: ModernRows, next_id: &mut u32, last: u32) -> u32 {
        render_rows(rows.rows, target, next_id, last, &mut self.nodes, &mut self.icons)
    }

    pub(super) fn submenu(&mut self, target: HMENU, label: &str, sub: HMENU, icon: Option<&MenuIcon>) {
        match icon {
            Some(MenuIcon::Location(location)) => {
                let bitmap = self.icons.get(location);
                unsafe {
                    if bitmap.is_null() { menu::submenu(target.0, "", label, sub.0); }
                    else { menu::submenu_icon(target.0, label, sub.0, bitmap); }
                }
            }
            Some(MenuIcon::Image(path)) => unsafe {
                menu::submenu(target.0, "", label, sub.0);
                menu::set_appearance(Some(path.clone()), None);
            },
            None => unsafe { menu::submenu(target.0, "", label, sub.0); },
        }
    }
}

fn render_rows(
    rows: Vec<ModernRow>,
    target: HMENU,
    next_id: &mut u32,
    last: u32,
    nodes: &mut Vec<ModernNode>,
    icons: &mut IconBitmaps,
) -> u32 {
    let mut added = 0;
    for row in rows {
        match row {
            ModernRow::Sep => {
                if added > 0 {
                    unsafe { menu::sep(target.0); }
                    added += 1;
                }
            }
            ModernRow::Item(item) => {
                if *next_id > last { continue; }
                let id = *next_id;
                *next_id += 1;
                match &item.icon {
                    Some(MenuIcon::Location(location)) => {
                        let bitmap = icons.get(location);
                        unsafe {
                            if bitmap.is_null() {
                                menu::item_state(target.0, id as usize, &item.title, item.checked, !item.enabled);
                            } else {
                                menu::item_state_icon(target.0, id as usize, &item.title, bitmap, item.checked, !item.enabled);
                            }
                        }
                    }
                    Some(MenuIcon::Image(path)) => unsafe {
                        menu::item_state(target.0, id as usize, &item.title, item.checked, !item.enabled);
                        menu::set_appearance(Some(path.clone()), None);
                    },
                    None => unsafe { menu::item_state(target.0, id as usize, &item.title, item.checked, !item.enabled); },
                }
                nodes.push(ModernNode { id, command: item.command, selection: item.selection });
                added += 1;
            }
            ModernRow::Submenu { title, icon, children } => {
                let Ok(sub) = (unsafe { CreatePopupMenu() }) else { continue };
                let sub_added = render_rows(children, sub, next_id, last, nodes, icons);
                if sub_added == 0 {
                    unsafe { let _ = DestroyMenu(sub); }
                    continue;
                }
                match icon {
                    Some(MenuIcon::Location(location)) => {
                        let bitmap = icons.get(&location);
                        unsafe {
                            if bitmap.is_null() { menu::submenu(target.0, "", &title, sub.0); }
                            else { menu::submenu_icon(target.0, &title, sub.0, bitmap); }
                        }
                    }
                    Some(MenuIcon::Image(path)) => unsafe {
                        menu::submenu(target.0, "", &title, sub.0);
                        menu::set_appearance(Some(path), None);
                    },
                    None => unsafe { menu::submenu(target.0, "", &title, sub.0); },
                }
                added += 1;
            }
        }
    }
    added
}
