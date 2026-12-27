//! A bounded undo stack for the current Start search.
use super::*;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const LIMIT: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    Single,
    Typing,
    Backspace,
    Delete,
}

struct Snapshot {
    text: String,
    caret: Option<usize>,
    anchor: Option<usize>,
    all: bool,
}

impl Snapshot {
    fn capture(query: &str) -> Self {
        Self { text: query.into(), caret: QUERY_CARET.get(), anchor: QUERY_ANCHOR.get(), all: SELALL.get() }
    }

    fn restore(self, query: &mut String) {
        *query = self.text;
        QUERY_CARET.set(self.caret);
        QUERY_ANCHOR.set(self.anchor);
        SELALL.set(self.all);
    }
}

#[derive(Default)]
struct History {
    undo: VecDeque<Snapshot>,
    redo: VecDeque<Snapshot>,
    group: Option<(Group, Instant)>,
}

thread_local!(static HISTORY: RefCell<History> = RefCell::default());

fn push(stack: &mut VecDeque<Snapshot>, saved: Snapshot) {
    if stack.len() == LIMIT {
        stack.pop_front();
    }
    stack.push_back(saved);
}

pub(super) fn record(query: &str, group: Group, extend_group: bool) {
    HISTORY.with_borrow_mut(|history| {
        let now = Instant::now();
        let grouped = extend_group && group != Group::Single && history.group.is_some_and(|(previous, time)| {
            previous == group && now.duration_since(time) < Duration::from_secs(1)
        });
        if !grouped {
            push(&mut history.undo, Snapshot::capture(query));
        }
        history.group = (group != Group::Single).then_some((group, now));
        history.redo.clear();
    });
}

pub(in crate::fly) fn break_group() {
    HISTORY.with_borrow_mut(|history| history.group = None);
}

pub(in crate::fly) fn clear() {
    HISTORY.set(History::default());
}

pub(super) fn available(redo: bool) -> bool {
    HISTORY.with_borrow(|history| if redo { !history.redo.is_empty() } else { !history.undo.is_empty() })
}

pub(super) fn restore(redo: bool) -> bool {
    HISTORY.with_borrow_mut(|history| {
        let (from, to) = if redo { (&mut history.redo, &mut history.undo) } else { (&mut history.undo, &mut history.redo) };
        let Some(saved) = from.pop_back() else { return false };
        history.group = None;
        QUERY.with_borrow_mut(|query| {
            push(to, Snapshot::capture(query));
            let changed = *query != saved.text;
            saved.restore(query);
            changed
        })
    })
}
