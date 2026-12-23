//! CBBA-lite: a greedy sequential auction, run only by a majority of the
//! available drones that can hear each other, so that a split network can never
//! give one cell to two drones. Without a majority the cells wait.

use droneos_engine::geo::{LatLon, haversine_m};

#[derive(Clone, Copy, Debug)]
pub struct Bidder {
    pub drone: usize,
    /// End of its current bundle.
    pub from: LatLon,
    /// Length of its current bundle.
    pub queued_m: f64,
}

pub(crate) fn majority(bidders: &[Bidder], links: &[Vec<bool>]) -> Vec<Bidder> {
    let mut left = bidders.to_vec();
    while let Some(first) = left.pop() {
        let mut group = vec![first];
        let mut k = 0;
        while k < group.len() {
            let a = group[k].drone;
            let (near, far): (Vec<Bidder>, Vec<Bidder>) =
                left.iter().partition(|b| links[a][b.drone]);
            group.extend(near);
            left = far;
            k += 1;
        }
        if 2 * group.len() > bidders.len() {
            group.sort_by_key(|b| b.drone);
            return group;
        }
    }
    Vec::new()
}

/// `(cell, drone)` wins. Lowest bundle length wins each cell; `fits(drone, new
/// cells)` must accept the drone's whole bundle.
pub fn auction(
    orphans: &[usize],
    cells: &[LatLon],
    bidders: &[Bidder],
    links: &[Vec<bool>],
    fits: impl Fn(usize, &[usize]) -> bool,
) -> Vec<(usize, usize)> {
    let mut group = majority(bidders, links);
    let mut won: Vec<(usize, usize)> = Vec::new();
    let mut bids: Vec<(usize, usize)> = group
        .iter()
        .enumerate()
        .flat_map(|(g, _)| orphans.iter().map(move |&c| (c, g)))
        .collect();
    let cost = |b: &Bidder, c: usize| b.queued_m + haversine_m(b.from, cells[c]);
    while let Some(k) = (0..bids.len()).min_by(|&x, &y| {
        let at = |i: usize| cost(&group[bids[i].1], bids[i].0);
        at(x).total_cmp(&at(y))
    }) {
        let (cell, g) = bids[k];
        let drone = group[g].drone;
        let mut bundle: Vec<usize> = won.iter().filter(|w| w.1 == drone).map(|w| w.0).collect();
        bundle.push(cell);
        if !fits(drone, &bundle) {
            bids.swap_remove(k);
            continue;
        }
        won.push((cell, drone));
        group[g] = Bidder {
            drone,
            from: cells[cell],
            queued_m: cost(&group[g], cell),
        };
        bids.retain(|b| b.0 != cell);
    }
    won
}
