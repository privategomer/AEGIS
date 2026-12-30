//! Read the Mermaid forms used by the handbook as accessible relationship and sequence lists.
use super::{escape, Result};
use std::collections::BTreeMap;

type Nodes<'a> = BTreeMap<&'a str, String>;

fn node<'a>(token: &'a str, nodes: &mut Nodes<'a>) -> Result<String> {
    let token = token.trim();
    let split = token.find(['[', '{']).unwrap_or(token.len());
    let (id, shape) = token.split_at(split);
    if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return Err(format!("invalid node {token}"));
    }
    if !shape.is_empty() {
        let (label, class) =
            if let Some(label) = shape.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                (label, "node")
            } else if let Some(label) = shape.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                (label, "node decision")
            } else {
                return Err(format!("unsupported node shape {shape}"));
            };
        let label = label
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(label);
        nodes.insert(
            id,
            format!("<span class=\"{class}\">{}</span>", escape(label)),
        );
    }
    nodes
        .get(id)
        .cloned()
        .ok_or_else(|| format!("unknown node {id}"))
}

fn flow(lines: &[&str]) -> Result<String> {
    let mut out = String::from("<ul>");
    let mut nodes = Nodes::new();
    let mut grouped = false;
    for &line in lines {
        if let Some(group) = line.strip_prefix("subgraph ") {
            if grouped {
                return Err("nested subgraph".into());
            }
            out.push_str(&format!("<li>{}<ul>", node(group, &mut nodes)?));
            grouped = true;
        } else if line == "end" && grouped {
            out.push_str("</ul></li>");
            grouped = false;
        } else if let Some((source, tail)) = line.split_once("-->") {
            let (label, dest) = match tail.trim().strip_prefix('|') {
                Some(t) => t.split_once('|').ok_or("unclosed relationship label")?,
                None => ("", tail),
            };
            let from = node(source, &mut nodes)?;
            let to = node(dest, &mut nodes)?;
            out.push_str(&format!(
                "<li>{from}<span class=\"arrow\">{} →</span>{to}</li>",
                escape(label)
            ));
        } else {
            out.push_str(&format!("<li>{}</li>", node(line, &mut nodes)?));
        }
    }
    if grouped {
        return Err("unclosed subgraph".into());
    }
    Ok(out + "</ul>")
}

fn sequence(lines: &[&str]) -> Result<String> {
    let mut names = BTreeMap::new();
    let mut out = String::from("<ol>");
    let mut alternative = false;
    for &line in lines {
        if let Some(part) = line.strip_prefix("participant ") {
            let (id, label) = part
                .split_once(" as ")
                .ok_or("participant needs an alias")?;
            names.insert(id, escape(label));
        } else if let Some(label) = line.strip_prefix("alt ") {
            if alternative {
                return Err("nested alternative".into());
            }
            alternative = true;
            out.push_str(&format!("<li><strong>{}</strong><ol>", escape(label)));
        } else if let Some(label) = line.strip_prefix("else ") {
            if !alternative {
                return Err("unmatched else".into());
            }
            out.push_str(&format!(
                "</ol></li><li><strong>{}</strong><ol>",
                escape(label)
            ));
        } else if line == "end" && alternative {
            alternative = false;
            out.push_str("</ol></li>");
        } else {
            let (route, message) = line
                .split_once(": ")
                .ok_or_else(|| format!("unsupported sequence line {line}"))?;
            let name = |id: &str| {
                names
                    .get(id)
                    .ok_or_else(|| format!("unknown participant {id}"))
            };
            if let Some(parties) = route.strip_prefix("Note over ") {
                let parties = parties.split(',').map(name).collect::<Result<Vec<_>>>()?;
                let names = parties
                    .into_iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" and ");
                out.push_str(&format!(
                    "<li class=\"note\">{names} · {}</li>",
                    escape(message)
                ));
            } else {
                let (from, to, arrow) = if let Some((from, to)) = route.split_once("-->>") {
                    (from, to, "⇢")
                } else {
                    let (from, to) = route
                        .split_once("->>")
                        .ok_or("unsupported sequence arrow")?;
                    (from, to, "→")
                };
                out.push_str(&format!("<li><span class=\"node\">{}</span><span class=\"arrow\">{arrow}</span><span class=\"node\">{}</span> {}</li>",name(from)?,name(to)?,escape(message)));
            }
        }
    }
    if alternative {
        return Err("unclosed alternative".into());
    }
    Ok(out + "</ol>")
}

pub(super) fn render(source: &[&str]) -> Result<String> {
    let lines: Vec<_> = source
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let (kind, lines) = lines.split_first().ok_or("empty Mermaid diagram")?;
    let (label, body) = match *kind {
        "flowchart LR" | "flowchart TB" | "flowchart TD" => ("Flowchart", flow(lines)?),
        "sequenceDiagram" => ("Sequence diagram", sequence(lines)?),
        _ => return Err(format!("unsupported Mermaid diagram {kind}")),
    };
    Ok(format!("<figure><figcaption><strong>{label}</strong></figcaption>{body}<details><summary>Mermaid source</summary><pre><code>{}</code></pre></details></figure>",escape(&source.join("\n"))))
}
