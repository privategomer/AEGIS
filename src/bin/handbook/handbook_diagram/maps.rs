//! Placement for the architecture views. Only positions and visual roles
//! live here. Names, edges, labels and boundary membership come from Mermaid.
use super::{escape, Card, Edge, Graph, Layout, Result, Route, Shape};
use std::collections::BTreeMap;

// Reference the node IDs so that editing or reordering prose never changes routing.
type Slot = (&'static str, i32, i32, i32, &'static str);
const CONTEXT: &[Slot] = &[
    ("Owner", 102, 128, 176, "Person"),
    ("Developer", 102, 320, 176, "Person"),
    ("A", 410, 128, 168, "System"),
    ("C", 410, 320, 168, "External"),
    ("G", 718, 224, 170, "External"),
];
const CONTAINERS: &[Slot] = &[
    ("Setup", 120, 68, 194, "Process"),
    ("Session", 700, 68, 194, "Process"),
    ("Settings", 410, 68, 208, "Store"),
    ("Workspace", 410, 250, 208, "Store"),
    ("Hosted", 120, 430, 208, "External"),
    ("Git", 700, 430, 194, "Process"),
];
const COMPONENTS: &[Slot] = &[
    ("Caller", 410, 56, 190, "Client"),
    ("Engine", 315, 208, 168, "Test harness"),
    ("Local", 708, 208, 184, "Test harness"),
    ("Config", 78, 358, 132, "Module"),
    ("Actions", 235, 358, 130, "Module"),
    ("Workflow", 395, 358, 130, "Module"),
    ("Rules", 550, 358, 130, "Module"),
    ("Api", 315, 507, 178, "Interface"),
    ("File", 718, 358, 180, "Resource"),
];
const DEPLOYMENT: &[Slot] = &[
    ("Install", 148, 281, 222, "Resource"),
    ("Owner", 148, 99, 208, "Session"),
    ("Agent", 589, 99, 210, "Session"),
    ("Task", 472, 281, 196, "Resource"),
    ("Records", 702, 281, 192, "Resource"),
    ("G", 410, 487, 220, "External"),
];
const TRUST: &[Slot] = &[
    ("Owner", 115, 110, 202, "Person"),
    ("Setup", 427, 110, 176, "Process"),
    ("Scope", 115, 398, 202, "Control"),
    ("Agent", 427, 398, 176, "Session"),
    ("Reviewer", 115, 254, 202, "Person"),
    ("Host", 718, 254, 178, "External"),
];
const PULL_REQUESTS: &[Slot] = &[
    ("TaskA", 115, 60, 190, "Branch"),
    ("TaskB", 415, 60, 190, "Branch"),
    ("Milestone", 265, 227, 202, "Branch"),
    ("Solo", 700, 60, 192, "Branch"),
    ("Reviewer", 100, 423, 174, "Person"),
    ("Candidate", 410, 423, 166, "Review"),
    ("Checks", 720, 423, 170, "Service"),
    ("Human", 100, 593, 174, "Person"),
    ("Main", 410, 593, 166, "Branch"),
];

pub(super) fn layout<'a>(graph: &Graph<'a>, view: &str, direction: &str) -> Result<Layout<'a>> {
    let (title, dir, height, slots) = match view {
        "architecture-context" => ("System context", "flowchart LR", 388, CONTEXT),
        "architecture-containers" => ("Container diagram", "flowchart TB", 500, CONTAINERS),
        "architecture-components" => ("Component diagram", "flowchart TB", 567, COMPONENTS),
        "architecture-deployment" => ("Deployment diagram", "flowchart TB", 550, DEPLOYMENT),
        "architecture-trust-boundaries" => ("Trust boundaries", "flowchart LR", 464, TRUST),
        "architecture-pull-request-map" => ("Pull request map", "flowchart TB", 676, PULL_REQUESTS),
        _ => return Err(format!("provide a map layout for {view}")),
    };
    if direction != dir
        || graph.nodes.len() != slots.len()
        || graph.group.is_some()
            != matches!(
                view,
                "architecture-deployment"
                    | "architecture-trust-boundaries"
                    | "architecture-pull-request-map"
            )
    {
        return Err(format!("check direction, boundary and layout of {view}"));
    }
    let mut cards = BTreeMap::new();
    for &(id, x, y, w, role) in slots {
        let node = graph
            .nodes
            .get(id)
            .ok_or_else(|| format!("update placement of {id} in {view}"))?;
        let inside = match view {
            "architecture-deployment" => id != "G",
            "architecture-trust-boundaries" => id == "Host",
            "architecture-pull-request-map" => matches!(id, "Candidate" | "Main"),
            _ => false,
        };
        if node.shape != Shape::Action || node.grouped != inside {
            return Err(format!("check shape and membership of {id} in {view}"));
        }
        cards.insert(
            id,
            Card {
                x,
                y,
                w,
                h: 74,
                role,
            },
        );
    }
    let boundary = match (view, graph.group) {
        ("architecture-components", _) => r##"<text x="20" y="40" text-anchor="start" fill="#405d74">A → B means A uses B</text>"##.into(),
        (_, Some(group)) => {
            let (x, y, w, h, tx, ty) = if view == "architecture-deployment" {
                (5, 7, 810, 344, 26, 35)
            } else if view == "architecture-pull-request-map" {
                (305, 335, 210, 324, 339, 649)
            } else {
                (621, 70, 194, 365, 636, 405)
            };
            if group.chars().map(super::sequence::advance).sum::<u32>() > w - 16 {
                return Err(format!("shorten boundary name {group}"));
            }
            format!(r##"<g class="boundary"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" fill="#f6faf8" stroke="#56758a" stroke-dasharray="7 4" stroke-width="1.6"/><text x="{tx}" y="{ty}" font-weight="bold" fill="#405d74" text-anchor="start">{}</text></g>"##,escape(group))
        }
        _ => String::new(),
    };
    Ok(Layout {
        title,
        width: 820,
        height,
        cards,
        boundary,
    })
}

pub(super) fn route(e: &Edge, a: &Card, b: &Card) -> Route {
    let mid = ((a.x + b.x) / 2, (a.y + b.y) / 2);
    let (bends, x, y, width) = match (e.from, e.to) {
        ("Solo", "Candidate") => (vec![(700, 227)], 584, 304, 106),
        ("Milestone", "Candidate") => (vec![], 337, 315, 127),
        ("Reviewer" | "Checks" | "Human", "Candidate" | "Main") => (vec![], mid.0, mid.1, 107),
        ("Owner", "G") if a.role == "Session" => (
            vec![(296, a.y), (296, 375), (330, 375), (330, 411)],
            317,
            410,
            148,
        ),
        ("Agent", "G") => (
            vec![(338, a.y), (338, 366), (490, 366), (490, 411)],
            518,
            410,
            193,
        ),
        ("Owner", "G" | "Host") => (vec![(a.x, 32), (b.x, 32)], 410, 32, 348),
        ("A", "C") => (vec![], mid.0, mid.1, 202),
        ("A" | "C", "G") => (vec![], mid.0, mid.1, 109),
        ("Setup" | "Session", "Settings") => (vec![], mid.0, mid.1, 75),
        ("Setup" | "Session", "Workspace") => (vec![], mid.0, mid.1, 126),
        ("Agent", "Task" | "Records") => (vec![], mid.0, mid.1, 98),
        ("Git", "Hosted") | ("Reviewer", "Host") => (vec![], mid.0, mid.1, 274),
        ("Scope", "Agent") | ("Owner", "Setup") => (vec![], mid.0, mid.1, 86),
        ("Setup", "Host") | ("Agent", "Host") => (vec![], mid.0, mid.1, 108),
        _ => (vec![], mid.0, mid.1, 130),
    };
    Route {
        bends,
        label: Some((x, y, width)),
    }
}
