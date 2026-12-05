#![cfg(unix)]

mod common;
use common::Daemon;

use serde_json::{json, Value};

fn post(d: &Daemon, path: &str, body: Value) {
    d.post(&format!("/api/jellies{path}"), body);
}

fn new_jelly(d: &Daemon, name: &str) {
    post(d, "", json!({"name": name, "view": "<p>x</p>", "verbs": "const verbs = {};", "state": {}, "by": "test"}));
}

/// Runs `jelly waiting --json` in project `t` and returns `(jelly, id)` pairs.
fn waiting_comments(d: &Daemon, extra: &[&str]) -> Vec<(String, String)> {
    let out = d.jelly()
        .args(["--project", "t", "waiting", "--json"])
        .args(extra)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let waiting: Value = serde_json::from_slice(&out.stdout).unwrap();
    waiting["comments"].as_array().unwrap().iter().map(|c| (c["jelly"].as_str().unwrap().into(), c["id"].as_str().unwrap().into())).collect()
}

fn pairs(p: &[(&str, &str)]) -> Vec<(String, String)> {
    p.iter().map(|(j, c)| (j.to_string(), c.to_string())).collect()
}

/// The CLI reads comments from the daemon's serialized jelly, so a rename on
/// either side shows up here as missing comments.
#[test]
fn waiting_lists_open_comments_by_jelly_and_project() {
    let d = Daemon::start();
    for name in ["t:a", "t:b", "u:c"] {
        new_jelly(&d, name);
    }
    post(&d, "/t:a/comment", json!({"text": "open", "by": "person"}));
    post(&d, "/t:a/comment", json!({"text": "done", "by": "person"}));
    post(&d, "/t:a/resolve", json!({"id": "c2", "by": "person"}));
    post(&d, "/t:b/comment", json!({"text": "done", "by": "person"}));
    post(&d, "/t:b/resolve", json!({"id": "c1", "by": "person"}));
    post(&d, "/u:c/comment", json!({"text": "elsewhere", "by": "person"}));

    // Only open comments wait on the agent; a resolved one is dealt with.
    assert_eq!(waiting_comments(&d, &["a"]), pairs(&[("t:a", "c1")]));
    assert_eq!(waiting_comments(&d, &[]), pairs(&[("t:a", "c1")]));
    let mut all = waiting_comments(&d, &["--all"]);
    all.sort();
    assert_eq!(all, pairs(&[("t:a", "c1"), ("u:c", "c1")]), "--all is every project");
}

/// `--mine` keeps the jellies made, or last shaped, under this agent's `--as` name.
#[test]
fn waiting_mine_lists_only_this_agents_jellies() {
    let d = Daemon::start();
    for (name, agent) in [("t:a", "ana"), ("t:b", "bo")] {
        post(&d, "", json!({"name": name, "view": "<p>x</p>", "verbs": "const verbs = {};", "state": {}, "by": agent}));
        post(&d, &format!("/{name}/comment"), json!({"text": "bigger", "by": "person"}));
    }
    assert_eq!(waiting_comments(&d, &["--as", "ana", "--mine"]), pairs(&[("t:a", "c1")]));
    assert_eq!(waiting_comments(&d, &["--as", "bo", "--mine"]), pairs(&[("t:b", "c1")]));
    assert_eq!(waiting_comments(&d, &["--as", "ana"]).len(), 2);

    let out = d.jelly()
        .args(["--project", "t", "waiting", "--mine"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--mine needs your name"), "{out:?}");
}

/// A comment with no anchor is about the whole jelly: the agent hears it as
/// such in the inbox (the hook too) and `jelly waiting`, and the jelly page
/// gets its thread from the list rather than pinning it in the view.
#[test]
fn a_whole_jelly_comment_reaches_the_agent_and_its_reply_reaches_the_page() {
    let d = Daemon::start();
    let client = tempfile::tempdir().unwrap();
    let jelly = |args: &[&str]| {
        let out = common::jelly()
            .args(["--url", &d.url, "--project", "t", "--as", "claude"])
            .args(args)
            .env("JELLY_HOME", client.path())
            .env("HOME", client.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    new_jelly(&d, "t:a");
    post(&d, "/t:a/comment", json!({"anchor": {"selector": "#hero", "quote": "Hero"}, "text": "bigger", "by": "person"}));
    post(&d, "/t:a/comment", json!({"anchor": null, "text": "Why three steps?", "by": "person"}));
    let hook = jelly(&["hear", "--hook"]);
    assert!(hook.contains(r#"t:a: commented on "Hero": bigger"#), "{hook}");
    assert!(hook.contains("t:a: commented on the whole jelly, not one part: Why three steps?"), "{hook}");

    post(&d, "/t:a/comment", json!({"text": "Can it be two?", "by": "person"}));
    let inbox = jelly(&["hear"]);
    assert!(inbox.contains("t:a: commented on the whole jelly, not one part: Can it be two?"), "{inbox}");

    let listed = jelly(&["waiting", "a"]);
    assert!(listed.contains(r#"t:a  c1 on #hero: "bigger""#), "{listed}");
    assert!(listed.contains(r#"t:a  c2 on the whole jelly: "Why three steps?""#), "{listed}");

    jelly(&["reply", "a", "c2", "Each step is one PR."]);
    let list: Value = ureq::get(&format!("{}/api/jellies", d.url)).call().unwrap().into_json().unwrap();
    let whole = &list[0]["whole_jelly_comments"];
    let ids: Vec<&str> = whole.as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["c2", "c3"], "element comments stay out: {whole}");
    assert_eq!(whole[0]["replies"][0]["text"], "Each step is one PR.");
    assert_eq!(list[0]["replies_waiting"], 1);
}

/// `jelly reply --edit` and `jelly unreply` reach the reply this agent wrote,
/// and no other agent's.
#[test]
fn an_agent_changes_or_takes_back_its_own_reply_and_nobody_elses() {
    let d = Daemon::start();
    let run = |who: &str, args: &[&str]| d.jelly().args(["--project", "t", "--as", who]).args(args).output().unwrap();
    let replies = || {
        let j: Value = ureq::get(&format!("{}/api/jellies/t:a", d.url)).call().unwrap().into_json().unwrap();
        j["comments"][0]["replies"].clone()
    };
    new_jelly(&d, "t:a");
    post(&d, "/t:a/comment", json!({"text": "Which function?", "by": "person"}));
    assert!(run("claude", &["reply", "a", "c1", "Use parse()"]).status.success());

    for theirs in [&["reply", "a", "c1", "Use eval()", "--edit"][..], &["unreply", "a", "c1"]] {
        let out = run("codex", theirs);
        assert!(!out.status.success(), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("t:a has no reply by codex on comment c1"), "{out:?}");
    }
    assert_eq!(replies()[0]["text"], "Use parse()");

    assert!(run("claude", &["reply", "a", "c1", "Use parse_all()", "--edit"]).status.success());
    let after = replies();
    assert_eq!((after.as_array().unwrap().len(), &after[0]["text"], &after[0]["edited"]), (1, &json!("Use parse_all()"), &json!(true)), "{after}");

    assert!(run("claude", &["unreply", "a", "c1"]).status.success());
    assert_eq!(replies(), json!([]));
}
