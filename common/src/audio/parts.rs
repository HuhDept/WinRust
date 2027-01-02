//! The parts of the bar's volume mixer and the orders they can stand in, from the top. `FILE` in `%APPDATA%` has the number
//! of the chosen one. Both the bar and WinRust Settings write it.

pub const FILE: &str = "topbar-mixer-order.txt";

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

/// The orders to choose from and the place of `n` among them. Without the inputs on the first page there are two.
pub fn offered(inputs: bool, n: u32) -> (Vec<(u32, Vec<Part>)>, usize) {
    let seen = |n: u32| order(n).into_iter().filter(|&p| inputs || p != Inputs).collect::<Vec<_>>();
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
    fn every_order_is_offered_once_and_the_inputs_only_where_they_are_listed() {
        let (all, _) = offered(true, 0);
        assert_eq!(all.len(), 6);
        for (n, parts) in &all {
            assert_eq!(offered(true, *n).1, *n as usize);
            assert!([Outputs, Inputs, Apps].iter().all(|p| parts.contains(p)));
        }
        assert_eq!(offered(false, 0).0, [(0, vec![Outputs, Apps]), (3, vec![Apps, Outputs])]);
        assert_eq!([0, 1, 2, 3, 4, 5].map(|n| offered(false, n).1), [0, 0, 0, 1, 1, 1]);
        assert_eq!((order(99), offered(true, 99).1), (order(0), 0));
    }
}
