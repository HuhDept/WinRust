//! Undo and Redo in the folder's menu, with the name of what they take back, as in Explorer.

use super::*;

/// Menu ids.
pub(crate) const UNDO: usize = 28;
pub(crate) const REDO: usize = 29;

fn name(action: &UndoAction) -> &'static str {
    match action {
        UndoAction::Fence(..) => tr!("rust_explorer.fence_operation"),
        UndoAction::Rename { .. } | UndoAction::Renames(_) => tr!("rust_explorer.rename_3"),
        UndoAction::Recycle(_) => tr!("rust_explorer.delete_4"),
        UndoAction::Created { .. } | UndoAction::Packed(_) => tr!("rust_explorer.new_item"),
        UndoAction::Move(_) => tr!("rust_explorer.move_2"),
        UndoAction::Copy(_) => tr!("rust_explorer.copy_5"),
        UndoAction::Layout { .. } => tr!("rust_explorer.icon_arrangement"),
    }
}

/// What Ctrl+Z and Ctrl+Y would do now; None = nothing.
fn labels() -> (Option<String>, Option<String>) {
    STACK.with_borrow(|s| (
        s.items.last().map(|a| trf!("rust_explorer.undo", name(a))),
        s.redo.last().map(|a| trf!("rust_explorer.redo", name(a))),
    ))
}

/// Adds the rows to menu `m`; what there is none of gets no row, like Paste with nothing to paste.
pub(crate) unsafe fn append(m: HMENU) {
    use winrust_common::shortcuts::{Action, get};
    let (undo, redo) = labels();
    for (id, glyph, label, key) in [(UNDO, "\u{E7A7}", undo, get(Action::ExplorerUndo)), (REDO, "\u{E7A6}", redo, get(Action::ExplorerRedo))] {
        let Some(label) = label else { continue };
        let label = if key.is_none() { label } else { format!("{label}\t{}", key.format()) };
        unsafe { crate::menu::item(m, id, glyph, &label, false) };
    }
}

#[cfg(test)]
#[test]
fn the_menu_names_the_last_operation() {
    assert_eq!(labels(), (None, None));
    record_created(Path::new(r"C:\x"), true);
    record(UndoAction::Copy(vec![]));
    assert_eq!(labels(), (Some("Отменить копирование".into()), None));
    let Take::Action { action, .. } = STACK.with_borrow_mut(|s| s.take()) else { panic!() };
    STACK.with_borrow_mut(|s| s.push_redo(action));
    assert_eq!(labels(), (Some("Отменить создание".into()), Some("Повторить копирование".into())));
    record_unsupported();
    assert_eq!(labels(), (None, None));
}
