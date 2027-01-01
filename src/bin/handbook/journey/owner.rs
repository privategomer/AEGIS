// Use position and shape to keep roles legible without color.
// The route shows the order of the selected moments, never elapsed time.
use std::fmt::Write;
const K: &str = "#171714";
const GOLD: &str = "#ffca38";
const PAPER: &str = "#fffcf4";
fn label(x: i32, y: i32, t: &str, size: i32, align: &str, weight: i32, color: &str) -> String {
    format!(
        r#"<text x="{x}" y="{y}" font-size="{size}" text-anchor="{align}" font-weight="{weight}" fill="{color}">{t}</text>"#
    )
}
fn path(p: &str, c: &str, width: i32) -> String {
    format!(
        r#"<path d="{p}" fill="none" stroke="{c}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>"#
    )
}
fn motif(id: &str) -> &'static str {
    match id {
        "you" => "M-6 -5 a6 6 0 1 0 12 0 a6 6 0 1 0 -12 0 M-11 11 Q-11 2 0 2 Q11 2 11 11",
        "worker" => "M-11 -7H11V10H-11Z M0 -7V-12 M-5 0V2 M5 0V2 M-14 -1V4 M14 -1V4",
        "chat" => "M-12 -10H12V6H-1L-8 12V6H-12Z M-6 -4H6 M-6 1H1",
        "shell" => "M-13 -10H13V10H-13Z M-8 -4L-4 0L-8 4 M0 4H7",
        "warning" => "M-13 10L0 -12L13 10Z M0 -3V2 M0 6V6.2",
        "report" => "M-9 -12H4L10 -6V12H-9Z M4 -12V-6H10 M-5 2L-1 6L6 -1",
        "hold" => "M0 -13V3 M0 11V12",
        "check" => "M-12 0L-4 8L12 -9",
        _ => panic!("unknown symbol {id}"),
    }
}
pub fn mark(x: i32, y: i32, who: &str, id: &str, scale: f32) -> String {
    let mut s =
        format!(r#"<g class="symbol {who} {id}" transform="translate({x} {y}) scale({scale})">"#);
    if id == "hold" {
        write!(s,r#"<path d="M-12 -28H12L28 -12V12L12 28H-12L-28 12V-12Z" fill="{K}" stroke="{K}" stroke-width="3"/>"#).unwrap();
        s += &path(motif(id), GOLD, 6);
    } else if id == "safe" {
        write!(
            s,
            r#"<path d="M0 -30L26 -20C26 10 16 22 0 31C-16 22 -26 10 -26 -20Z" fill="{K}"/>"#
        )
        .unwrap();
        s += &path(motif("check"), GOLD, 5);
    } else {
        if who == "you" {
            write!(
                s,
                r#"<circle r="25" fill="{GOLD}" stroke="{K}" stroke-width="3.5"/>"#
            )
            .unwrap();
        } else {
            write!(s,r#"<rect x="-23" y="-23" width="46" height="46" rx="5" stroke="{K}" stroke-width="3.5" fill="white"/>"#).unwrap();
        }
        s += &path(motif(id), K, 3);
    }
    s += "</g>";
    s
}
fn segment(x: i32, y: i32, u: i32, v: i32, small: bool) -> String {
    let dx = (u - x) as f64;
    let dy = (v - y) as f64;
    let angle = dy.atan2(dx).to_degrees();
    let len = dx.hypot(dy);
    let end = len - if small { 21.0 } else { 35.0 };
    let t = end - if small { 10.0 } else { 16.0 };
    let w = if small { 6 } else { 10 };
    let thick = if small { 3.4 } else { 5.5 };
    format!(
        r#"<g class="transfer" transform="translate({x} {y}) rotate({angle:.4})"><path d="M0 0H{t:.2}" stroke="{K}" stroke-width="{thick}"/><path d="M{t:.2} -{w}L{end:.2} 0L{t:.2} {w}Z" fill="{K}"/></g>"#
    )
}
use super::{escape as esc, Topic};
fn line(x: i32, y: i32, text: &str, n: i32) -> String {
    label(x, y, &esc(text), n, "middle", 700, K)
}
fn split(s: &str) -> (&str, &str) {
    if s.chars().count() < 10 {
        return (s, "");
    }
    s.match_indices(' ')
        .min_by_key(|(i, _)| (2 * i).abs_diff(s.len()))
        .map(|(i, _)| (&s[..i], &s[i + 1..]))
        .unwrap_or((s, ""))
}
pub fn draw(t: &Topic, small: bool) -> String {
    let (w, h, mode) = if small {
        (400, 920, "phone")
    } else {
        (1240, 752, "wide")
    };
    let mut s = format!(
        r#"<svg class="map {mode}" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" role="img" aria-label="{}"><rect width="{w}" height="{h}" fill="{PAPER}"/>"#,
        esc(&t.description())
    );
    if !small {
        s += &label(
            36,
            42,
            &format!(
                "AEGIS   /   {}     •     {}",
                esc(t.stage),
                esc(&t.title.to_uppercase())
            ),
            17,
            "start",
            700,
            K,
        );
        s += &label(1204, 42, "YOUR VIEW", 17, "end", 700, K);
        s += &path("M36 64H1204", K, 2);
    }
    for (i, r) in t.rows.iter().enumerate() {
        let ok = i == 1;
        let top = if small {
            460 * i as i32
        } else {
            65 + 335 * i as i32
        };
        let status = esc(&r.stamp.to_uppercase());
        write!(s, r#"<g class="experience" data-scene="{}">"#, r.tag).unwrap();
        if small {
            if ok {
                s += &path("M16 460H384", "#888579", 2);
            }
            s += &label(
                16,
                top + 27,
                &format!("{}   /   {}", r.tag.to_uppercase(), status),
                13,
                "start",
                700,
                K,
            );
            s += &label(
                16,
                top + 58,
                &esc(r.title),
                if r.title.chars().count() > 34 { 17 } else { 20 },
                "start",
                700,
                K,
            );
        } else {
            if ok {
                s += &path("M36 400H1204", "#a8a69c", 2);
            }
            s += &label(38, top + 53, &r.tag.to_uppercase(), 20, "start", 700, K);
            s += &label(
                194,
                top + 55,
                &esc(r.title),
                if r.title.chars().count() > 42 { 29 } else { 34 },
                "start",
                700,
                K,
            );
            s += &label(1204, top + 52, &status, 16, "end", 700, "#534e45");
        }
        for (you, role, name) in [(true, "you", "You"), (false, "worker", r.names[1])] {
            if small {
                let x = if you { 250 } else { 150 };
                s += &mark(x, top + 93, role, role, 0.68);
                s += &label(
                    if you { 278 } else { 123 },
                    top + 99,
                    &esc(name),
                    17,
                    if you { "start" } else { "end" },
                    700,
                    K,
                );
            } else {
                let y = top + if you { 141 } else { 257 };
                s += &mark(55, y, role, role, 0.81);
                s += &label(
                    90,
                    y + 8,
                    &esc(name),
                    if name.len() > 7 { 17 } else { 22 },
                    "start",
                    700,
                    K,
                );
                write!(s,r##"<path d="M192 {y}H963" stroke="#aaa69c" stroke-width="2" stroke-dasharray="3 6"/>"##).unwrap();
            }
        }
        let pts = if small {
            [(250, 139), (150, 199), (150, 262), (250, 323), (250, 385)]
        } else {
            [(266, 141), (426, 257), (639, 257), (821, 141), (1023, 141)]
        };
        for p in pts.windows(2) {
            s += &segment(p[0].0, p[0].1 + top, p[1].0, p[1].1 + top, small);
        }
        for (j, (who, id)) in [
            ("you", "chat"),
            ("worker", "shell"),
            ("worker", if ok { "safe" } else { "hold" }),
            ("you", if ok { "report" } else { "warning" }),
        ]
        .into_iter()
        .enumerate()
        {
            let (x, y) = pts[j];
            let y = y + top;
            let you = who == "you";
            s += &mark(x, y, who, id, if small { 0.65 } else { 1.0 });
            let text = r.path[j];
            if small {
                let (a, b) = split(text);
                let at = if you { 276 } else { 124 };
                let anchor = if you { "start" } else { "end" };
                for (k, word) in [a, b].iter().enumerate() {
                    if !word.is_empty() {
                        s += &label(
                            at,
                            y + if b.is_empty() { 6 } else { (k as i32) * 24 - 6 },
                            &esc(word),
                            if word.len() > 11 { 14 } else { 17 },
                            anchor,
                            600,
                            K,
                        );
                    }
                }
            } else {
                s += &line(
                    x,
                    y + if you { -40 } else { 54 },
                    text,
                    if text.len() > 14 { 20 } else { 22 },
                );
            }
        }
        let (x, y, bw, bh, cx, cy, dx) = if small {
            (20, top + 372, 360, 72, 61, top + 408, 221)
        } else {
            (994, top + 106, 212, 184, 1100, top + 151, 1100)
        };
        let (bg, fg) = if ok { (K, "white") } else { (PAPER, K) };
        write!(s,r#"<g class="outcome"><rect x="{x}" y="{y}" width="{bw}" height="{bh}" fill="{bg}" stroke="{K}" stroke-width="2.5" rx="15"/>"#).unwrap();
        write!(s,r#"<g transform="translate({cx} {cy})"><circle cx="0" cy="0" r="24" fill="{GOLD}" stroke="{K}" stroke-width="3"/>"#).unwrap();
        s += &path(
            if ok {
                motif("check")
            } else {
                "M-8 -10V10 M8 -10V10"
            },
            K,
            5,
        );
        s += "</g>";
        let ty = y + if small { 30 } else { 112 };
        s += &label(
            dx,
            ty,
            &esc(r.path[4]),
            if r.path[4].len() > 14 { 20 } else { 22 },
            "middle",
            700,
            fg,
        );
        s += &label(
            dx,
            ty + if small { 27 } else { 29 },
            &esc(r.path[5]),
            18,
            "middle",
            500,
            fg,
        );
        s += "</g></g>";
    }
    s += "</svg>";
    s
}
