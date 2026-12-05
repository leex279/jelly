#![cfg(unix)]

mod common;
use common::Daemon;

use serde_json::{json, Value};

/// `jelly look` renders pages in headless Chrome where nobody is looking. A view
/// that calls a verb on load must not record anything as the person there.
#[test]
fn look_never_changes_anything_as_the_person() {
    let daemon = Daemon::start();
    let url = daemon.url.clone();
    let view = r#"<p id="n">loading</p><script>
        jelly.onState((s) => { document.getElementById("n").textContent = "opens " + s.opens; });
        jelly.do("open").catch(() => {});
    </script>"#;
    ureq::post(&format!("{url}/api/jellies"))
        .send_json(json!({"name": "t:x", "view": view, "verbs": "const verbs = { open(s) { s.opens++; } };", "state": {"opens": 0}, "by": "test"}))
        .unwrap();
    let out = common::jelly().args(["--url", &url, "look", "t:x", "--text"]).output().unwrap();
    let x = String::from_utf8_lossy(&out.stdout).into_owned();
    let state: Value = ureq::get(&format!("{url}/api/jellies/t:x/state")).call().unwrap().into_json().unwrap();
    assert!(x.contains(r#"text "opens 0" #n"#), "{x}");
    assert_eq!(state["opens"], 0, "{x}");
}

/// `jelly show` is a message to the jelly pages that are open, not something
/// the daemon keeps: a page opened later, or another tab, has nothing to follow.
#[test]
fn a_show_reaches_the_open_pages_and_is_not_kept() {
    let daemon = Daemon::start();
    let url = daemon.url.clone();
    ureq::post(&format!("{url}/api/jellies"))
        .send_json(json!({"name": "t:x", "view": "<p>x</p>", "verbs": "const verbs = {};", "state": {}, "by": "test"}))
        .unwrap();
    let shown = daemon.post("/api/show", json!({"name": "t:x", "by": "agent"}));
    assert_eq!((&shown["verb"], &shown["args"]["name"]), (&json!("show"), &json!("t:x")), "{shown}");
    let page: Value = ureq::get(&format!("{url}/api/jellies/page/state")).call().unwrap().into_json().unwrap();
    assert_eq!(page, json!({}), "{page}");
}
