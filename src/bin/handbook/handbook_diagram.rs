//! Parse the Mermaid subset shared by the source chapters and offline SVGs.
//! The text transcript and the drawing must describe the same graph.
mod maps;
mod process;

use super::{escape, sequence, Result};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Shape {
    Action,
    Decision,
    Terminal,
}

struct Node<'a> {
    label: &'a str,
    shape: Shape,
    grouped: bool,
}

struct Edge<'a> {
    from: &'a str,
    to: &'a str,
    label: &'a str,
}

#[derive(Default)]
struct Graph<'a> {
    nodes: BTreeMap<&'a str, Node<'a>>,
    edges: Vec<Edge<'a>>,
    group: Option<&'a str>,
}

impl<'a> Graph<'a> {
    fn node(&mut self, token: &'a str, grouped: bool) -> Result<&'a str> {
        let token = token.trim();
        let (id, shape) = token.split_at(token.find(['[', '{', '(']).unwrap_or(token.len()));
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(format!("invalid node {token}"));
        }
        if shape.is_empty() {
            return self
                .nodes
                .contains_key(id)
                .then_some(id)
                .ok_or_else(|| format!("unknown node {id}"));
        }
        let (kind, label) = [
            (Shape::Terminal, "([", "])"),
            (Shape::Decision, "{", "}"),
            (Shape::Action, "[", "]"),
        ]
        .into_iter()
        .find_map(|(kind, start, end)| Some((kind, shape.strip_prefix(start)?.strip_suffix(end)?)))
        .ok_or_else(|| format!("unsupported node {token}"))?;
        let label = label
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(label);
        if label.trim().is_empty()
            || label.contains(['[', ']', '{', '}', '"'])
            || self.nodes.contains_key(id)
        {
            return Err(format!("expected one nonempty label for {id}"));
        }
        self.nodes.insert(
            id,
            Node {
                label,
                shape: kind,
                grouped,
            },
        );
        Ok(id)
    }

    fn parse(lines: &[&'a str]) -> Result<Self> {
        let mut graph = Self::default();
        let mut grouped = false;
        let mut group_id = None;
        for &line in lines {
            if let Some(group) = line.strip_prefix("subgraph ") {
                if graph.group.is_some() {
                    return Err("only one map boundary is supported".into());
                }
                if !group.contains('[') || group.contains(['(', '{']) {
                    return Err(format!("provide a name for boundary {group}"));
                }
                let id = graph.node(group, false)?;
                group_id = Some(id);
                graph.group = Some(graph.nodes.remove(id).unwrap().label);
                grouped = true;
            } else if line == "end" && grouped {
                grouped = false;
            } else if let Some((source, tail)) = line.split_once("-->") {
                let (label, dest) = match tail.trim().strip_prefix('|') {
                    Some(t) => t.split_once('|').ok_or("unclosed relationship label")?,
                    None => ("", tail),
                };
                let label = label.trim();
                if tail.trim().starts_with('|') && label.is_empty() {
                    return Err(format!("empty relationship label in {line}"));
                }
                let from = graph.node(source, grouped)?;
                let to = graph.node(dest, grouped)?;
                if from == to || graph.edges.iter().any(|e| e.from == from && e.to == to) {
                    return Err(format!(
                        "unsupported or duplicate connection {from} to {to}"
                    ));
                }
                graph.edges.push(Edge { from, to, label });
            } else {
                graph.node(line, grouped)?;
            }
        }
        if group_id.is_some_and(|id| graph.nodes.contains_key(id)) {
            return Err("a boundary and a node cannot share an ID".into());
        }
        if grouped
            || graph.edges.is_empty()
            || graph
                .nodes
                .keys()
                .any(|id| !graph.edges.iter().any(|e| e.from == *id || e.to == *id))
        {
            return Err("expected connected nodes and a closed boundary".into());
        }
        Ok(graph)
    }

    fn transcript(&self) -> String {
        let mut out = String::new();
        if let Some(group) = self.group {
            let members = self
                .nodes
                .values()
                .filter(|n| n.grouped)
                .map(|n| escape(n.label))
                .collect::<Vec<_>>();
            out.push_str(&format!(
                "<p>{} contains {}</p>",
                escape(group),
                members.join(", ")
            ));
        }
        out.push_str("<ul>");
        for edge in &self.edges {
            let label = if edge.label.is_empty() {
                String::new()
            } else {
                format!(" ({})", escape(edge.label))
            };
            out.push_str(&format!(
                "<li>{}{label} → {}</li>",
                escape(self.nodes[edge.from].label),
                escape(self.nodes[edge.to].label)
            ));
        }
        out + "</ul>"
    }
}

type Point = (i32, i32);

struct Card {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    role: &'static str,
}

impl Card {
    fn center(&self) -> Point {
        (self.x, self.y)
    }

    // End each arrow at the outline, including the sloped edges of a diamond.
    fn port(&self, toward: Point, shape: Shape) -> Point {
        let (dx, dy) = (f64::from(toward.0 - self.x), f64::from(toward.1 - self.y));
        let (a, b) = (
            2.0 * dx.abs() / f64::from(self.w),
            2.0 * dy.abs() / f64::from(self.h),
        );
        let scale = if shape == Shape::Decision {
            a + b
        } else {
            a.max(b)
        };
        (
            self.x + (dx / scale).round() as i32,
            self.y + (dy / scale).round() as i32,
        )
    }

    fn draw(&self, node: &Node, id: &str) -> Result<String> {
        let Self { x, y, w, h, role } = *self;
        let (left, top) = (x - w / 2, y - h / 2);
        let (class, bg, stroke, fg) = match node.shape {
            Shape::Terminal => ("terminal", "#175b4b", "#175b4b", "#ffffff"),
            Shape::Decision => ("decision", "#fff4d6", "#a05b1f", "#713b0e"),
            Shape::Action => match role {
                "Person" | "Session" => ("actor", "#e1f4ed", "#236e61", "#143f34"),
                "External" | "Store" | "Resource" => ("resource", "#edf4fa", "#56758a", "#284760"),
                "System" | "Interface" => ("system", "#175b4b", "#175b4b", "#ffffff"),
                _ => ("action", "#ffffff", "#508478", "#193b35"),
            },
        };
        let mut out = format!(r#"<g class="vertex {class}" data-node="{id}">"#);
        let paint = format!(r#"fill="{bg}" stroke="{stroke}" stroke-width="1.7""#);
        if node.shape == Shape::Decision {
            out.push_str(&format!(
                r#"<polygon points="{x},{top} {},{y} {x},{} {left},{y}" {paint}/>"#,
                left + w,
                top + h
            ));
        } else {
            let rx = if node.shape == Shape::Terminal {
                h / 2
            } else {
                8
            };
            out.push_str(&format!(
                r#"<rect x="{left}" y="{top}" width="{w}" height="{h}" rx="{rx}" {paint}/>"#
            ));
        }
        if !role.is_empty() {
            out.push_str(&format!(r#"<text x="{x}" y="{}" font-size="11" letter-spacing="1.3" fill="{fg}" font-weight="bold">{}</text>"#,top+19,role.to_uppercase()));
        }
        let max = if node.shape == Shape::Decision {
            w * 3 / 5
        } else {
            w - 24
        };
        let rows = sequence::wrap(node.label, max as u32);
        let offset = if role.is_empty() { 0 } else { 10 };
        let allowed = if node.shape == Shape::Decision {
            2
        } else {
            (h - 2 * offset - 6) / 18
        };
        if rows.len() as i32 > allowed {
            return Err(format!(
                "shorten the label or enlarge the box for {id} ({})",
                node.label
            ));
        }
        let mut baseline = y + offset + 5 - 9 * (rows.len() as i32 - 1);
        for line in rows {
            out.push_str(&format!(
                r#"<text x="{x}" y="{baseline}" fill="{fg}">{}</text>"#,
                escape(&line)
            ));
            baseline += 18;
        }
        Ok(out + "</g>")
    }
}

#[derive(Default)]
struct Route {
    bends: Vec<Point>,
    // Label center and wrap width. Draw a white gap behind the text.
    label: Option<(i32, i32, u32)>,
}

struct Layout<'a> {
    title: &'static str,
    width: u32,
    height: u32,
    cards: BTreeMap<&'a str, Card>,
    boundary: String,
}

impl Layout<'_> {
    fn draw(&self, graph: &Graph, prefix: &str, process: bool) -> Result<String> {
        let mut svg = format!(
            r##"<defs><marker id="{prefix}-tip" viewBox="0 0 10 10" refX="10" refY="5" markerWidth="10" markerHeight="10" orient="auto" markerUnits="userSpaceOnUse"><path d="M0 0 L10 5 L0 10 Z" fill="#236e61"/></marker></defs><g text-anchor="middle" font-size="14" font-family="'DejaVu Sans', sans-serif">{}"##,
            self.boundary
        );
        let mut labels = String::new();
        for e in &graph.edges {
            let (a, b) = (&self.cards[e.from], &self.cards[e.to]);
            let route = if process {
                let alternate = graph
                    .edges
                    .iter()
                    .find(|other| other.from == e.from)
                    .is_some_and(|first| first.to != e.to);
                process::route(a, b, alternate, self)
            } else {
                maps::route(e, a, b)
            };
            let start = a.port(
                route.bends.first().copied().unwrap_or(b.center()),
                graph.nodes[e.from].shape,
            );
            let end = b.port(
                route.bends.last().copied().unwrap_or(a.center()),
                graph.nodes[e.to].shape,
            );
            let mut path = format!("M{} {}", start.0, start.1);
            for (x, y) in route.bends {
                path.push_str(&format!(" L{x} {y}"));
            }
            path.push_str(&format!(" L{} {}", end.0, end.1));
            svg.push_str(&format!(r##"<path class="connector" data-from="{}" data-to="{}" d="{path}" fill="none" stroke="#236e61" stroke-width="2" stroke-linejoin="round" marker-end="url(#{prefix}-tip)"/>"##,e.from,e.to));
            if !e.label.is_empty() {
                let (x, y, limit) = route
                    .label
                    .unwrap_or(((a.x + b.x) / 2, (a.y + b.y) / 2, 112));
                let rows = sequence::wrap(e.label, limit);
                if rows.len() > if process { 2 } else { 3 } {
                    return Err(format!(
                        "shorten label from {} to {} ({})",
                        e.from, e.to, e.label
                    ));
                }
                let mut baseline = y + 5 - 9 * (rows.len() as i32 - 1);
                labels.push_str(r##"<g class="edge-label" fill="#194e43" stroke="white" stroke-width="7" stroke-linejoin="round" paint-order="stroke">"##);
                if rows.len() > 1 {
                    // A halo alone leaves the connector visible between lines.
                    let width = rows
                        .iter()
                        .map(|r| r.chars().map(sequence::advance).sum::<u32>())
                        .max()
                        .unwrap() as i32;
                    let height = rows.len() as i32 * 18;
                    labels.push_str(&format!(r#"<rect x="{}" y="{}" width="{width}" height="{height}" fill="white" stroke="none"/>"#, x-width/2, y-height/2));
                }
                for line in rows {
                    labels.push_str(&format!(
                        r#"<text x="{x}" y="{baseline}">{}</text>"#,
                        escape(&line)
                    ));
                    baseline += 18;
                }
                labels.push_str("</g>");
            }
        }
        svg.push_str(&labels);
        for (id, node) in &graph.nodes {
            svg.push_str(&self.cards[id].draw(node, id)?);
        }
        Ok(svg + "</g>")
    }
}

pub(super) fn render(source: &[&str], prefix: &str) -> Result<String> {
    let lines: Vec<_> = source
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let (kind, lines) = lines.split_first().ok_or("empty Mermaid diagram")?;
    let (title, (w, h, svg, transcript)) = match *kind {
        "sequenceDiagram" => ("Sequence diagram", sequence::render(lines, prefix)?),
        "flowchart LR" | "flowchart TB" | "flowchart TD" => {
            let graph = Graph::parse(lines)?;
            let process = *kind == "flowchart TD";
            let layout = if process {
                process::layout(&graph)?
            } else {
                maps::layout(&graph, prefix, kind)?
            };
            let svg = layout.draw(&graph, prefix, process)?;
            (
                layout.title,
                (layout.width, layout.height, svg, graph.transcript()),
            )
        }
        _ => return Err(format!("unsupported Mermaid diagram {kind}")),
    };
    let description = escape(&prefix.replace('-', " "));
    Ok(format!(
        r#"<figure>
<figcaption>{title}</figcaption>
<input type="checkbox" id="{prefix}-size" class="resize" aria-label="Enlarge {description} graphic"><label for="{prefix}-size"><span>Enlarge</span><span>Fit to width</span></label>
<div class="canvas" tabindex="0" role="region" aria-label="{description} graphic" style="--natural: {w}px">
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img" aria-labelledby="{prefix}-title"><title id="{prefix}-title">{title} · {description}</title>{svg}</svg>
</div>
<details><summary>Text description</summary>{transcript}</details>
<details><summary>Mermaid source</summary><pre><code>{}</code></pre></details></figure>"#,
        escape(&source.join("\n"))
    ))
}
