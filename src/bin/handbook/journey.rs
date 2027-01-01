//! The owner's route and both development sequences share one Markdown source.
mod owner;
mod sequence;
use super::{escape, Result};
use std::{iter::Peekable, str::Lines};

struct Row<'a> {
    tag: &'a str,
    title: &'a str,
    stamp: &'a str,
    path: [&'a str; 6],
    actors: Vec<&'a str>,
    names: Vec<&'a str>,
    mer: String,
    edges: Vec<(usize, usize, bool, &'a str)>,
    note: &'a str,
    turn: usize,
}

struct Topic<'a> {
    title: &'a str,
    stage: &'a str,
    rows: [Row<'a>; 2],
}

impl Topic<'_> {
    fn description(&self) -> String {
        self.rows
            .iter()
            .map(|r| {
                format!(
                    "{} ({}). {} {}",
                    r.tag,
                    r.stamp,
                    r.title,
                    r.path.join(" → ")
                )
            })
            .collect::<Vec<_>>()
            .join(". ")
    }
}

fn next_content<'a>(lines: &mut Peekable<Lines<'a>>) -> Result<&'a str> {
    lines
        .find(|line| !line.trim().is_empty())
        .ok_or_else(|| "incomplete journey pair".into())
}

fn row<'a>(heading: &'a str, tag: &str, lines: &mut Peekable<Lines<'a>>) -> Result<Row<'a>> {
    let fields = heading
        .strip_prefix("### ")
        .unwrap_or("")
        .split(" | ")
        .collect::<Vec<_>>();
    let [side, title, stamp] = fields.as_slice() else {
        return Err(format!(
            "expected ### {tag} | Title | Status, received {heading}"
        ));
    };
    if *side != tag || title.trim().is_empty() || stamp.trim().is_empty() {
        return Err(format!(
            "expected a labeled {tag} journey, received {heading}"
        ));
    }
    let path_line = next_content(lines)?;
    let path: [&str; 6] = path_line
        .strip_prefix("**Path** ")
        .unwrap_or("")
        .split(" | ")
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| format!("{tag}: expected six path labels in {path_line}"))?;
    if path.iter().any(|p| p.trim().is_empty()) {
        return Err(format!("{tag}: empty journey path label"));
    }
    if next_content(lines)? != "```mermaid" || lines.next() != Some("sequenceDiagram") {
        return Err(format!("{tag}: expected a Mermaid sequenceDiagram"));
    }
    let mut actors = Vec::new();
    let mut names = Vec::new();
    let mut edges = Vec::new();
    let mut turn = None;
    let mut note = None;
    let mut mer = String::from("sequenceDiagram");
    loop {
        let raw = lines.next().ok_or("unclosed journey sequence")?;
        if raw == "```" {
            break;
        }
        mer.push('\n');
        mer.push_str(raw);
        let line = raw.trim();
        if note.is_some() {
            return Err(format!(
                "expected the sequence to end after its boundary note, received {line}"
            ));
        }
        if let Some(actor) = line.strip_prefix("participant ") {
            let (id, name) = actor
                .split_once(" as ")
                .ok_or_else(|| format!("expected participant ID as Name in {line}"))?;
            if id.is_empty()
                || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                || name.trim().is_empty()
                || actors.contains(&id)
                || names.contains(&name)
                || turn.is_some()
                || !edges.is_empty()
            {
                return Err(format!(
                    "declare distinct participants before the first message: {line}"
                ));
            }
            actors.push(id);
            names.push(name);
        } else if line == "%% turn" {
            if turn.replace(edges.len()).is_some() {
                return Err("multiple turning points in journey sequence".into());
            }
        } else if let Some(text) = line.strip_prefix("Note over ") {
            let (span, text) = text
                .split_once(": ")
                .ok_or_else(|| format!("invalid note {line}"))?;
            if span
                != format!(
                    "{},{}",
                    actors.first().unwrap_or(&""),
                    actors.last().unwrap_or(&"")
                )
                || text.trim().is_empty()
            {
                return Err(format!(
                    "expected boundary note over first and last participants: {line}"
                ));
            }
            note = Some(text);
        } else {
            let (route, message) = line
                .split_once(": ")
                .filter(|(_, m)| !m.trim().is_empty())
                .ok_or_else(|| format!("expected a labeled message: {line}"))?;
            let reply = route.contains("-->>");
            let (sender, receiver) = route
                .split_once(if reply { "-->>" } else { "->>" })
                .ok_or_else(|| format!("expected a directed call or reply: {route}"))?;
            let actor = |id| {
                actors
                    .iter()
                    .position(|a| *a == id)
                    .ok_or_else(|| format!("undeclared participant in {route}"))
            };
            if sender == receiver {
                return Err(format!("expected distinct participants in {route}"));
            }
            edges.push((actor(sender)?, actor(receiver)?, reply, message));
        }
    }
    if !(4..=5).contains(&actors.len()) {
        return Err(format!(
            "expected four or five journey participants, found {}",
            actors.len()
        ));
    }
    let turn = turn
        .filter(|&index| index < edges.len())
        .ok_or("place %% turn immediately before the decisive message")?;
    Ok(Row {
        tag: side,
        title,
        stamp,
        path,
        actors,
        names,
        mer,
        edges,
        note: note.ok_or("missing journey boundary note")?,
        turn,
    })
}

pub(super) fn render<'a>(
    heading: &'a str,
    title: &str,
    id: &str,
    lines: &mut Peekable<Lines<'a>>,
) -> Result<String> {
    let before = row(heading, "Before", lines)?;
    let after = row(next_content(lines)?, "After", lines)?;
    if before.actors != after.actors || before.names != after.names {
        return Err("both sequences must declare the same participants in the same order".into());
    }
    let topic = Topic {
        title,
        stage: "Journey",
        rows: [before, after],
    };
    let owner = format!(
        "{}{}",
        owner::draw(&topic, false),
        owner::draw(&topic, true)
    );
    let mut html = format!(
        r#"<div class="paired-journey"><figure class="owner-pair"><figcaption>Your view · Before and after</figcaption>{}<div class="canvas" role="region" tabindex="0" aria-label="Before and after journey" style="--natural:1240px">{owner}</div><details><summary>Text description and symbol key</summary><p>{}</p><p>Circles mark your actions. Squares mark tool actions. The octagon marks friction and the shield marks the safeguard. Arrows lead to the outcome.</p></details></figure><details class="development-pair"><summary>Developer view · Compare the exchanges</summary><p>Read down each sequence. Solid arrows show requests and dashed arrows show replies. The highlighted exchange explains the turning point in your view.</p>"#,
        resize(id, "owner"),
        escape(&topic.description())
    );
    for (index, side) in topic.rows.iter().enumerate() {
        let (svg, transcript) = sequence::draw(&topic, index);
        let width = if side.names.len() == 5 { 1244 } else { 1000 };
        html.push_str(&format!(r#"<figure class="journey-sequence"><figcaption>{} · {} · {}</figcaption>{}<div class="canvas" role="region" tabindex="0" aria-label="{} sequence" style="--natural:{width}px">{svg}</div><details><summary>Text description</summary>{transcript}</details></figure>"#, side.tag, escape(side.stamp), escape(side.title), resize(id, side.tag), side.tag));
    }
    Ok(html + "</details></div>")
}

fn resize(id: &str, side: &str) -> String {
    format!(
        r#"<input type="checkbox" id="{id}-{side}-size" class="resize" aria-label="Enlarge {side} view"><label for="{id}-{side}-size"><span>Enlarge</span><span>Fit to width</span></label>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const BEFORE: &str = "### Before | Review the request | Illustrative risk";
    const ROW: &str = "**Path** Ask | Check | Read only | Pause | Held | Review needed\n```mermaid\nsequenceDiagram\nparticipant Y as You\nparticipant A as Agent\nparticipant H as Host\nparticipant W as Worktree\nY->>A: Request\n%% turn\nH-->>A: Read only\nNote over Y,W: Work is preserved\n```";
    fn pair(after: &str) -> String {
        format!("{ROW}\n### After | Review the grant | Target\n{after}")
    }

    #[test]
    fn owner_paths_and_both_directed_sequences_survive_rendering() {
        let source = pair(&ROW.replace("Read only", "Write granted"));
        let output = render(BEFORE, "Review", "review", &mut source.lines().peekable()).unwrap();
        let (owner, developer) = output.split_once("Developer view").unwrap();
        for layout in ["wide", "phone"] {
            let drawing = owner
                .split_once(&format!("map {layout}"))
                .unwrap()
                .1
                .split_once("</svg>")
                .unwrap()
                .0;
            assert_eq!(drawing.matches("class=\"transfer\"").count(), 8);
            assert_eq!(drawing.matches("class=\"outcome\"").count(), 2);
            assert!(drawing.contains("symbol worker hold"));
            assert!(drawing.contains("symbol worker safe"));
        }
        let figures = developer
            .split("<figure class=\"journey-sequence\">")
            .skip(1)
            .collect::<Vec<_>>();
        assert_eq!(figures.len(), 2);
        for (figure, label) in figures.iter().zip(["Read only", "Write granted"]) {
            let (svg, transcript) = figure.split_once("</svg>").unwrap();
            assert_eq!(svg.matches("class=\"life\"").count(), 4);
            let (_, decisive) = svg.split_once("data-route=\"21\" data-row=\"1\"").unwrap();
            assert!(decisive.contains(&format!(">{label}</text>")));
            assert!(decisive.contains("d=\"M622 295H382\""));
            assert!(decisive.contains("stroke-dasharray=\"7 5\""));
            assert!(decisive.contains("d=\"M393 288 L378 295 L393 302Z\""));
            assert!(transcript.contains(&format!("Host replies to Agent · {label}")));
            assert!(transcript.contains("Mermaid source"));
        }
    }

    #[test]
    fn mismatched_actors_missing_turn_and_malformed_paths_are_rejected() {
        for (from, to) in [
            ("participant A as Agent", "participant A as Other"),
            ("participant H as Host", "participant A as Host"),
            ("H-->>A:", "X-->>A:"),
            ("H-->>A:", "H-->>H:"),
            ("%% turn\n", ""),
            ("%% turn\n", "%% turn\n%% turn\n"),
            ("%% turn\nH-->>A: Read only", "H-->>A: Read only\n%% turn"),
            ("Ask | Check", "Ask"),
            ("Ask | Check", "Ask | "),
            ("Note over Y,W", "Note over Y,X"),
            ("Note over Y,W: Work is preserved", ""),
        ] {
            let source = pair(&ROW.replace(from, to));
            assert!(
                render(BEFORE, "Review", "review", &mut source.lines().peekable()).is_err(),
                "{from} → {to}"
            );
        }
    }
}
