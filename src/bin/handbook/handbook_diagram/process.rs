//! The first outcome continues down the page. Lay the other outcome beside it,
//! including terminal branches, joins and retries. Reject unplaceable branches.
use super::{Card, Graph, Layout, Result, Route, Shape};
use std::collections::BTreeMap;

const SPINE: i32 = 232;
const SIDE: i32 = 648;

fn card(x: i32, y: i32, shape: Shape) -> Card {
    let (w, h) = match shape {
        Shape::Terminal => (242, 44),
        Shape::Action => (270, 64),
        Shape::Decision => (296, 100),
    };
    Card {
        x,
        y,
        w,
        h,
        role: "",
    }
}

pub(super) fn layout<'a>(g: &Graph<'a>) -> Result<Layout<'a>> {
    let outgoing = |id: &str| g.edges.iter().filter(|e| e.from == id).collect::<Vec<_>>();
    let mut roots = Vec::new();
    for (&id, n) in &g.nodes {
        let initial = !g.edges.iter().any(|e| e.to == id);
        if initial {
            roots.push(id);
        }
        let exits = outgoing(id);
        let valid = match n.shape {
            Shape::Terminal => exits.len() == usize::from(initial),
            Shape::Action => exits.len() == 1,
            Shape::Decision => {
                exits.len() == 2
                    && exits.iter().all(|e| !e.label.trim().is_empty())
                    && exits[0].label != exits[1].label
            }
        };
        if !valid || (initial && n.shape != Shape::Terminal) {
            return Err(format!("check {id}: use rounded terminals, one exit per action and two labeled outcomes per decision"));
        }
    }
    if roots.len() != 1 || g.group.is_some() {
        return Err("use one start terminal and no subgraphs in a process".into());
    }
    let mut cards = BTreeMap::new();
    let mut next = roots[0];
    let mut top = 14;
    let mut branches = Vec::new();
    loop {
        let mut node = card(SPINE, 0, g.nodes[next].shape);
        node.y = top + node.h / 2;
        top += node.h;
        if cards.insert(next, node).is_some() {
            return Err("first outcome must reach an end terminal".into());
        }
        let edges = outgoing(next);
        let Some(first) = edges.first() else { break };
        if let Some(second) = edges.get(1) {
            branches.push(*second);
        }
        top += if first.label.is_empty() { 32 } else { 54 };
        next = first.to;
    }
    for edge in branches {
        let mut id = edge.to;
        let mut y = cards[edge.from].y;
        let mut path = std::collections::BTreeSet::new();
        loop {
            if !path.insert(id) {
                return Err(format!("branch loops without reaching an outcome at {id}"));
            }
            if cards.contains_key(id) {
                break;
            }
            let shape = g.nodes[id].shape;
            if shape == Shape::Decision {
                return Err(format!("keep decision {id} on the main path"));
            }
            let node = card(SIDE, y, shape);
            if cards
                .values()
                .any(|c| c.x == SIDE && (c.y - y).abs() < (node.h + c.h) / 2 + 18)
            {
                return Err(format!("branches overlap at {id}, rearrange the outcomes"));
            }
            top = top.max(y + node.h / 2);
            cards.insert(id, node);
            let edges = outgoing(id);
            let Some(next) = edges.first() else { break };
            id = next.to;
            y += 100;
        }
    }
    if cards.len() != g.nodes.len() {
        return Err("unreachable process nodes".into());
    }
    Ok(Layout {
        title: "Flowchart",
        width: 804,
        height: (top + 14) as u32,
        cards,
        boundary: String::new(),
    })
}

pub(super) fn route(a: &Card, b: &Card, alternate: bool, layout: &Layout) -> Route {
    if alternate && b.x == SPINE {
        // Leave the main path clear for the next action and its label.
        let occupied = layout
            .cards
            .values()
            .any(|c| c.x == SIDE && c.y + c.h / 2 >= a.y && c.y - c.h / 2 <= b.y);
        let lane = if b.y > a.y && !occupied { SIDE } else { 22 };
        let x = if lane == SIDE { 512 } else { 56 };
        return Route {
            bends: vec![(lane, a.y), (lane, b.y)],
            label: Some((x, a.y, if lane == SIDE { 180 } else { 58 })),
        };
    }
    if a.x != b.x {
        let label = Some(((a.x + b.x) / 2, a.y, 118));
        let bends = if a.y == b.y {
            vec![]
        } else if a.x == SIDE {
            vec![(SIDE, b.y)]
        } else {
            vec![(SIDE, a.y)]
        };
        return Route { bends, label };
    }
    Route {
        bends: vec![],
        label: Some((a.x, (a.y + a.h / 2 + b.y - b.h / 2) / 2, 180)),
    }
}
