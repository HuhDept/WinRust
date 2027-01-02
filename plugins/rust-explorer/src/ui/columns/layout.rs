//! Widths are in display order. Native subitem numbers stay stable for sorting and owner-data requests.
use super::sc;

pub(crate) type Widths = [i32; 6];
pub(crate) const PATH_ITEM: usize = 5;
pub(crate) const SEARCH_ORDER: [usize; 6] = [0, PATH_ITEM, 1, 2, 3, 4];

pub(crate) fn sort_id(item: usize) -> usize {
    if item == PATH_ITEM { crate::listing::PATH_COL } else { item }
}

pub(crate) fn path_min() -> i32 { sc(120) }

/// Search gives Path a share of Name before fitting the other columns. On narrow lists keep both
/// identifying fields ahead of Size, Date and Type. Below their combined minimum only Name remains.
pub(crate) fn browser_widths(avail: i32, want: [i32; 4], min: [i32; 4], drives: bool, paths: bool, dragged: Option<i32>) -> Widths {
    let order = column_order(drives);
    if !paths {
        let [name, date, kind, size, status] = column_widths(avail, want, min, name_floor(avail, min[order[0]]), order);
        return [name, date, kind, size, status, 0];
    }
    let reserve = path_min();
    if avail < sc(86) + reserve { return [avail, 0, 0, 0, 0, 0]; }
    let [name, date, kind, size, status] = column_widths(avail - reserve, want, min, sc(200), order);
    let shared = name + reserve;
    let path = dragged.unwrap_or(shared / 2).clamp(reserve, shared - name.min(sc(200)));
    [shared - path, path, date, kind, size, status]
}

// When a pane is open, let Name shrink before losing the entire Size column.
pub(super) fn name_floor(avail: i32, size_min: i32) -> i32 {
    (avail - size_min).clamp(sc(86), sc(200))
}

/// Which columns stay in a list too narrow for all: Size, the date, the type, the availability; of the drives the free space, the capacity, the type.
pub(super) fn column_order(drives: bool) -> [usize; 4] { if drives { [0, 2, 1, 3] } else { [2, 0, 1, 3] } }

/// Column widths for a list `avail` px wide (`want` is never below `min`): Name keeps at least `min_name` while the
/// list has that much room and takes what the other four leave; the other four keep their current widths while
/// there is room, else shrink together toward their minimums (the header and widest value they must show). In a list
/// too narrow for that a column is there with all its text or not at all, the first of `order` first, and Name takes
/// what is left. Rounding is settled so the five widths always sum to `avail`: the list never gets a
/// horizontal scrollbar.
pub(crate) fn column_widths(avail: i32, want: [i32; 4], min: [i32; 4], min_name: i32, order: [usize; 4]) -> [i32; 5] {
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
        want
    } else if room >= floor {
        let spare = sum - floor;
        let take = room - floor;
        let mut r = [0i32; 4];
        for k in 0..4 {
            r[k] = min[k] + ((want[k] - min[k]) * take + spare / 2) / spare;
        }
        // rounding can leave the four a pixel over (or under) their room: move that pixel to a column with room
        let mut diff = room - r.iter().sum::<i32>();
        while diff != 0 {
            let step = diff.signum();
            let Some(k) = (0..4).find(|&k| if step > 0 { r[k] < want[k] } else { r[k] > min[k] }) else { break };
            r[k] += step;
            diff -= step;
        }
        r
    } else {
        let mut r = [0i32; 4];
        for k in order {
            if min[k] <= room { r[k] = min[k]; room -= min[k]; }
        }
        name += room;
        r
    };
    [name, rest[0], rest[1], rest[2], rest[3]]
}

/// The first pixel that looks different after the widths went from `cur` to `next`: a name cut short changes only in front of
/// the divider, where its "…" is (`cut` px), the other columns from their left edge on.
pub(crate) fn changed_from<const N: usize>(cur: [i32; N], next: [i32; N], cut: i32) -> Option<i32> {
    let k = (0..N).find(|&k| cur[k] != next[k])?;
    Some(if k == 0 { (cur[0].min(next[0]) - cut).max(0) } else { cur[..k].iter().sum() })
}

/// Column widths after the user drags the divider right of column `k` to `target` px. A column never goes below
/// its minimum; a growing column takes the room from the columns to its right, which stop at their minimums (the
/// divider stops there); a shrinking column gives the freed room to the column right of the divider. The
/// widths keep summing to the list width. None = nothing changes.
pub(crate) fn resized<const N: usize>(cur: [i32; N], mins: [i32; N], k: usize, target: i32) -> Option<[i32; N]> {
    if k >= N - 1 { return None; }
    let old = cur[k];
    let new = target.max(mins[k]);
    if new == old { return None; }
    let mut next = cur;
    if new > old {
        let (mut need, mut taken) = (new - old, 0);
        for j in k + 1..N {
            let t = need.min(next[j] - mins[j]);
            next[j] -= t;
            need -= t;
            taken += t;
        }
        if taken == 0 { return None; } // everything to the right is at its minimum
        next[k] += taken;
    } else {
        next[k] = new;
        if mins[k + 1] == 0 { next[0] += old - new; } // a hidden last column (This PC's availability): Name gives back the room
        else { next[k + 1] += old - new; }
    }
    Some(next)
}

/// `cur` with no shown column but Name below its minimum; Name gives the room.
/// A column hidden at width 0 keeps a zero minimum: a drag must not reopen it.
pub(crate) fn grown(mut cur: Widths, mins: Widths) -> Widths {
    for j in 1..cur.len() {
        let extra = (mins[j] - cur[j]).max(0);
        cur[j] += extra;
        cur[0] -= extra;
    }
    cur
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::set_dpi;

    #[test]
    fn search_paths_share_the_name_column_without_losing_space() {
        for dpi in [96, 120, 144, 192, 240] {
            set_dpi(dpi);
            let metadata = [140, 100, 70, 90].map(sc);
            let fit = |w, paths, drag| browser_widths(w, metadata, metadata, false, paths, drag);
            let [name, date, kind, size, status, _] = fit(sc(1200), false, None);
            assert_eq!(fit(sc(1200), true, None), [name - name / 2, name / 2, date, kind, size, status]);
            assert_eq!(fit(sc(1200), true, Some(sc(450)))[1], sc(450));
            assert_eq!(fit(sc(260), true, None), [sc(260) - path_min(), path_min(), 0, 0, 0, 0]);
            for width in 1..=sc(1200) {
                for drag in [None, Some(sc(750))] {
                    let w = fit(width, true, drag);
                    assert_eq!(w.iter().sum::<i32>(), width);
                    assert!(w.iter().all(|&v| v >= 0));
                    assert_eq!(w[1] > 0, width >= sc(86) + path_min());
                }
            }
        }
        set_dpi(96);
    }
}
