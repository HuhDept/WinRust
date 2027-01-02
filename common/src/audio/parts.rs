//! The parts of the bar's volume mixer: which of them its first page has (`FIRST_PAGE_FILE`) and the orders they can stand
//! in, from the top (`FILE`). Both files are in `%APPDATA%`, and both the bar and WinRust Settings write them.

pub const FILE: &str = "topbar-mixer-order.txt";
pub const FIRST_PAGE_FILE: &str = "topbar-mixer-outputs.txt";

/// What the first page has beside the apps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirstPage {
    /// The card with the main volume: with the output in use, or with all of them to choose from.
    pub volume: bool,
    pub outputs: bool,
    pub inputs: bool,
}

/// The numbers of the first pages in the order they are offered: only the apps, the main volume, the outputs, the inputs,
/// the outputs and the inputs. They are in people's files: a new one gets a new number. 0, without the file, is the second.
pub const FIRST_PAGES: [u32; 5] = [4, 0, 1, 3, 2];

pub fn first_page(n: u32) -> FirstPage {
    let (volume, outputs, inputs) = match n {
        1 => (true, true, false),
        2 => (true, true, true),
        3 => (false, false, true),
        4 => (false, false, false),
        _ => (true, false, false),
    };
    FirstPage { volume, outputs, inputs }
}

/// The place of `n` in `FIRST_PAGES`.
pub fn first_page_at(n: u32) -> usize {
    FIRST_PAGES.iter().position(|&p| first_page(p) == first_page(n)).unwrap_or(1)
}

/// The outputs have the main volume on their card, the apps have the tabs above theirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part { Outputs, Inputs, Apps }
use Part::*;

/// 0, without the file, is the first one. The numbers are in people's files: a new order goes to the end.
const ORDERS: [[Part; 3]; 6] = [
    [Outputs, Inputs, Apps],
    [Inputs, Outputs, Apps],
    [Outputs, Apps, Inputs],
    [Apps, Outputs, Inputs],
    [Inputs, Apps, Outputs],
    [Apps, Inputs, Outputs],
];

pub fn order(n: u32) -> [Part; 3] {
    ORDERS.get(n as usize).copied().unwrap_or(ORDERS[0])
}

/// The orders to choose from and the place of `n` among them. Without a part on the first page there are fewer, and only
/// one for the apps alone.
pub fn offered(page: FirstPage, n: u32) -> (Vec<(u32, Vec<Part>)>, usize) {
    let on = |p: &Part| match p { Outputs => page.volume, Inputs => page.inputs, Apps => true };
    let seen = |n: u32| order(n).into_iter().filter(on).collect::<Vec<_>>();
    let mut list: Vec<(u32, Vec<Part>)> = Vec::new();
    for i in 0..ORDERS.len() as u32 {
        if !list.iter().any(|(_, parts)| *parts == seen(i)) { list.push((i, seen(i))); }
    }
    let at = list.iter().position(|(_, parts)| *parts == seen(n)).unwrap_or(0);
    (list, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_order_is_offered_once_and_only_with_the_parts_that_are_there() {
        let [volume, all_parts, inputs, apps] = [0, 2, 3, 4].map(first_page);
        let (all, _) = offered(all_parts, 0);
        assert_eq!(all.len(), 6);
        for (n, parts) in &all {
            assert_eq!(offered(all_parts, *n).1, *n as usize);
            assert!([Outputs, Inputs, Apps].iter().all(|p| parts.contains(p)));
        }
        assert_eq!(offered(volume, 0).0, [(0, vec![Outputs, Apps]), (3, vec![Apps, Outputs])]);
        assert_eq!([0, 1, 2, 3, 4, 5].map(|n| offered(volume, n).1), [0, 0, 0, 1, 1, 1]);
        assert_eq!(offered(inputs, 0).0, [(0, vec![Inputs, Apps]), (2, vec![Apps, Inputs])]);
        assert_eq!([0, 1, 2, 3, 4, 5].map(|n| offered(inputs, n).1), [0, 0, 1, 1, 0, 1]);
        assert_eq!(offered(apps, 5), (vec![(0, vec![Apps])], 0));
        assert_eq!((order(99), offered(all_parts, 99).1), (order(0), 0));
    }

    #[test]
    fn a_first_page_is_found_by_its_number() {
        for (i, n) in FIRST_PAGES.into_iter().enumerate() { assert_eq!(first_page_at(n), i); }
        let page = |volume, outputs, inputs| FirstPage { volume, outputs, inputs };
        assert_eq!(first_page(4), page(false, false, false));
        assert_eq!(first_page(3), page(false, false, true));
        assert_eq!((first_page(0), first_page(99), first_page_at(99)), (page(true, false, false), page(true, false, false), 1));
    }
}
