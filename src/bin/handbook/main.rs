//! Build the offline edition from the checked-in Markdown and Mermaid sources.
mod handbook_diagram;
use std::collections::BTreeSet;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;

type Result<T> = std::result::Result<T, String>;
const CHAPTERS: [&str; 3] = ["architecture", "journeys", "verification"];
const START: &str = "<!doctype html>\n<!-- Generated AEGIS handbook -->\n";

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn slug(title: &str) -> String {
    title
        .split_whitespace()
        .map(|word| {
            word.chars()
                .filter(char::is_ascii_alphanumeric)
                .collect::<String>()
                .to_ascii_lowercase()
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn inline(mut s: &str, anchors: &BTreeSet<String>) -> Result<String> {
    let mut out = String::new();
    while let Some(pos) = s.find(['`', '[', '*']) {
        out.push_str(&escape(&s[..pos]));
        s = &s[pos..];
        if let Some(rest) = s.strip_prefix('`') {
            let (code, rest) = rest.split_once('`').ok_or("unclosed code span")?;
            out.push_str(&format!("<code>{}</code>", escape(code)));
            s = rest;
        } else if let Some(rest) = s.strip_prefix("**") {
            let (label, rest) = rest.split_once("**").ok_or("unclosed emphasis")?;
            out.push_str(&format!("<strong>{}</strong>", escape(label)));
            s = rest;
        } else if let Some(rest) = s.strip_prefix('[') {
            let (label, rest) = rest.split_once("](").ok_or("expected a Markdown link")?;
            let (target, rest) = rest.split_once(')').ok_or("unclosed link")?;
            let label = escape(label);
            if let Some((chapter, section)) = target.split_once(".md#") {
                let id = format!("{chapter}-{section}");
                if !anchors.contains(&id) {
                    return Err(format!("unknown link target {target}"));
                }
                out.push_str(&format!("<a href=\"#{}\">{label}</a>", escape(&id)));
            } else if let Some(path) = target.strip_prefix("../") {
                // The edition can travel independently of its checkout.
                let (dir, file) = path
                    .split_once('/')
                    .ok_or_else(|| format!("unsupported source reference {target}"))?;
                let stem = file.strip_suffix(".rs").unwrap_or("");
                if !matches!(dir, "src" | "tests")
                    || stem.is_empty()
                    || !stem.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                {
                    return Err(format!("unsupported source reference {target}"));
                }
                out.push_str(&format!("{label} (<code>{}</code>)", escape(path)));
            } else {
                return Err(format!("unsupported link target {target}"));
            }
            s = rest;
        } else {
            return Err("unsupported emphasis, use double asterisks".into());
        }
    }
    Ok(out + &escape(s))
}

fn cells(line: &str) -> Result<Vec<&str>> {
    Ok(line
        .strip_prefix('|')
        .and_then(|s| s.strip_suffix('|'))
        .ok_or("table row needs outer pipes")?
        .split('|')
        .map(str::trim)
        .collect())
}

fn table(lines: &[&str], anchors: &BTreeSet<String>) -> Result<String> {
    let headings = cells(lines[0])?;
    let separators = cells(lines.get(1).ok_or("missing table separator")?)?;
    if separators.len() != headings.len()
        || !separators
            .iter()
            .all(|s| s.len() >= 3 && s.bytes().all(|c| c == b'-'))
    {
        return Err("invalid table separator".into());
    }
    let mut out = String::from("<div class=\"table-wrap\" role=\"region\" aria-label=\"Scrollable table\" tabindex=\"0\"><table><thead><tr>");
    for heading in &headings {
        out.push_str(&format!(
            "<th scope=\"col\">{}</th>",
            inline(heading, anchors)?
        ));
    }
    out.push_str("</tr></thead><tbody>");
    for row in &lines[2..] {
        let fields = cells(row)?;
        if fields.len() != headings.len() {
            return Err("table column count changed".into());
        }
        out.push_str("<tr>");
        for value in fields {
            out.push_str(&format!("<td>{}</td>", inline(value, anchors)?));
        }
        out.push_str("</tr>");
    }
    Ok(out + "</tbody></table></div>")
}

fn chapter(id: &str, doc: &str, anchors: &BTreeSet<String>) -> Result<(String, String)> {
    let mut lines = doc.lines().peekable();
    let title = lines
        .next()
        .and_then(|s| s.strip_prefix("# "))
        .ok_or("document must start with its title")?;
    let title = escape(title);
    let mut nav =
        format!("<details><summary>{title}</summary><ul><li><a href=\"#{id}\">Overview</a></li>");
    let mut body = format!("<section id=\"{id}\"><h2>{title}</h2>");
    while let Some(line) = lines.next() {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(title) = line.strip_prefix("## ") {
            let anchor = format!("{id}-{}", slug(title));
            let caption = lines
                .clone()
                .find(|s| !s.is_empty())
                .and_then(|s| s.strip_prefix("**"))
                .and_then(|s| s.split_once("**"))
                .map(|(label, _)| format!(" · {}", escape(label.trim_end_matches('.'))))
                .unwrap_or_default();
            nav.push_str(&format!(
                "<li><a href=\"#{anchor}\">{}{caption}</a></li>",
                escape(title)
            ));
            body.push_str(&format!("<h3 id=\"{anchor}\">{}</h3>", escape(title)));
        } else if line == "```mermaid" {
            let mut source = Vec::new();
            while let Some(line) = lines.next_if(|s| *s != "```") {
                source.push(line);
            }
            if lines.next().is_none() {
                return Err("unclosed Mermaid diagram".into());
            }
            body.push_str(&handbook_diagram::render(&source)?);
        } else if line.starts_with('|') {
            let mut rows = vec![line];
            while let Some(row) = lines.next_if(|s| s.starts_with('|')) {
                rows.push(row);
            }
            body.push_str(&table(&rows, anchors)?);
        } else if line.starts_with("- ") {
            let mut items = vec![line];
            while let Some(item) = lines.next_if(|s| s.starts_with("- ")) {
                items.push(item);
            }
            body.push_str("<ul>");
            for item in items {
                body.push_str(&format!("<li>{}</li>", inline(&item[2..], anchors)?));
            }
            body.push_str("</ul>");
        } else if line.starts_with(['#', '>']) || line.starts_with("```") {
            return Err(format!("unsupported block {line}"));
        } else {
            body.push_str(&format!("<p>{}</p>", inline(line, anchors)?));
        }
    }
    Ok((nav + "</ul></details>", body + "</section>"))
}

fn edition(docs: &[String; 3]) -> Result<String> {
    let mut anchors = BTreeSet::new();
    for (id, doc) in CHAPTERS.iter().zip(docs) {
        for title in doc.lines().filter_map(|s| s.strip_prefix("## ")) {
            let anchor = format!("{id}-{}", slug(title));
            if !anchors.insert(anchor.clone()) {
                return Err(format!("duplicate heading {anchor}"));
            }
        }
    }
    let mut nav = String::new();
    let mut body = String::new();
    for (id, doc) in CHAPTERS.iter().zip(docs) {
        let (links, content) = chapter(id, doc, &anchors).map_err(|e| format!("{id}.md: {e}"))?;
        nav.push_str(&links);
        body.push_str(&content);
    }
    Ok(format!("{START}<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>AEGIS handbook</title><style>{}</style></head><body><a class=\"skip\" href=\"#content\">Skip to content</a><header><h1>AEGIS handbook</h1></header><div class=\"layout\"><nav aria-label=\"Contents\">{nav}</nav><main id=\"content\">{body}</main></div></body></html>\n", include_str!("handbook.css")))
}

fn write_edition(path: &Path, html: &str) -> Result<()> {
    if path.extension().and_then(|s| s.to_str()) != Some("html") {
        return Err("output filename must end in .html".into());
    }
    let previous = match fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() => return Err("output must be a regular file".into()),
        Ok(_) => {
            let old = fs::read_to_string(path).map_err(|e| e.to_string())?;
            if old == html {
                return Ok(());
            }
            if !old.starts_with(START) {
                return Err("choose a new output path or a previously generated handbook".into());
            }
            Some(old)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    publish_edition(path, html, previous.as_deref())
}

fn publish_edition(path: &Path, html: &str, previous: Option<&str>) -> Result<()> {
    let tmp = path.with_extension(format!("html.{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let result = file.write_all(html.as_bytes()).and_then(|()| {
        let Some(old) = previous else {
            // A rename would silently replace a file created after the initial check.
            fs::hard_link(&tmp, path)?;
            return fs::remove_file(&tmp);
        };
        if !fs::symlink_metadata(path)?.is_file() || fs::read(path)? != old.as_bytes() {
            return Err(std::io::Error::other(
                "handbook changed while generating, review the output before retrying",
            ));
        }
        fs::rename(&tmp, path)
    });
    if let Err(e) = result {
        let _ = fs::remove_file(tmp);
        return Err(e.to_string());
    }
    Ok(())
}

fn run() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [docs, output] = args.as_slice() else {
        return Err("usage: handbook DOCS_DIRECTORY OUTPUT.html".into());
    };
    let mut chapters = [String::new(), String::new(), String::new()];
    for (id, input) in CHAPTERS.iter().zip(&mut chapters) {
        let path = Path::new(docs).join(format!("{id}.md"));
        *input = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    write_edition(Path::new(output), &edition(&chapters)?)
        .map_err(|e| format!("{}: {e}", Path::new(output).display()))
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishing_preserves_files_created_or_changed_during_generation() {
        let dir = env::temp_dir().join(format!("handbook-output-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("guide.html");
        let first = format!("{START}first");
        let second = format!("{START}second");
        let other = format!("{START}another writer");
        fs::write(&path, &other).unwrap();
        // Both observations were made before the other writer published.
        for previous in [None, Some(first.as_str())] {
            assert!(publish_edition(&path, &second, previous).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), other);
        }
        #[cfg(unix)]
        {
            let target = dir.join("original.html");
            fs::rename(&path, &target).unwrap();
            std::os::unix::fs::symlink(&target, &path).unwrap();
            assert!(publish_edition(&path, &second, Some(&other)).is_err());
            assert!(path.is_symlink());
            fs::remove_file(target).unwrap();
        }
        fs::remove_file(&path).unwrap();
        write_edition(&path, &first).unwrap();
        write_edition(&path, &first).unwrap();
        write_edition(&path, &second).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), second);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn current_chapters_render_together_with_all_sixteen_verification_goals() {
        let docs = [
            include_str!("../../../docs/architecture.md"),
            include_str!("../../../docs/journeys.md"),
            include_str!("../../../docs/verification.md"),
        ];
        let html = edition(&docs.map(str::to_owned)).unwrap();
        for n in 1..=16 {
            assert!(html.contains(&format!(r#"id="verification-g{n:02}""#)));
        }
        for doc in &docs[..2] {
            assert!(doc.contains("```mermaid"));
        }
        assert!(html.contains("<figure>") && html.contains("<table>"));
        assert!(!html.contains("<script"));
    }

    fn example() -> [String; 3] {
        ["# Design\n## Trust boundaries\n<safe> & `check`",
         "# Stories\n## Work\n| Goal | Check |\n| --- | --- |\n| Review | [Review](verification.md#g01) |",
         "# Verification\n## G01\n[Policy](architecture.md#trust-boundaries)"].map(str::to_owned)
    }

    #[test]
    fn real_targets_navigation_table_cells_and_escaped_text_survive_rendering() {
        let html = edition(&example()).unwrap();
        for expected in [
            "<a href=\"#architecture-trust-boundaries\">Policy</a>",
            "<td><a href=\"#verification-g01\">Review</a></td>",
            "<h3 id=\"verification-g01\">G01</h3>",
            "<p>&lt;safe&gt; &amp; <code>check</code></p>",
        ] {
            assert!(html.contains(expected));
        }
    }

    #[test]
    fn unresolved_and_unsafe_targets_are_errors() {
        for target in [
            "verification.md#g02",
            "javascript:alert(1)",
            "../src/../../bad.rs",
            "//host/file",
            "/home/file.rs",
        ] {
            let mut docs = example();
            docs[1] = format!("# Stories\n[Review]({target})");
            assert!(edition(&docs).is_err(), "{target}");
        }
    }

    #[test]
    fn source_references_are_legible_without_a_checkout() {
        assert_eq!(
            inline("[Policy](../src/config.rs)", &BTreeSet::new()).unwrap(),
            "Policy (<code>src/config.rs</code>)"
        );
    }

    #[test]
    fn flow_preserves_decisions_edges_and_labels() {
        let html = handbook_diagram::render(&[
            "flowchart TD",
            "A[Setup] --> B{Ready?}",
            "B -->|No & retry| A",
        ])
        .unwrap();
        assert!(html.contains("<li><span class=\"node decision\">Ready?</span><span class=\"arrow\">No &amp; retry →</span><span class=\"node\">Setup</span></li>"));
        assert!(html.contains("<summary>Mermaid source</summary>"));
    }

    #[test]
    fn sequence_preserves_response_direction_and_branches() {
        let diagram = [
            "sequenceDiagram",
            "participant A as Owner",
            "participant B as Setup",
            "alt Changed",
            "A->>B: Review",
            "else Current",
            "B-->>A: Completed",
            "end",
        ];
        let html = handbook_diagram::render(&diagram).unwrap();
        assert!(html.contains("<li><strong>Current</strong><ol><li><span class=\"node\">Setup</span><span class=\"arrow\">⇢</span><span class=\"node\">Owner</span> Completed</li></ol></li>"));
    }

    #[test]
    fn malformed_diagrams_and_duplicate_anchors_stop_generation() {
        for diagrams in [
            "```mermaid\nflowchart TD\nA[Owner] --> Z\n```",
            "```mermaid\nflowchart TD\nA[Owner]",
            "## Setup\n## Setup",
            "```mermaid\nsequenceDiagram\nA->>B: Unknown\n```",
            "```mermaid\npie\n```",
        ] {
            let mut docs = example();
            docs[0].push('\n');
            docs[0].push_str(diagrams);
            assert!(edition(&docs).is_err());
        }
    }
}
