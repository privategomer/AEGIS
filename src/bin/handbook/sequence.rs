//! Lay out the handbook's Mermaid sequences in declaration and event order.
use super::{escape, Result};

const LINE: u32 = 18;

// Conservative advances at 14 px. Split long identifiers too, so a new label
// cannot run across an adjacent column or past the edge of a note.
pub(super) fn advance(c: char) -> u32 {
    match c {
        'i' | 'j' | 'l' | 'I' | '.' | ',' | ' ' | ':' => 5,
        'r' | 't' | 'f' | 's' | '(' | ')' => 8,
        'm' | 'w' | 'M' | 'W' => 15,
        'a'..='z' | '0'..='9' => 9,
        'A'..='Z' => 12,
        _ => 16,
    }
}

pub(super) fn wrap(label: &str, available: u32) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = String::new();
    let mut width = 0;
    for word in label.split_whitespace() {
        if !row.is_empty() {
            if width + 5 + word.chars().map(advance).sum::<u32>() > available {
                rows.push(std::mem::take(&mut row));
                width = 0;
            } else {
                row.push(' ');
                width += 5;
            }
        }
        for c in word.chars() {
            if width + advance(c) > available {
                rows.push(std::mem::take(&mut row));
                width = 0;
            }
            row.push(c);
            width += advance(c);
        }
    }
    rows.push(row);
    rows
}

fn text(svg: &mut String, rows: &[String], x: u32, top: u32) {
    for (i, row) in rows.iter().enumerate() {
        let y = top + 14 + i as u32 * LINE;
        svg.push_str(&format!(r#"<text x="{x}" y="{y}">{}</text>"#, escape(row)));
    }
}

struct Participant<'a> {
    id: &'a str,
    name: String,
    x: u32,
    rows: Vec<String>,
}

fn participants<'a>(declarations: &[&'a str]) -> Result<(u32, Vec<Participant<'a>>)> {
    let step = match declarations.len() {
        0 | 1 => return Err("declare at least two sequence participants".into()),
        2 => 280,
        3 => 260,
        _ => 212,
    };
    let mut people: Vec<Participant> = Vec::new();
    for (i, line) in declarations.iter().enumerate() {
        let (id, name) = line["participant ".len()..]
            .split_once(" as ")
            .ok_or_else(|| format!("use participant ID as Name in {line}"))?;
        if id.is_empty()
            || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || name.trim().is_empty()
            || people.iter().any(|p| p.id == id)
        {
            return Err(format!(
                "expected a unique participant ID and name in {line}"
            ));
        }
        people.push(Participant {
            id,
            name: escape(name),
            x: step * i as u32 + step / 2,
            rows: wrap(name, (step - 40) * 4 / 5),
        });
    }
    Ok((step, people))
}

fn headers(people: &[Participant], step: u32, bottom: u32, end: u32) -> String {
    let mut svg = String::new();
    for p in people {
        let x = p.x;
        let left = x - step / 2 + 14;
        let width = step - 28;
        let height = bottom - 8;
        svg.push_str(&format!(r##"<line class="lifeline" x1="{x}" x2="{x}" y1="{bottom}" y2="{end}" stroke="#627c8d" stroke-width="1.5" stroke-dasharray="6 5"/>
<g class="participant" font-weight="bold"><rect x="{left}" y="8" width="{width}" height="{height}" rx="5" fill="#e1f4ed" stroke="#236e61" stroke-width="1.5"/>"##));
        text(
            &mut svg,
            &p.rows,
            x,
            8 + (height - p.rows.len() as u32 * LINE) / 2,
        );
        svg.push_str("</g>");
    }
    svg
}

fn message(svg: &mut String, from: u32, to: u32, reply: bool, label: &str, top: u32) -> u32 {
    let rows = wrap(label, from.abs_diff(to) - 24);
    let y = top + LINE * rows.len() as u32 + 8;
    let base = if from < to { to - 11 } else { to + 11 };
    let (class, color, style, fill) = if reply {
        (
            "message reply",
            "#405d74",
            r#"stroke-dasharray="7 4""#,
            "none",
        )
    } else {
        ("message", "#236e61", "", "#236e61")
    };
    // The white halo interrupts intervening lifelines only under the label.
    svg.push_str(&format!(r##"<g class="{class}"><g stroke="white" stroke-width="5" stroke-linejoin="round" paint-order="stroke">"##));
    text(svg, &rows, (from + to) / 2, top);
    svg.push_str(&format!(r#"</g><g stroke="{color}" stroke-width="2"><line x1="{from}" y1="{y}" x2="{to}" y2="{y}" {style}/><path d="M{base} {} L{to} {y} L{base} {}" fill="{fill}"/></g></g>"#, y - 6, y + 6));
    y + 16
}

fn note(svg: &mut String, from: u32, to: u32, label: &str, top: u32) -> u32 {
    let left = from.min(to) - 74;
    let width = from.abs_diff(to) + 148;
    let rows = wrap(label, width - 42);
    let height = LINE * rows.len() as u32 + 16;
    let right = left + width;
    let bottom = top + height;
    svg.push_str(&format!(r##"<g class="note"><path d="M{left} {top} H{} l14 14 V{bottom} H{left} Z M{} {top} v14 h14" fill="#fff4d6" stroke="#925121"/>"##, right - 14, right - 14));
    text(svg, &rows, (from + to) / 2, top + 8);
    svg.push_str("</g>");
    bottom + 12
}

fn guard(svg: &mut String, width: u32, label: &str, top: u32, first: bool) -> u32 {
    let rows = wrap(&format!("[{label}]"), width - 100);
    let height = LINE * rows.len() as u32 + 10;
    let tab = if first { "alt" } else { "else" };
    let dash = if first {
        ""
    } else {
        r#"stroke-dasharray="6 4""#
    };
    svg.push_str(&format!(
        r##"<rect x="5" y="{top}" width="{}" height="{height}" fill="#edf4fa"/>
<path d="M5 {top} H{}" stroke="#405d74" {dash}/>
<path d="M5 {top} h56 v19 l-9 9 H5 Z" fill="#405d74"/>
<text x="32" y="{}" fill="white" font-weight="bold">{tab}</text>"##,
        width - 10,
        width - 5,
        top + 19
    ));
    text(svg, &rows, width / 2 + 28, top + 5);
    top + height + 9
}

pub(super) fn render(lines: &[&str], _prefix: &str) -> Result<(u32, u32, String, String)> {
    let count = lines
        .iter()
        .take_while(|s| s.starts_with("participant "))
        .count();
    let (step, people) = participants(&lines[..count])?;
    let width = step * count as u32;
    let bottom = 28 + LINE * people.iter().map(|p| p.rows.len()).max().unwrap_or(1) as u32;
    let person = |id: &str| {
        people
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| format!("declare sequence participant {id} before use"))
    };
    let mut events = String::new();
    let mut list = String::from("<ol>");
    let mut y = bottom + 12;
    let mut alternative = None;
    let mut messages = 0;
    for &line in &lines[count..] {
        if let Some(label) = line
            .strip_prefix("alt ")
            .or_else(|| line.strip_prefix("else "))
        {
            let first = line.starts_with("alt ");
            if label.trim().is_empty() {
                return Err(format!("invalid sequence branch {line}"));
            }
            let start = match (first, alternative) {
                (true, None) => {
                    events.push_str(r#"<g class="alternative">"#);
                    y
                }
                (false, Some((start, before))) if messages > before => {
                    list.push_str("</ol></li>");
                    start
                }
                _ => return Err(format!("invalid sequence branch {line}")),
            };
            alternative = Some((start, messages));
            y = guard(&mut events, width, label, y, first);
            list.push_str(&format!("<li><strong>{}</strong><ol>", escape(label)));
        } else if line == "end" {
            let (start, before) = alternative.take().ok_or("unmatched sequence end")?;
            if before == messages {
                return Err("sequence branch needs a message".into());
            }
            events.push_str(&format!(r##"<rect x="5" y="{start}" width="{}" height="{}" stroke="#405d74" fill="none"/></g>"##, width - 10, y - start));
            list.push_str("</ol></li>");
            y += 12;
        } else {
            let (route, label) = line
                .split_once(": ")
                .filter(|(_, s)| !s.trim().is_empty())
                .ok_or_else(|| format!("expected a sequence message or note in {line}"))?;
            if let Some(ids) = route.strip_prefix("Note over ") {
                let (a, b) = ids.split_once(',').unwrap_or((ids, ids));
                let (a, b) = (person(a)?, person(b)?);
                let mut names = a.name.clone();
                if a.id != b.id {
                    names.push_str(&format!(" and {}", b.name));
                }
                y = note(&mut events, a.x, b.x, label, y);
                list.push_str(&format!("<li>Note over {names}: {}</li>", escape(label)));
            } else {
                let reply = route.contains("-->>");
                let (a, b) = route
                    .split_once(if reply { "-->>" } else { "->>" })
                    .ok_or_else(|| format!("use ->> or -->> in {route}"))?;
                let (a, b) = (person(a)?, person(b)?);
                if a.id == b.id {
                    return Err(format!("unsupported sequence self-message {route}"));
                }
                y = message(&mut events, a.x, b.x, reply, label, y);
                let action = if reply { "replies to" } else { "calls" };
                list.push_str(&format!(
                    "<li>{} {action} {}: {}</li>",
                    a.name,
                    b.name,
                    escape(label)
                ));
                messages += 1;
            }
        }
    }
    if alternative.is_some() {
        return Err("close the sequence alternative with end".into());
    }
    if messages == 0 {
        return Err("sequence needs at least one message".into());
    }
    let head = headers(&people, step, bottom, y);
    let svg = format!(
        r##"<g text-anchor="middle" font-family="'DejaVu Sans', sans-serif" font-size="14" fill="#193b35">{head}{events}</g>"##
    );
    Ok((width, y + 8, svg, list + "</ol>"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "participant Z as Caller";
    const B: &str = "participant A as Server";
    const CALL: &str = "Z->>A: Check";
    const REPLY: &str = "A-->>Z: Done";

    #[test]
    fn arrows_join_declared_columns_in_time_order() {
        let (width, height, svg, list) = render(&[A, B, CALL, REPLY], "seq").unwrap();
        assert_eq!((width, height), (560, 150));
        for (x, name) in [(140, "Caller"), (420, "Server")] {
            assert!(svg.contains(&format!(r#"<text x="{x}" y="32">{name}</text>"#)));
            assert!(svg.contains(&format!(
                r#"<line class="lifeline" x1="{x}" x2="{x}" y1="46" y2="142""#
            )));
        }
        assert_eq!(svg.matches(r#"stroke-dasharray="6 5""#).count(), 2);
        assert!(svg.contains(r##"<line x1="140" y1="84" x2="420" y2="84" /><path d="M409 78 L420 84 L409 90" fill="#236e61""##));
        assert!(svg.contains(r#"<line x1="420" y1="126" x2="140" y2="126" stroke-dasharray="7 4"/><path d="M151 120 L140 126 L151 132" fill="none""#));
        assert_eq!(
            list,
            "<ol><li>Caller calls Server: Check</li><li>Server replies to Caller: Done</li></ol>"
        );
    }

    #[test]
    fn alternative_frame_encloses_both_operands_and_note() {
        let (_, _, svg, list) = render(
            &[
                A,
                B,
                "alt Ready",
                CALL,
                "else Wait",
                "Note over Z,A: <defer> & retry",
                REPLY,
                "end",
                CALL,
            ],
            "seq",
        )
        .unwrap();
        assert!(svg.contains(r#"<text x="308" y="77">[Ready]</text>"#));
        assert!(
            svg.contains(r##"<path d="M5 137 H555" stroke="#405d74" stroke-dasharray="6 4"/>"##)
        );
        assert!(svg.contains(r#"<text x="308" y="156">[Wait]</text>"#));
        assert!(svg.contains(r#"<g class="note"><path d="M66 174 H480 l14 14 V208 H66 Z"#));
        assert!(svg.contains(r#"<rect x="5" y="58" width="550" height="204""#));
        assert!(svg.contains(r#"<line x1="140" y1="300" x2="420" y2="300""#));
        for output in [svg, list] {
            assert!(output.contains("&lt;defer&gt; &amp; retry"));
            assert!(!output.contains("<defer>"));
        }
    }

    #[test]
    fn wrapping_reserves_space_above_the_arrow() {
        let (_, _, svg, _) = render(&[A, B, "Z->>A: WWWWWWWWWWWWWWWWWW"], "seq").unwrap();
        assert!(svg.contains(
            r#"<text x="280" y="72">WWWWWWWWWWWWWWWWW</text><text x="280" y="90">W</text>"#
        ));
        assert!(svg.contains(r#"<line x1="140" y1="102" x2="420" y2="102""#));
    }

    #[test]
    fn invalid_sequences_do_not_silently_lose_steps() {
        for case in [
            &[A, B][..],
            &[A, B, A, CALL],
            &[A, B, "Z->>B: Unknown"],
            &[A, B, CALL, "Note over A,B: Unknown"],
            &[A, B, "A->>A: Self"],
            &[A, B, "Z-->A: Wrong"],
            &[A, B, "Z->>A:"],
            &[A, B, CALL, "end"],
            &[A, B, "else Wrong", CALL],
            &[A, B, "alt Open", CALL],
            &[A, B, "alt Empty", "else Other", REPLY, "end"],
            &[A, B, "alt Open", CALL, "else Empty", "end"],
            &[A, B, "alt Open", CALL, "alt Nested", REPLY, "end", "end"],
        ] {
            assert!(render(case, "seq").is_err(), "{case:?}");
        }
    }
}
