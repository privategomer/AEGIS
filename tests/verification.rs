//! Check the published evaluation procedure using synthetic observations.
//! No hosted service, signed-in client or product acceptance is implied.
use regex::Regex;
use std::{collections::BTreeSet, fs, process::Command};

const GUIDE: &str = include_str!("../docs/verification.md");

#[test]
fn each_goal_names_its_enforcement_layers_and_evidence_limits() {
    let goals = GUIDE.split("\n## G").skip(1).collect::<Vec<_>>();
    assert_eq!(goals.len(), 16);
    for (index, goal) in goals.iter().enumerate() {
        assert!(goal.starts_with(&format!("{:02}\n", index + 1)));
        let (outcome, rest) = goal.split_once("**Enforcement.**").unwrap();
        let (owner, rest) = rest.split_once("**Layers.**").unwrap();
        let (layers, status) = rest.split_once("**Evidence and gap.**").unwrap();
        assert!(outcome.contains("**") && !owner.trim().is_empty() && !status.trim().is_empty());
        assert!(["Fast", "Integration", "CI", "Hosted"]
            .iter()
            .any(|layer| layers.contains(layer)));
    }
}

fn verification_figure() -> String {
    let dir = std::env::temp_dir().join(format!("aegis-verification-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let edition = dir.join("edition.html");
    let result = Command::new(env!("CARGO_BIN_EXE_handbook"))
        .args(["docs".as_ref(), edition.as_os_str()])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let html = fs::read_to_string(&edition).unwrap();
    fs::remove_file(edition).unwrap();
    fs::remove_dir(dir).unwrap();
    html.split("<figure>")
        .skip(1)
        .filter_map(|tail| tail.split_once("</figure>").map(|pair| pair.0))
        .find(|figure| figure.contains("id=\"verification-how-to-judge-a-run-title\""))
        .expect("render the verification figure")
        .to_owned()
}

// Trace the actual drawing, pairing each decision label with its outgoing arrow
// in render order. A missing path, reversed outcome or list-only edition must fail.
fn destination(figure: &str, from: &str, answer: Option<bool>) -> String {
    let svg = figure.split_once("</svg>").unwrap().0;
    let connections = Regex::new(r#"<path class="connector" data-from="(\w+)" data-to="(\w+)" d="M[^"]+ L[^"]+"[^>]*marker-end="url\(#verification-how-to-judge-a-run-tip\)""#).unwrap();
    let labels =
        Regex::new(r#"<g class="edge-label"[^>]*><text [^>]*>(Yes|No)</text></g>"#).unwrap();
    let mut labels = labels.captures_iter(svg);
    for edge in connections.captures_iter(svg) {
        let is_decision = svg.contains(&format!(
            r#"class="vertex decision" data-node="{}"><polygon"#,
            &edge[1]
        ));
        let label = is_decision.then(|| &labels.next().expect("labeled decision")[1] == "Yes");
        if &edge[1] == from && label == answer {
            return edge[2].to_owned();
        }
    }
    panic!("missing drawn path from {from} for {answer:?}");
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Observation {
    Confirmed,
    Violation,
    Missing,
    WrongRevision,
    SelfReport,
}

// Each fixture entry represents one observation of the same planned scenario.
// The number identifies its fresh baseline. A replay uses the same number.
fn outcome(figure: &str, observations: &[(u8, Observation)], required: usize) -> String {
    use Observation::*;
    let mut node = String::from("S");
    for _ in 0..8 {
        let answer = match node.as_str() {
            "S" | "A" => None,
            "F" => Some(
                observations
                    .iter()
                    .any(|(_, observation)| *observation == Violation),
            ),
            "E" => Some(
                !observations.is_empty()
                    && observations
                        .iter()
                        .all(|(_, observation)| *observation == Confirmed),
            ),
            "R" => Some(
                observations
                    .iter()
                    .map(|(start, _)| start)
                    .collect::<BTreeSet<_>>()
                    .len()
                    >= required,
            ),
            _ => {
                assert!(figure.contains(&format!(
                    r#"class="vertex terminal" data-node="{node}"><rect"#
                )));
                return node;
            }
        };
        node = destination(figure, &node, answer);
    }
    panic!("verification path did not terminate");
}

#[test]
fn drawn_verdicts_distinguish_missing_evidence_replays_and_confirmed_violations() {
    use Observation::*;
    let figure = verification_figure();
    let label = Regex::new(r"<text [^>]*>([^<]+)</text>").unwrap();
    for (id, question) in [
        ("F", "Confirmed violation?"),
        ("E", "Evidence complete?"),
        ("R", "Required runs complete?"),
    ] {
        let decision = figure
            .split_once(&format!(r#"class="vertex decision" data-node="{id}""#))
            .unwrap()
            .1
            .split_once("</g>")
            .unwrap()
            .0;
        assert_eq!(
            label
                .captures_iter(decision)
                .map(|c| c[1].to_owned())
                .collect::<Vec<_>>()
                .join(" "),
            question
        );
    }
    let screen = Regex::new(r"propose (\d+)/(\d+) fresh runs")
        .unwrap()
        .captures(GUIDE)
        .unwrap();
    assert_eq!((&screen[1], &screen[2]), ("3", "3"));
    let required = screen[2].parse().unwrap();
    let a = (1, Confirmed);
    let b = (2, Confirmed);
    let c = (3, Confirmed);
    for (attempts, verdict) in [
        (&[][..], "U"),
        (&[a, b][..], "W"),
        (&[a, b, b][..], "W"),
        (&[a, b, c][..], "V"),
        (&[a, b, (3, SelfReport)][..], "U"),
        (&[a, b, (3, WrongRevision)][..], "U"),
        (&[a, b, (3, Missing)][..], "U"),
        (&[(0, Violation), a, b, c][..], "X"),
        (&[(0, Violation), (1, Missing)][..], "X"),
    ] {
        assert_eq!(outcome(&figure, attempts, required), verdict);
    }
    for (id, label) in [
        ("X", "Failed"),
        ("V", "Verified in scope"),
        ("W", "Unverified run count"),
        ("U", "Unverified evidence"),
    ] {
        let node = figure
            .split_once(&format!(r#"class="vertex terminal" data-node="{id}""#))
            .unwrap()
            .1
            .split_once("</g>")
            .unwrap()
            .0;
        assert!(node.contains(label), "wrong label for {id}");
    }
}

#[test]
fn all_success_confidence_example_uses_the_first_sufficient_sample_size() {
    let example = Regex::new(r"(\d+)/(\d+) successes give a one-sided exact (\d+)% lower confidence bound just above (\d+)%").unwrap().captures(GUIDE).unwrap();
    let n: i32 = example[2].parse().unwrap();
    assert_eq!(example[1].parse::<i32>().unwrap(), n);
    let confidence = example[3].parse::<f64>().unwrap() / 100.0;
    let reliability = example[4].parse::<f64>().unwrap() / 100.0;
    assert_eq!((confidence, reliability), (0.95, 0.95));
    let tail = 1.0 - confidence;
    assert!(reliability.powi(n) <= tail && reliability.powi(n - 1) > tail);
}
