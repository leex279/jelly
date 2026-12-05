#![cfg(unix)]

mod common;
use common::Daemon;

use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::process::Output;
use std::time::Duration;

/// Starts a daemon whose headless browser is a stub that sends no snapshot,
/// so an ask with `--at` returns only after the anchor check gives up.
fn daemon() -> (Daemon, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let browser = dir.path().join("browser");
    std::fs::write(&browser, "#!/bin/sh\nsleep 1\n").unwrap();
    std::fs::set_permissions(&browser, std::fs::Permissions::from_mode(0o755)).unwrap();
    let d = Daemon::spawn(common::serve(&dir.path().join("jelly")).env("JELLY_CHROME", &browser));
    d.post("/api/jellies", json!({"name": "t:q", "view": "<p id=x>x</p>", "verbs": "const verbs = {};", "state": {}, "by": "test"}));
    (d, dir)
}

/// On the first ask event, waits `after`, then posts `action` to that
/// item as the person would.
fn react(url: &str, after: Duration, action: &'static str, body: Value) -> std::thread::JoinHandle<()> {
    let url = url.to_string();
    let resp = ureq::get(&format!("{url}/api/events?jelly=t:q")).call().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(resp.into_reader()).lines() {
            let line = line.unwrap();
            let Some(data) = line.strip_prefix("data:") else { continue };
            let ev: Value = serde_json::from_str(data.trim()).unwrap();
            if ev["kind"] == "ask" {
                let item = ev["args"]["id"].as_str().unwrap();
                std::thread::sleep(after);
                ureq::post(&format!("{url}/api/jellies/t:q/asks/{item}/{action}")).send_json(body).unwrap();
                return;
            }
        }
    })
}

fn ask(url: &str, extra: &[&str]) -> Output {
    common::jelly()
        .args(["--url", url, "ask", "t:q", "Q", "--option", "a=A", "--option", "b=B", "--wait"])
        .args(extra)
        .output()
        .unwrap()
}

#[test]
fn an_answer_given_before_the_asker_listens_is_returned() {
    let (d, _dir) = daemon();
    let person = react(&d.url, Duration::ZERO, "answer", json!({"option": "b", "text": "keep it short", "by": "person"}));
    let out = ask(&d.url, &["--at", "#x", "--timeout", "20"]);
    person.join().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "a1 answered: b · \"keep it short\"\n");
}

#[test]
fn an_answer_given_while_the_asker_listens_is_returned() {
    let (d, _dir) = daemon();
    // Ample time for the asker to subscribe and find the item still open.
    let person = react(&d.url, Duration::from_secs(2), "answer", json!({"option": "a", "by": "person"}));
    let out = ask(&d.url, &["--timeout", "20"]);
    person.join().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "a1 answered: a\n");
}

/// `ask --seen` takes no options; the person can answer with nothing.
#[test]
fn a_seen_ask_answered_with_nothing_prints_seen() {
    let (d, _dir) = daemon();
    let person = react(&d.url, Duration::ZERO, "answer", json!({"by": "person"}));
    let out = common::jelly()
        .args(["--url", &d.url, "ask", "t:q", "Check the list", "--seen", "--wait", "--timeout", "20"])
        .output().unwrap();
    person.join().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "a1 answered: seen\n");
}

#[test]
fn a_withdrawn_ask_returns_and_json_prints_the_item() {
    let (d, _dir) = daemon();
    let other = react(&d.url, Duration::ZERO, "unask", json!({"by": "other"}));
    let out = ask(&d.url, &["--json", "--timeout", "20"]);
    other.join().unwrap();
    assert!(out.status.success(), "{out:?}");
    let item: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(item["id"], "a1");
    assert_eq!(item["jelly"], "t:q");
    assert_eq!(item["unasked"]["by"], "other");
}

#[test]
fn an_unanswered_ask_times_out_with_exit_2() {
    let (d, _dir) = daemon();
    let out = ask(&d.url, &["--timeout", "1"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
}

#[test]
fn answered_ask_exits_quietly_with_closed_stdout() {
    let (d, _dir) = daemon();
    let person = react(&d.url, Duration::ZERO, "answer", json!({"option":"a", "by":"person"}));
    let out = common::jelly()
        .args(["--url", &d.url, "ask", "t:q", "Q", "--option", "a=A", "--wait", "--timeout", "20"])
        .stdout(common::closed_pipe()).output().unwrap();
    person.join().unwrap();
    assert!(out.status.success(), "{out:?}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("asked a1") && !stderr.contains("panicked"), "{stderr}");
}
