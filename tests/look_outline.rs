#![cfg(unix)]

mod common;
use common::Daemon;

use serde_json::json;

/// `jelly look` turns the page into an outline. Words around inline elements
/// must stay with them, while controls, ids and sections inside text still show.
#[test]
fn look_keeps_labels_and_controls_inside_text() {
    let daemon = Daemon::start();
    let url = daemon.url.clone();
    let view = r#"<div class="stats"><span>p50 <b>6.5</b> ms</span></div>
        <p>When ready, <button id="go">Go</button></p>
        <section id="s">Intro <h2>Part</h2><p>Body</p></section>
        <p>Read the <a href="/guide">setup guide</a> first.</p>
        <div>Total: <span id="count">3</span> items</div>
        <div style="display: contents"><h3 id="inner">Inside contents</h3><button id="in-btn">Inner</button></div>"#;
    ureq::post(&format!("{url}/api/jellies"))
        .send_json(json!({"name": "t:o", "view": view, "verbs": "const verbs = {};", "state": {}, "by": "test"}))
        .unwrap();
    let out = common::jelly().args(["--url", &url, "look", "t:o", "--text"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    for line in [
        r#"- text "p50 6.5 ms""#,
        r#"- text "When ready, Go""#,
        r#"  - button "Go" #go"#,
        r#"- section: #s"#,
        r#"  - text "Intro""#,
        r#"  - heading "Part" [h2]"#,
        r#"- text "Read the setup guide first.""#,
        r#"  - link "setup guide""#,
        r#"- text "Total: 3 items""#,
        r#"  - text "3" #count"#,
        // SvelteKit mounts every app in a `display: contents` box (#110).
        r#"- heading "Inside contents" [h3] #inner"#,
        r#"- button "Inner" #in-btn"#,
    ] {
        assert!(text.contains(line), "missing {line:?} in:\n{text}");
    }
}
