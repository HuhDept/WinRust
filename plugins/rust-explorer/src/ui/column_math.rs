//! Pure dynamic N-column width calculation and divider-resize math for Details view.

/// Which columns stay in a list too narrow for all: Size, date, type, availability (then extra columns);
/// of the drives: free space, capacity, type, availability.
pub(crate) fn column_order(drives: bool) -> [usize; 4] {
    if drives { [0, 2, 1, 3] } else { [2, 0, 1, 3] }
}

pub(crate) fn column_order_dyn(drives: bool, rest_len: usize) -> Vec<usize> {
    let mut order: Vec<usize> = column_order(drives).into_iter().filter(|&k| k < rest_len).collect();
    for k in 4..rest_len { order.push(k); }
    order
}

/// Dynamic N-column layout: Name keeps at least `min_name` while the list has room and takes what the rest leave;
/// other columns keep `want`, shrink proportionally toward `min`, or drop in reverse `order` priority so widths always sum to `avail`.
pub(crate) fn column_widths_dyn(avail: i32, want: &[i32], min: &[i32], min_name: i32, order: &[usize]) -> Vec<i32> {
    let n = want.len();
    let avail = avail.max(0);
    let sum: i32 = want.iter().sum();
    let (mut name, mut room) = if avail - sum >= min_name {
        (avail - sum, sum)
    } else if avail >= min_name {
        (min_name, avail - min_name)
    } else {
        (avail, 0)
    };
    let floor: i32 = min.iter().sum();
    let rest = if room >= sum {
        want.to_vec()
    } else if room >= floor {
        let spare = (sum - floor).max(1);
        let take = room - floor;
        let mut r = vec![0i32; n];
        for k in 0..n {
            r[k] = min[k] + ((want[k] - min[k]) * take + spare / 2) / spare;
        }
        let mut diff = room - r.iter().sum::<i32>();
        while diff != 0 {
            let step = diff.signum();
            let Some(k) = (0..n).find(|&k| if step > 0 { r[k] < want[k] } else { r[k] > min[k] }) else { break };
            r[k] += step;
            diff -= step;
        }
        r
    } else {
        let mut r = vec![0i32; n];
        for &k in order {
            if k < n && min[k] <= room { r[k] = min[k]; room -= min[k]; }
        }
        name += room;
        r
    };
    let mut out = Vec::with_capacity(n + 1);
    out.push(name);
    out.extend(rest);
    out
}

#[cfg(test)]
pub(crate) fn column_widths(avail: i32, want: [i32; 4], min: [i32; 4], min_name: i32, order: [usize; 4]) -> [i32; 5] {
    let w = column_widths_dyn(avail, &want, &min, min_name, &order);
    [w[0], w[1], w[2], w[3], w[4]]
}

pub(crate) fn changed_from_dyn(cur: &[i32], next: &[i32], cut: i32) -> Option<i32> {
    let k = cur.iter().zip(next.iter()).position(|(a, b)| a != b)?;
    Some(if k == 0 { (cur[0].min(next[0]) - cut).max(0) } else { cur[..k].iter().sum() })
}

#[cfg(test)]
pub(crate) fn changed_from(cur: [i32; 5], next: [i32; 5], cut: i32) -> Option<i32> {
    changed_from_dyn(&cur, &next, cut)
}

pub(crate) fn resized_dyn(cur: &[i32], mins: &[i32], k: usize, target: i32) -> Option<Vec<i32>> {
    let n = cur.len();
    if n < 2 || k + 1 >= n || mins.len() != n { return None; }
    let old = cur[k];
    let new = target.max(mins[k]);
    if new == old { return None; }
    let mut next = cur.to_vec();
    if new > old {
        let (mut need, mut taken) = (new - old, 0);
        for j in k + 1..n {
            let t = need.min(next[j] - mins[j]);
            next[j] -= t;
            need -= t;
            taken += t;
        }
        if taken == 0 { return None; }
        next[k] += taken;
    } else {
        next[k] = new;
        if mins[k + 1] == 0 { next[0] += old - new; } // a hidden column (This PC's availability): Name gives back the room
        else { next[k + 1] += old - new; }
    }
    Some(next)
}

#[cfg(test)]
pub(crate) fn resized(cur: [i32; 5], mins: [i32; 5], k: usize, target: i32) -> Option<[i32; 5]> {
    let r = resized_dyn(&cur, &mins, k, target)?;
    Some([r[0], r[1], r[2], r[3], r[4]])
}

/// `cur` with no shown column but Name below its minimum; Name gives the room.
/// A column hidden at width 0 keeps a zero minimum: a drag must not reopen it.
pub(crate) fn grown_dyn(cur: &[i32], min: &[i32]) -> Vec<i32> {
    if cur.is_empty() || cur.len() != min.len() + 1 { return cur.to_vec(); }
    let total: i32 = cur.iter().sum();
    let rest: Vec<i32> = cur[1..].iter().zip(min.iter()).map(|(&c, &m)| if c == 0 { 0 } else { c.max(m) }).collect();
    let mut out = Vec::with_capacity(cur.len());
    out.push(total - rest.iter().sum::<i32>());
    out.extend(rest);
    out
}

#[cfg(test)]
pub(crate) fn grown(cur: [i32; 5], min: [i32; 4]) -> [i32; 5] {
    let g = grown_dyn(&cur, &min);
    [g[0], g[1], g[2], g[3], g[4]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_column_widths_handle_extra_columns_and_narrow_fallback() {
        let want = [140, 100, 90, 110, 95];
        let min = [120, 80, 70, 90, 80];
        let order = column_order_dyn(false, want.len());
        let w = column_widths_dyn(900, &want, &min, 200, &order);
        assert_eq!(w.len(), 6);
        assert_eq!(w.iter().sum::<i32>(), 900);
        assert_eq!(&w[1..], &want);

        // Narrow window drops lower-priority extra columns cleanly while preserving sum == avail.
        let narrow = column_widths_dyn(420, &want, &min, 200, &order);
        assert_eq!(narrow.iter().sum::<i32>(), 420);
        assert!(narrow[0] >= 200);
    }
}
