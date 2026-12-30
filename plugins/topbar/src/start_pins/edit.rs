//! Changes that name apps by their path, whatever group they are in: for Start's Launchpad and the dock's groups.
use super::*;

impl PinLayout {
    /// Where the app at `path` stands: its place in the row, and in the group there.
    pub fn find(&self, path: &str) -> Option<(usize, Option<usize>)> {
        let target = path.trim().to_lowercase();
        self.items.iter().enumerate().find_map(|(i, item)| match item {
            StartItem::App(p) => (p.to_lowercase() == target).then_some((i, None)),
            StartItem::Group { apps, .. } => apps.iter().position(|p| p.to_lowercase() == target).map(|m| (i, Some(m))),
        })
    }

    /// Puts the app `path` in the group that `with` is in, or makes a group called `name` of the two where `with` stands.
    /// Either may be new here. False: nothing changed.
    pub fn join(&mut self, path: &str, with: &str, name: &str) -> bool {
        let (path, with) = (path.trim(), with.trim());
        if path.is_empty() || with.is_empty() || path.contains(['\r', '\n']) || with.contains(['\r', '\n']) || path.to_lowercase() == with.to_lowercase() {
            return false;
        }
        if let (Some((a, Some(_))), Some((b, Some(_)))) = (self.find(path), self.find(with)) {
            if a == b {
                return false; // together already
            }
        }
        self.unpin(path);
        let pair = |a: String| StartItem::Group { name: sanitize_group_name_or_default(name, DEFAULT_GROUP_NAME), apps: vec![a, path.to_string()] };
        match self.find(with) {
            Some((i, _)) => match &mut self.items[i] {
                StartItem::Group { apps, .. } => apps.push(path.to_string()),
                StartItem::App(a) => self.items[i] = pair(std::mem::take(a)),
            },
            None => self.items.push(pair(with.to_string())),
        }
        true
    }

    /// Puts the app `path` before the item that is at `at` now, on its own.
    pub fn place(&mut self, path: &str, at: usize) -> bool {
        let path = path.trim();
        if path.is_empty() || path.contains(['\r', '\n']) {
            return false;
        }
        let n = self.items.len();
        let was = self.find(path);
        self.unpin(path);
        // a place of its own that went from before `at` moves the rest up
        let at = at - (was.is_some_and(|(i, _)| i < at) && self.items.len() < n) as usize;
        self.items.insert(at.min(self.items.len()), StartItem::App(path.to_string()));
        true
    }

    /// The apps of the group at `i` stand side by side again.
    pub fn ungroup(&mut self, i: usize) -> bool {
        let Some(StartItem::Group { apps, .. }) = self.items.get_mut(i) else { return false };
        let apps = std::mem::take(apps);
        self.items.splice(i..=i, apps.into_iter().map(StartItem::App));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> PinLayout { PinLayout::parse(text) }

    #[test]
    fn an_app_joins_another_or_its_group() {
        let mut l = at("a\nb\nc");
        assert!(l.join("C", "a", "Games"));
        assert_eq!(l.serialize(), "[Games]\n  a\n  C\nb");
        assert!(l.join("b", "c", "x")); // by any app of the group
        assert_eq!(l.serialize(), "[Games]\n  a\n  C\n  b");
        assert!(!l.join("a", "b", "x") && !l.join("a", "a", "x") && !l.join("", "a", "x") && !l.join("a\nb", "c", "x"));
        assert!(l.join("new", "other", "N")); // neither was pinned
        assert_eq!(l.serialize(), "[Games]\n  a\n  C\n  b\n[N]\n  other\n  new");
        assert!(l.join("other", "a", "x")); // the group it leaves is no group any more
        assert_eq!(l.serialize(), "[Games]\n  a\n  C\n  b\n  other\nnew");
    }

    #[test]
    fn an_app_is_put_before_another() {
        let mut l = at("a\nb\nc");
        l.place("a", 2);
        assert_eq!(l.serialize(), "b\na\nc");
        l.place("new", 0);
        assert_eq!(l.serialize(), "new\nb\na\nc");
        let mut l = at("[G]\n  a\n  b\n  c\nd");
        l.place("b", 1);
        assert_eq!(l.serialize(), "[G]\n  a\n  c\nb\nd");
        l.place("c", 99);
        assert_eq!(l.serialize(), "a\nb\nd\nc");
    }

    #[test]
    fn no_change_loses_or_doubles_an_app() {
        let mut l = at("[G]\n  a\n  b\n  c\nd\n[H]\n  e\n  f\ng");
        let names = ["a", "b", "c", "d", "e", "f", "g"];
        let mut seed = 7usize;
        for _ in 0..4000 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345) >> 1 & 0xFFFF_FFFF;
            let (x, y) = (names[seed / 7 % 7], names[seed / 91 % 7]);
            match seed / 1000 % 4 {
                0 => _ = l.join(x, y, "N"),
                1 => _ = l.place(x, seed / 13 % 9),
                2 => _ = l.ungroup(seed / 17 % 7),
                _ => _ = l.ungroup_item(seed / 17 % 7, seed / 5 % 3, None),
            }
            let mut all = l.all_paths();
            all.sort();
            assert_eq!(all, names);
            assert_eq!(at(&l.serialize()), l); // and it is read back as it was written
        }
    }
}
