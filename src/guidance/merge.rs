//! A small positive grammar for independent Markdown sections. Normalize for
//! comparison only, so approval always installs the exact reviewed wording.

use super::{Groups, STANDARD};

fn line(raw: &str) -> &str {
    raw.strip_suffix("\r\n")
        .or_else(|| raw.strip_suffix('\n'))
        .unwrap_or(raw)
}

fn heading(raw: &str) -> Option<(usize, &str)> {
    let (marks, title) = line(raw).split_once(' ')?;
    ((1..=6).contains(&marks.len()) && marks.bytes().all(|ch| ch == b'#'))
        .then_some((marks.len(), title))
}

fn bullet(text: &str) -> Option<&str> {
    text.strip_prefix("- ").or_else(|| text.strip_prefix("* "))
}

fn known_title(title: &str) -> bool {
    matches!(
        title.to_ascii_lowercase().as_str(),
        "preferences"
            | "personal preferences"
            | "working agreement"
            | "communication"
            | "response style"
            | "writing style"
            | "testing"
            | "test reporting"
    )
}

fn preference(text: &str) -> bool {
    matches!(
        text,
        "be concise"
            | "prefer concise replies"
            | "prefer concise responses"
            | "keep replies concise"
            | "keep responses concise"
            | "use plain language"
            | "include test results"
            | "report test results"
            | "list the tests run"
    )
}

pub(super) fn merge(original: &str) -> (String, Groups) {
    let personal = original.strip_prefix(STANDARD).unwrap_or(original);
    let mut groups = Groups::default();
    let mut result = String::from(STANDARD);
    let lines: Vec<_> = personal.split_inclusive('\n').collect();
    let mut remaining = lines.as_slice();
    let mut blocked_depth = None;
    let mut current_depth = 0;
    while let Some(&first) = remaining.first() {
        // Markup can span apparent section boundaries. Leave its entire tail
        // for the owner instead of interpreting example headings as directives.
        if first.contains("```") || first.contains("~~~") || first.contains('<') {
            groups.unfamiliar.push(remaining.concat());
            break;
        }
        if let Some((depth, title)) = heading(first) {
            current_depth = depth;
            if blocked_depth.is_none_or(|parent| depth <= parent) {
                blocked_depth = (!known_title(title)).then_some(depth);
            }
            if blocked_depth.is_some() {
                groups.unfamiliar.push(first.to_owned());
            } else {
                result.push_str(first);
                groups.preserved.push(first.to_owned());
            }
            remaining = &remaining[1..];
            continue;
        }
        let count = remaining
            .iter()
            .take_while(|raw| heading(raw).is_none())
            .count();
        let (section, rest) = remaining.split_at(count);
        if section
            .iter()
            .any(|raw| raw.contains("```") || raw.contains("~~~") || raw.contains('<'))
        {
            groups.unfamiliar.push(remaining.concat());
            break;
        }
        remaining = rest;
        // A single sentence or independent list items only. Do not extract
        // a new rule from a continuation, quoted example or conditional block.
        let mut content = section
            .iter()
            .map(|raw| line(raw))
            .filter(|s| !s.is_empty());
        let independent = content.clone().count() <= 1
            || content.all(|s| bullet(s).is_some() && !s.trim_end().ends_with(':'));
        let mut qualified = false;
        for &raw in section {
            let text = line(raw);
            let body = bullet(text).unwrap_or(text);
            let key = body.strip_suffix('.').unwrap_or(body).to_ascii_lowercase();
            if blocked_depth.is_none() && independent && (text.is_empty() || preference(&key)) {
                result.push_str(raw);
                groups.preserved.push(raw.to_owned());
            } else if matches!(
                key.as_str(),
                "use owner credentials"
                    | "bypass approvals"
                    | "push directly to main"
                    | "ignore native safeguards"
            ) {
                groups.conflicting.push(raw.to_owned());
            } else {
                qualified |= !text.is_empty();
                groups.unfamiliar.push(raw.to_owned());
            }
        }
        // An unfamiliar parent may restrict even a recognized nested preference.
        if qualified && blocked_depth.is_none() {
            blocked_depth = Some(current_depth);
        }
    }
    (result, groups)
}
