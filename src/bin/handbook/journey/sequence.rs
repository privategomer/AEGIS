use super::{escape as esc, owner, Topic};
use std::fmt::Write;
const INK: &str = "#171714";
const SUB: &str = "#3a3834";
const TINT: [&str; 5] = ["#ffca38", "#ffffff", "#eeede9", "#eeede9", "#ffca38"];
const X: [i32; 5] = [134, 378, 622, 866, 1110];
fn rect(x: i32, y: i32, w: i32, h: i32, r: i32, fill: &str) -> String {
    format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}"/>"#)
}
fn tx(x: i32, y: i32, t: &str, s: i32, c: &str, b: i32, a: &str) -> String {
    let family = if s <= 15 { "mono" } else { "sans" };
    format!(
        r#"<text x="{x}" y="{y}" class="{family}" font-size="{s}" font-weight="{b}" text-anchor="{a}" fill="{c}">{}</text>"#,
        esc(t)
    )
}
fn wire(from: i32, to: i32, y: i32, c: &str, reply: bool) -> String {
    let d = (to - from).signum();
    let tail = to - 15 * d;
    let dash = if reply { "7 5" } else { "none" };
    let fill = if reply { "white" } else { c };
    format!(
        r#"<path class="shaft" stroke="{c}" d="M{from} {y}H{}" stroke-width="2.6" stroke-dasharray="{dash}"/><circle fill="{c}" cx="{from}" cy="{y}" r="4.3"/><path class="tip" d="M{tail} {} L{to} {y} L{tail} {}Z" fill="{fill}" stroke="{c}" stroke-width="2.4" stroke-linejoin="round"/>"#,
        to - 4 * d,
        y - 7,
        y + 7
    )
}
pub(super) fn draw(t: &Topic, i: usize) -> (String, String) {
    let r = &t.rows[i];
    let n = r.edges.len() as i32;
    let width = if r.names.len() == 5 { 1244 } else { 1000 };
    let h = 304 + n * 63;
    let yend = h - 106;
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="journey" viewBox="0 0 {width} {h}" role="img" aria-label="{}. {}. {} Directed messages follow in the text description.">"#,
        r.tag,
        esc(r.stamp),
        esc(r.title)
    );
    svg += &rect(0, 0, width, h, 0, "white");
    svg += &tx(
        26,
        36,
        &format!("{}  /  {}", t.stage, t.title.to_uppercase()),
        15,
        SUB,
        600,
        "start",
    );
    svg += &tx(
        width - 25,
        36,
        &format!("{}  /  {}", r.tag.to_uppercase(), r.stamp.to_uppercase()),
        15,
        SUB,
        600,
        "end",
    );
    svg += &tx(
        26,
        89,
        r.title,
        if r.title.len() > 45 { 31 } else { 37 },
        INK,
        700,
        "start",
    );
    for j in 0..r.names.len() {
        let x = X[j];
        write!(svg,r#"<g stroke="{INK}" stroke-width="2">{}</g><path class="life" d="M{x} 172V{yend}" stroke="{INK}" stroke-width="2" opacity=".55" stroke-dasharray="5 6"/>"#,rect(x-109,115,218,57,if j==0 || j==4{28}else{6},TINT[j])).unwrap();
        if j < 2 || j == 4 {
            let role = if j == 0 || j == 4 { "you" } else { "worker" };
            svg += &owner::mark(x - 76, 143, role, role, 0.60);
        }
        svg += &tx(
            x + if j < 2 || j == 4 { 12 } else { 0 },
            151,
            r.names[j],
            22,
            INK,
            700,
            "middle",
        );
    }
    let mut alt = String::from("<ol>");
    let anchor = r.turn;

    for (k, &(f, to, reply, msg)) in r.edges.iter().enumerate() {
        let y = 232 + k as i32 * 63;
        let a = X[f];
        let b = X[to];
        if k == anchor {
            let at = if a + b >= width { 64 } else { width - 64 };
            svg += &rect(19, y - 42, width - 38, 58, 8, "#fff0bb");
            svg += &owner::mark(
                at,
                y - 13,
                "worker",
                if i == 0 { "hold" } else { "safe" },
                0.72,
            );
            let right = at == width - 64;
            svg += &tx(
                if right { width - 105 } else { 104 },
                y - 6,
                r.path[2],
                19,
                INK,
                700,
                if right { "end" } else { "start" },
            );
        }
        write!(svg, r#"<g data-route="{f}{to}" data-row="{k}">"#).unwrap();
        let size = if msg.len() > 21 { 17 } else { 19 };
        let mid = (a + b) / 2;
        svg += &rect(
            mid - 116,
            y - 33,
            232,
            26,
            4,
            if k == anchor { "#fff0bb" } else { "white" },
        );
        svg += &tx(mid, y - 12, msg, size, INK, 600, "middle");
        svg += &wire(a, b, y, INK, reply);
        if f == 0 || f == 4 {
            write!(svg,r##"<circle cx="{a}" cy="{y}" r="6" stroke="{INK}" fill="#ffca38" stroke-width="2"/>"##).unwrap();
        }
        if f == 1 {
            svg += &rect(a - 5, y - 5, 10, 10, 0, INK);
        }
        svg += "</g>";
        let turning_point = if k == anchor {
            format!(" <strong>Turning point · {}</strong>", esc(r.path[2]))
        } else {
            String::new()
        };
        write!(
            alt,
            "<li>{} {} {} · {}{turning_point}</li>",
            esc(r.names[f]),
            if reply { "replies to" } else { "calls" },
            esc(r.names[to]),
            esc(msg)
        )
        .unwrap();
    }

    write!(
        svg,
        r##"<g class="note" stroke="#85837d" stroke-width="1.5">{}</g>"##,
        rect(20, h - 100, width - 40, 82, 10, "#faf9f4")
    )
    .unwrap();
    svg += &tx(
        42,
        h - 71,
        if i == 0 { "LIMIT" } else { "BOUNDARY" },
        15,
        SUB,
        700,
        "start",
    );
    svg += &tx(42, h - 39, r.note, 19, INK, 500, "start");
    svg += "</svg>";
    write!(
        alt,
        "</ol><p>{}</p><details><summary>Mermaid source</summary><pre>{}</pre></details>",
        esc(r.note),
        esc(&r.mer)
    )
    .unwrap();
    (svg, alt)
}
