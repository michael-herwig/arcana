//! The layered grid shared by the plan DAG and the diagram: every node gets a
//! column (its layer) and a row. Same input, same grid.

use std::collections::{BTreeMap, BTreeSet};

/// Places `count` nodes, numbered by first appearance, on a grid of
/// `(column, row)` cells, one per node. A node's column is one past its
/// deepest dependency; a cycle is broken at its lowest-numbered node.
/// Rows follow the mean row of a node's dependencies, then node order.
pub(super) fn grid(count: usize, edges: &[(usize, usize)]) -> Vec<(u32, u32)> {
    let mut succs: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut preds: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut waiting: BTreeMap<usize, usize> = (0..count).map(|n| (n, 0)).collect();
    for &(from, to) in edges {
        if from != to && from < count && to < count {
            succs.entry(from).or_default().push(to);
            preds.entry(to).or_default().push(from);
            *waiting.entry(to).or_default() += 1;
        }
    }

    let mut ready: BTreeSet<usize> = waiting
        .iter()
        .filter(|(_, wait)| **wait == 0)
        .map(|(&n, _)| n)
        .collect();
    let mut layer: BTreeMap<usize, u32> = BTreeMap::new();
    while let Some(n) = ready.pop_first().or_else(|| waiting.keys().next().copied()) {
        waiting.remove(&n);
        let depth = preds
            .get(&n)
            .into_iter()
            .flatten()
            .filter_map(|p| layer.get(p))
            .max()
            .map_or(0, |deepest| deepest + 1);
        layer.insert(n, depth);
        for s in succs.get(&n).into_iter().flatten() {
            if let Some(wait) = waiting.get_mut(s) {
                *wait = wait.saturating_sub(1);
                if *wait == 0 {
                    ready.insert(*s);
                }
            }
        }
    }

    let mut groups: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (&n, &l) in &layer {
        groups.entry(l).or_default().push(n);
    }
    // shortcut: one barycenter pass, no crossing minimisation; upgrade when
    // dense plans show tangled edges.
    let mut row: BTreeMap<usize, u32> = BTreeMap::new();
    for members in groups.into_values() {
        let mut keyed: Vec<(u64, u64, usize)> = members
            .iter()
            .map(|&n| {
                let rows: Vec<u64> = preds
                    .get(&n)
                    .into_iter()
                    .flatten()
                    .filter_map(|p| row.get(p))
                    .map(|&r| u64::from(r))
                    .collect();
                let seen = u64::try_from(rows.len()).unwrap_or(1).max(1);
                (rows.iter().sum(), seen, n)
            })
            .collect();
        keyed.sort_by(|a, b| (a.0 * b.1).cmp(&(b.0 * a.1)).then(a.2.cmp(&b.2)));
        for (r, (_, _, n)) in keyed.iter().enumerate() {
            row.insert(*n, u32::try_from(r).unwrap_or(u32::MAX));
        }
    }

    (0..count)
        .map(|n| {
            (
                layer.get(&n).copied().unwrap_or(0),
                row.get(&n).copied().unwrap_or(0),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_follow_the_deepest_dependency() {
        // 0 -> 1 -> 3, 0 -> 2, 2 -> 3, plus a loose node 4.
        let cells = grid(5, &[(0, 1), (1, 3), (0, 2), (2, 3)]);
        assert_eq!(cells, [(0, 0), (1, 0), (1, 1), (2, 0), (0, 1)]);
    }

    #[test]
    fn a_cycle_is_broken_not_looped() {
        let cells = grid(3, &[(0, 1), (1, 2), (2, 0)]);
        assert_eq!(cells, [(0, 0), (1, 0), (2, 0)]);
    }

    #[test]
    fn self_loops_and_unknown_nodes_are_ignored() {
        assert_eq!(grid(2, &[(0, 0), (1, 9)]), [(0, 0), (0, 1)]);
        assert_eq!(grid(0, &[]), []);
    }
}
