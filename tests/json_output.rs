//! `--json`: what scripts read instead of parsing the text.
#![cfg(unix)]

mod common;
use common::Daemon;

use serde_json::{json, Value};
use std::process::Stdio;

/// Runs `jelly ARGS --json` in project `t` and parses what it printed.
fn json(d: &Daemon, args: &[&str]) -> Value {
    let out = d.jelly().args(["--project", "t"]).args(args).arg("--json").stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}: {}", String::from_utf8_lossy(&out.stdout)))
}

/// Every change prints the daemon's event: its kind, seq and version, what it
/// changed, and for an ask the item's id.
#[test]
fn changes_print_their_event() {
    let dir = tempfile::tempdir().unwrap();
    let d = Daemon::start();
    let file = |name: &str, text: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        path.to_str().unwrap().to_string()
    };
    let view = file("view.html", r#"<ul id="list"></ul>"#);
    let verbs = file("verbs.js", "const verbs = { add(s, { title }) { s.items = (s.items || []).concat([title]); } };");

    let made = json(&d, &["make", "x", "--view", &view, "--verbs", &verbs]);
    assert_eq!((made["kind"].as_str(), made["jelly"].as_str(), made["version"].as_u64()), (Some("make"), Some("t:x"), Some(1)), "{made}");
    let called = json(&d, &["do", "x", "add", r#"{"title":"Milk"}"#]);
    assert_eq!((called["kind"].as_str(), called["verb"].as_str()), (Some("do"), Some("add")), "{called}");
    assert_eq!(called["changed"], json!(["/items"]));
    assert!(called["seq"].as_u64() > made["seq"].as_u64(), "{called}");
    let set = json(&d, &["set", "x", "--at", "/title", r#""Shop""#]);
    assert_eq!((set["kind"].as_str(), &set["changed"]), (Some("set"), &json!(["/title"])), "{set}");
    let shaped = json(&d, &["shape", "x", "--about", "Groceries"]);
    assert_eq!(shaped["kind"], "shape", "{shaped}");
    let undone = json(&d, &["undo", "x"]);
    assert_eq!(undone["kind"], "undo", "{undone}");

    let asked = json(&d, &["ask", "x", "Which first?", "--option", "a=Milk", "--option", "b=Eggs"]);
    assert_eq!((asked["kind"].as_str(), asked["args"]["id"].as_str()), (Some("ask"), Some("a1")), "{asked}");
    let seen = json(&d, &["ask", "x", "The list", "--seen"]);
    assert_eq!((seen["args"]["id"].as_str(), seen["args"]["seen"].as_bool()), (Some("a2"), Some(true)), "{seen}");
    let unasked = json(&d, &["unask", "x", "a1"]);
    assert_eq!(unasked["kind"], "unask", "{unasked}");

    // A command with nothing to print as JSON says so instead of printing text.
    let share = d.jelly().args(["share", "t:x", "--json"]).output().unwrap();
    assert!(!share.status.success() && share.stdout.is_empty(), "{share:?}");
}

/// `look --width --json` splits what `look` prints at one width: the summary,
/// the problem lines, the screenshot's path and the outline of what is on screen.
#[test]
fn look_at_one_width_prints_its_parts() {
    let d = Daemon::start();
    let view = r#"<p id="x">fine</p><script>throw new Error("boom in view")</script>"#;
    ureq::post(&format!("{}/api/jellies", d.url))
        .send_json(json!({"name": "t:p", "view": view, "verbs": "const verbs = {};", "state": {}, "by": "test"}))
        .unwrap();
    let seen = json(&d, &["look", "p", "--width", "1280"]);
    assert_eq!((seen["jelly"].as_str(), seen["version"].as_u64()), (Some("t:p"), Some(1)), "{seen}");
    assert!(seen["summary"].as_str().unwrap().starts_with("t:p · "), "{seen}");
    let problems = seen["problems"].as_array().unwrap();
    assert!(problems.len() == 1 && problems[0].as_str().unwrap().starts_with("error ") && problems[0].as_str().unwrap().contains("boom in view"), "{seen}");
    assert!(std::path::Path::new(seen["png"].as_str().unwrap()).is_file(), "{seen}");
    assert!(seen["outline"].as_str().unwrap().contains("fine"), "{seen}");
}

/// `try --json` gives the steps, each verb call with what it changed or why it
/// was refused, the step that failed, and the state the trial ended with.
#[test]
fn try_prints_steps_calls_and_errors() {
    let d = Daemon::start();
    let view = r#"<button id="add" onclick="jelly.do('add', {title: 'Milk'}).catch(() => {})">Add</button>
        <button id="bad" onclick="jelly.do('add', {}).catch(() => {})">Bad</button>"#;
    ureq::post(&format!("{}/api/jellies", d.url))
        .send_json(json!({"name": "t:x", "view": view, "verbs": "const verbs = { add(s, { title }) { if (!title) throw new Error('no title'); s.items.push(title); } };", "state": {"items": []}, "by": "test"}))
        .unwrap();
    let tried = json(&d, &["try", "x", "--click", "#add", "--click", "#bad", "--click", "#nope"]);
    assert_eq!(tried["steps"], json!([{"do": "click", "at": "#add"}, {"do": "click", "at": "#bad"}, {"do": "click", "at": "#nope"}]), "{tried}");
    let calls = tried["calls"].as_array().unwrap();
    assert_eq!((&calls[0]["verb"], &calls[0]["changed"], &calls[0]["refused"]), (&json!("add"), &json!(["/items"]), &Value::Null), "{tried}");
    assert!(calls[1]["refused"].as_str().unwrap().contains("no title"), "{tried}");
    assert_eq!(tried["failed"]["step"], 2, "{tried}");
    assert_eq!(tried["state"], json!({"items": ["Milk"]}), "{tried}");
    assert!(tried["outline"].as_str().unwrap().contains("Add"), "{tried}");
}
