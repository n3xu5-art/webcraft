//! Where the node view puts each node (WC-13d2a, `docs/design.md` §19.3), from the flow alone: a pure function, so the same flow
//! is laid out the same way in every frame and nothing jumps. Saved positions come with WC-13d2b.
//!
//! The rules, in order:
//! - The trigger is in column 0, on its own.
//! - Every node a walk from the flow's start reaches is in the column of its `next` depth: the start in column 1, what it goes
//!   to in column 2, and so on (an `If`'s `then` and `else` are both one deeper, as a `ForEach`'s `each` and `done` are). A node
//!   several exits go to is in the column of the shallowest.
//! - A node nothing goes to, but whose outputs another node reads, only feeds data: it is one column left of the first node
//!   that reads it (the first by run order). When that would put it on the trigger's column, everything but the trigger moves
//!   one column right, so the trigger stays alone at the far left.
//! - A node nothing goes to and nothing reads is "not run": all of those are in a last column of their own.
//! - Within a column, rows follow run order; a node that only feeds data sits just after the node it feeds in its own column's
//!   order; the nodes not run keep the flow's order.

use std::collections::{HashMap, VecDeque};

use webcraft_model::{Flow, Input, Node};

use crate::backend_area::run_order;

/// What is placed: the trigger, or a node by id.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Who {
    Trigger,
    Node(String),
}

/// Why a node is where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum How {
    Trigger,
    /// Reached by `next` from the start.
    Reached,
    /// Only feeds data to a node that is placed.
    Feeder,
    /// Nothing goes to it and nothing reads it.
    NotRun,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub who: Who,
    pub column: usize,
    pub row: usize,
    pub how: How,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    /// Every node and the trigger, by column and then row.
    pub places: Vec<Place>,
    /// The number of columns.
    pub columns: usize,
    /// The column of the nodes not run, when there are any.
    pub not_run: Option<usize>,
}

#[cfg(test)]
impl Layout {
    pub(crate) fn of(&self, who: &Who) -> Option<&Place> {
        self.places.iter().find(|p| &p.who == who)
    }
}

/// The order a node sorts in within its column: where it runs, then 1 for a feeder, then the flow's order.
type Key = (usize, usize, usize);

/// The nodes that read an output of `id`, in the flow's order.
fn readers<'a>(flow: &'a Flow, id: &str) -> Vec<&'a Node> {
    flow.nodes.iter().filter(|n| n.wired().values().any(|i| matches!(i, Input::Wire { node, .. } if node == id))).collect()
}

pub(crate) fn layout(flow: &Flow) -> Layout {
    let (reached, rest) = run_order(flow);
    let position: HashMap<&str, usize> = flow.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();

    // The `next` depth of what the start reaches, shallowest first.
    let mut depth: HashMap<&str, usize> = HashMap::new();
    let mut queue: VecDeque<(&str, usize)> = flow.start.as_deref().map(|s| (s, 1)).into_iter().collect();
    while let Some((id, d)) = queue.pop_front() {
        if depth.contains_key(id) {
            continue;
        }
        let Some(node) = flow.node(id) else { continue };
        depth.insert(id, d);
        queue.extend(node.next.values().map(|to| (to.as_str(), d + 1)));
    }

    let mut column: HashMap<&str, i64> = HashMap::new();
    let mut key: HashMap<&str, Key> = HashMap::new();
    let mut how: HashMap<&str, How> = HashMap::new();
    for (index, node) in reached.iter().enumerate() {
        column.insert(&node.id, depth.get(node.id.as_str()).copied().unwrap_or(1) as i64);
        key.insert(&node.id, (index, 0, 0));
        how.insert(&node.id, How::Reached);
    }

    // The nodes that only feed data, until no more can be placed.
    loop {
        let mut changed = false;
        for node in &rest {
            if column.contains_key(node.id.as_str()) {
                continue;
            }
            let user = readers(flow, &node.id)
                .into_iter()
                .filter(|u| column.contains_key(u.id.as_str()))
                .min_by_key(|u| key.get(u.id.as_str()).copied().unwrap_or_default());
            if let Some(user) = user {
                let at = column.get(user.id.as_str()).copied().unwrap_or(1) - 1;
                let (run, feeding, _) = key.get(user.id.as_str()).copied().unwrap_or_default();
                column.insert(&node.id, at);
                key.insert(&node.id, (run, feeding + 1, position.get(node.id.as_str()).copied().unwrap_or_default()));
                how.insert(&node.id, How::Feeder);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // The trigger keeps column 0 to itself.
    let lowest = column.values().copied().min().unwrap_or(1);
    let shift = if lowest < 1 { 1 - lowest } else { 0 };
    let mut cells: Vec<(usize, Key, Who, How)> = vec![(0, (0, 0, 0), Who::Trigger, How::Trigger)];
    for node in &flow.nodes {
        if let Some(at) = column.get(node.id.as_str()) {
            let k = key.get(node.id.as_str()).copied().unwrap_or_default();
            let h = how.get(node.id.as_str()).copied().unwrap_or(How::Reached);
            cells.push(((*at + shift).max(0) as usize, k, Who::Node(node.id.clone()), h));
        }
    }
    let last = cells.iter().map(|c| c.0).max().unwrap_or(0);
    let unplaced: Vec<&&Node> = rest.iter().filter(|n| !column.contains_key(n.id.as_str())).collect();
    let not_run = (!unplaced.is_empty()).then_some(last + 1);
    if let Some(at) = not_run {
        for node in unplaced {
            let index = position.get(node.id.as_str()).copied().unwrap_or_default();
            cells.push((at, (0, 0, index), Who::Node(node.id.clone()), How::NotRun));
        }
    }
    cells.sort_by_key(|a| (a.0, a.1));
    let mut rows: HashMap<usize, usize> = HashMap::new();
    let places = cells
        .into_iter()
        .map(|(column, _, who, how)| {
            let row = rows.entry(column).or_insert(0);
            let place = Place { who, column, row: *row, how };
            *row += 1;
            place
        })
        .collect();
    Layout { places, columns: not_run.unwrap_or(last) + 1, not_run }
}

#[cfg(test)]
mod tests;
