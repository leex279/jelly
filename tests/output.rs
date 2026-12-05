//! What agents read: commands print one line per item, and --json the full data.

mod common;
use common::Daemon;

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// `jelly ARGS` in project `project`, with `client` as its home.
fn command(daemon: &Daemon, client: &Path, project: &str, args: &[&str]) -> Command {
    let mut command = common::jelly();
    command.args(args)
        .env("JELLY_URL", &daemon.url).env("JELLY_PROJECT", project).env("JELLY_HOME", client)
        .env("HOME", client).stdin(Stdio::null());
    command
}

/// Runs `jelly hear --wait ARGS` while the person clicks on `p:w`, and returns its stdout.
/// It clicks until `wait` exits, because `wait` subscribes some time after it starts.
fn wait(daemon: &Daemon, client: &Path, args: &[&str]) -> String {
    let mut wait = command(daemon, client, "p", &[&["hear", "--wait", "--every"], args].concat())
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while wait.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "jelly hear --wait did not return");
        daemon.post("/api/jellies/p:w/do", json!({"verb": "click", "args": {}, "by": "person"}));
        std::thread::sleep(Duration::from_millis(50));
    }
    stdout(wait.wait_with_output().unwrap())
}

fn stdout(output: std::process::Output) -> String {
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn agent_commands_print_one_line_per_item_and_json_on_request() {
    let temp = tempfile::tempdir().unwrap();
    let client = temp.path().join("client");
    std::fs::create_dir_all(&client).unwrap();
    let daemon = Daemon::start_in(&temp.path().join("daemon"));
    let jelly = |project: &str, args: &[&str]| stdout(command(&daemon, &client, project, args).output().unwrap());
    let parse = |text: String| -> Value { serde_json::from_str(&text).unwrap() };

    daemon.post("/api/jellies", json!({"name": "x", "project": "p", "view": "<ul id=list></ul>", "verbs": "const verbs = {};", "state": {}, "by": "agent"}));
    daemon.post("/api/jellies/p:x/asks", json!({"title": "Which order?", "options": [{"id": "a", "label": "A"}, {"id": "b", "label": "B"}], "recommend": "a", "why": "Oldest first", "by": "agent"}));
    daemon.post("/api/jellies/p:x/comment", json!({"anchor": {"selector": "#list"}, "text": "bigger", "by": "person"}));

    // Asks wait on the person, their comments on the agent: one list says both.
    let both = "on them  p:x  a1 ask \"Which order?\" [a★/b]\non you   p:x  c1 on #list: \"bigger\"\n";
    assert_eq!(jelly("p", &["waiting"]), both);
    assert_eq!(jelly("p", &["waiting", "x"]), both);
    let full = parse(jelly("p", &["waiting", "--json"]));
    assert_eq!((full["asks"].as_array().unwrap().len(), &full["asks"][0]["jelly"]), (1, &json!("p:x")));
    assert_eq!((full["comments"].as_array().unwrap().len(), &full["comments"][0]["text"]), (1, &json!("bigger")));
    assert_eq!(jelly("q", &["waiting"]), "Nothing is waiting in project q (--all for every project).\n");

    let spec = temp.path().join("spec.json");
    std::fs::write(&spec, json!({"title": "Sharing", "questions": [
        {"id": "how", "question": "How?", "options": [{"id": "y", "label": "Yes"}]},
        {"id": "when", "question": "When?", "options": [{"id": "n", "label": "Now"}]},
    ]}).to_string()).unwrap();
    let spec = spec.to_str().unwrap();
    let asked = jelly("p", &["ask", "s", "--spec", spec]);
    let since = asked.split("--since ").nth(1).unwrap().trim_end_matches("`\n");
    let history = std::fs::read_to_string(temp.path().join("daemon/events.jsonl")).unwrap();
    let event: Value = serde_json::from_str(history.lines().last().unwrap()).unwrap();
    assert_eq!(event["kind"], "ask");
    assert_eq!(since, format!("seq:{}", event["seq"]));
    assert_eq!(asked, format!("p:s round 1: asked 2 questions. Answers arrive in `jelly hear`, or block on `jelly hear --wait p:s --since {since}`\n"));
    let full = parse(jelly("p", &["ask", "s", "--spec", spec, "--json"]));
    assert_eq!((full["jelly"].as_str(), full["round"].as_u64(), full["questions"].as_u64()), (Some("p:s"), Some(2), Some(2)));

    daemon.post("/api/jellies", json!({"name": "w", "project": "p", "view": "<p>w</p>", "verbs": "const verbs = {click(s){s.clicks=(s.clicks||0)+1;}};", "state": {}, "by": "agent"}));
    let line = wait(&daemon, &client, &["w"]);
    assert!(line.starts_with("p:w v") && line.ends_with(": person click {}\n") && line.lines().count() == 1, "{line}");
    let full = parse(wait(&daemon, &client, &["w", "--json"]));
    assert_eq!((full["jelly"].as_str(), full["verb"].as_str()), (Some("p:w"), Some("click")));
    assert!(full.get("state").is_none(), "{full}");
}

#[test]
fn item_commands_finish_quietly_with_closed_stdout() {
    let temp = tempfile::tempdir().unwrap();
    let daemon = Daemon::start_in(temp.path());
    daemon.post("/api/jellies", json!({"name":"p:x", "view":"<p>x</p>", "verbs":"const verbs = {};", "by":"agent"}));
    for populated in [false, true] {
        if populated {
            daemon.post("/api/jellies/p:x/asks", json!({"kind":"ask", "title":"Which?", "options":[{"id":"a", "label":"A"}], "by":"agent"}));
            daemon.post("/api/jellies/p:x/comment", json!({"text":"bigger", "by":"person"}));
        }
        for args in [vec!["waiting"], vec!["waiting", "p:x"]] {
            let out = command(&daemon, temp.path(), "p", &args).stdout(common::closed_pipe()).output().unwrap();
            assert!(out.status.success() && out.stderr.is_empty(), "{args:?}: {out:?}");
        }
    }
}
