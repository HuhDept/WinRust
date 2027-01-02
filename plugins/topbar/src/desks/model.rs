//! The bar's own virtual desktops without Explorer (#4676): which windows wait on which desktop. Pure, tested.
//! The windows of the current desktop are on screen, so only the others are kept here.

pub(crate) const MAX: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Win {
    pub(crate) h: isize,
    pub(crate) pid: u32,
}

pub(crate) struct Desks {
    away: Vec<Vec<Win>>, // per desktop, front to back; empty for the current one
    cur: usize,
    prev: Option<usize>,
}

impl Default for Desks {
    fn default() -> Self { Self { away: vec![Vec::new()], cur: 0, prev: None } }
}

impl Desks {
    pub(crate) fn count(&self) -> usize { self.away.len() }
    pub(crate) fn cur(&self) -> usize { self.cur }
    pub(crate) fn prev(&self) -> Option<usize> { self.prev }
    pub(crate) fn away(&self, i: usize) -> &[Win] { self.away.get(i).map_or(&[], Vec::as_slice) }
    pub(crate) fn all_away(&self) -> impl Iterator<Item = Win> + '_ { self.away.iter().flatten().copied() }
    pub(crate) fn holds(&self, h: isize) -> bool { self.all_away().any(|w| w.h == h) }

    /// A new, empty desktop after the last; its index.
    pub(crate) fn add(&mut self) -> Option<usize> {
        if self.count() >= MAX { return None; }
        self.away.push(Vec::new());
        Some(self.count() - 1)
    }

    /// The desktop `by` steps from the current one, stopping at the ends.
    pub(crate) fn beside(&self, by: isize) -> usize {
        self.cur.saturating_add_signed(by).min(self.count() - 1)
    }

    /// Leaves the current desktop with `here` on it and goes to `to`: the windows to show there.
    pub(crate) fn switch(&mut self, to: usize, here: Vec<Win>) -> Option<Vec<Win>> {
        if to == self.cur || to >= self.count() { return None; }
        self.away[self.cur] = here;
        self.prev = Some(self.cur);
        self.cur = to;
        Some(std::mem::take(&mut self.away[to]))
    }

    /// Closes desktop `i`; its windows join the one before it (the next for the first), as in Windows.
    /// Returns the windows that come on screen by that.
    pub(crate) fn close(&mut self, i: usize) -> Option<Vec<Win>> {
        if self.count() < 2 || i >= self.count() { return None; }
        let gone = self.away.remove(i);
        let heir = i.saturating_sub(1);
        let shift = |d: usize| if d == i { heir } else if d > i { d - 1 } else { d };
        let was = self.cur;
        self.cur = shift(was);
        self.prev = self.prev.map(shift).filter(|&p| p != self.cur);
        if was == i { return Some(std::mem::take(&mut self.away[heir])); }
        if heir == self.cur { return Some(gone); }
        self.away[heir].extend(gone);
        Some(Vec::new())
    }

    /// Puts `w`, taken from the current desktop, in front on desktop `to`.
    pub(crate) fn put(&mut self, to: usize, w: Win) -> bool {
        if to == self.cur || to >= self.count() { return false; }
        self.forget(w.h);
        self.away[to].insert(0, w);
        true
    }

    /// Drops `h` from the desktops it waits on.
    pub(crate) fn forget(&mut self, h: isize) -> bool {
        let mut found = false;
        for d in &mut self.away {
            let n = d.len();
            d.retain(|w| w.h != h);
            found |= d.len() != n;
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(h: isize) -> Win { Win { h, pid: 1 } }

    #[test]
    fn switching_keeps_each_desktops_windows() {
        let mut d = Desks::default();
        assert_eq!(d.add(), Some(1));
        assert_eq!(d.switch(1, vec![w(10), w(11)]), Some(vec![]));
        assert_eq!(d.away(0), [w(10), w(11)]);
        assert!(d.holds(10) && !d.holds(20));
        assert_eq!(d.switch(0, vec![w(20)]), Some(vec![w(10), w(11)]));
        assert_eq!((d.cur(), d.prev()), (0, Some(1)));
        assert_eq!(d.switch(0, vec![]), None);
        assert_eq!(d.switch(2, vec![]), None);
    }

    #[test]
    fn steps_stop_at_the_ends_and_desktops_are_capped() {
        let mut d = Desks::default();
        assert_eq!(d.beside(1), 0);
        while d.add().is_some() {}
        assert_eq!(d.count(), MAX);
        assert_eq!((d.beside(-3), d.beside(2), d.beside(50)), (0, 2, MAX - 1));
    }

    #[test]
    fn closing_the_current_desktop_shows_its_neighbour() {
        let mut d = Desks::default();
        assert_eq!(d.close(0), None);
        d.add();
        d.switch(1, vec![w(1)]);
        assert_eq!(d.close(1), Some(vec![w(1)]));
        assert_eq!((d.count(), d.cur(), d.prev()), (1, 0, None));
    }

    #[test]
    fn closing_another_desktop_merges_its_windows() {
        let mut d = Desks::default();
        d.add();
        d.add();
        d.switch(1, vec![w(1)]);
        d.switch(2, vec![w(2)]);
        assert_eq!(d.close(1), Some(vec![])); // into desktop 0, which is away
        assert_eq!(d.away(0), [w(1), w(2)]);
        assert_eq!((d.cur(), d.prev()), (1, Some(0)));
        assert_eq!(d.close(0), Some(vec![w(1), w(2)])); // the first goes into the next, the current one
        assert_eq!(d.cur(), 0);
    }

    #[test]
    fn a_moved_window_waits_in_front_on_its_new_desktop() {
        let mut d = Desks::default();
        d.add();
        d.switch(1, vec![w(1)]);
        assert!(d.put(0, w(2)));
        assert!(!d.put(1, w(3)) && !d.put(2, w(3)));
        assert_eq!(d.switch(0, vec![]), Some(vec![w(2), w(1)]));
    }

    #[test]
    fn a_forgotten_window_is_gone() {
        let mut d = Desks::default();
        d.add();
        d.switch(1, vec![w(5)]);
        assert!(d.forget(5));
        assert!(!d.forget(5));
        assert_eq!(d.all_away().count(), 0);
    }
}
