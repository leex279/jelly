mod common;
use common::Daemon;

use serde_json::{json, Value};
use std::process::Output;

fn jelly(url: &str, project: &str, args: &[&str]) -> Output {
    common::jelly()
        .args(["--url", url, "--project", project, "--as", "agent"]).args(args).output().unwrap()
}

/// A short name means this project's jelly, or the jelly with no project when
/// there is no project, never a jelly of the same name in another project.
#[test]
fn a_short_name_never_reaches_another_project() {
    let daemon = Daemon::start();
    let url = daemon.url.as_str();
    let make = |project: &str| {
        ureq::post(&format!("{url}/api/jellies")).send_json(json!({"name": "counter", "project": project, "view": "",
            "verbs": "const verbs = { add(s) { s.n = (s.n || 0) + 1; } };", "state": {}, "by": "agent"})).unwrap();
    };
    make("audit");

    let refused = jelly(url, "other", &["do", "counter", "add"]);
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success() && said.contains("no jelly named other:counter; did you mean audit:counter?"), "{said}");
    let outside = jelly(url, "", &["do", "counter", "add"]);
    assert!(!outside.status.success(), "{outside:?}");

    make("");
    assert!(jelly(url, "", &["do", "counter", "add"]).status.success());
    let state = |name: &str| -> Value { ureq::get(&format!("{url}/api/jellies/{name}/state")).call().unwrap().into_json().unwrap() };
    assert_eq!(state("counter"), json!({"n": 1}));
    assert_eq!(state("audit:counter"), json!({}), "the other project's jelly was not touched");
}
