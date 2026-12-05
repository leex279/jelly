#![cfg(unix)]

mod common;
use common::Daemon;

use serde_json::json;
use std::os::unix::fs::PermissionsExt;

/// `jelly hear --wake` returns at once, and the person's Send makes the daemon
/// queue one message to the Codex session that asked. A stub stands in for codex.
#[test]
fn a_send_queues_a_message_to_the_codex_session_that_asked() {
    let home = tempfile::tempdir().unwrap();
    let said = home.path().join("said");
    let codex = home.path().join("codex-stub");
    std::fs::write(&codex, format!("#!/bin/sh\necho \"$@\" >> {}\n", said.display())).unwrap();
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
    let daemon = Daemon::spawn(common::serve(home.path()).env("JELLY_CODEX", &codex));
    let url = daemon.url.clone();
    ureq::post(&format!("{url}/api/jellies"))
        .send_json(json!({"name": "t:plan", "view": "<p>plan</p>", "verbs": "const verbs = {};", "state": {}, "by": "test"})).unwrap();
    let jelly = |args: &[&str], thread: Option<&str>| {
        let mut cmd = common::jelly();
        cmd.args(["--url", &url, "--project", "t"]).args(args);
        if let Some(t) = thread { cmd.env("CODEX_THREAD_ID", t); }
        cmd.output().unwrap()
    };

    let refused = jelly(&["hear", "--wake", "plan"], None);
    assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("jelly hear --wait"), "{refused:?}");

    let asked = jelly(&["hear", "--wake", "plan"], Some("0199-abc"));
    assert!(asked.status.success() && String::from_utf8_lossy(&asked.stdout).contains("presses Send in t:plan"), "{asked:?}");

    let send = |by: &str| { ureq::post(&format!("{url}/api/jellies/t:plan/send")).send_json(json!({"by": by})).unwrap(); };
    send("agent"); // an agent's own send wakes nobody
    send("person");
    send("person"); // the wake was used up by the first
    let mut lines = String::new();
    for _ in 0..50 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        lines = std::fs::read_to_string(&said).unwrap_or_default();
        if !lines.is_empty() { break; }
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    lines = std::fs::read_to_string(&said).unwrap_or(lines);
    assert_eq!(lines.lines().count(), 1, "{lines}");
    assert!(lines.starts_with("queue --thread 0199-abc --message The person pressed Send on t:plan"), "{lines}");
}

/// The session id becomes an argument of `codex queue`. One that would read as
/// a flag, or is not an id at all, is refused.
#[test]
fn a_wake_refuses_an_id_that_is_not_a_session_id() {
    let daemon = Daemon::start();
    let status = |id: &str| match ureq::post(&format!("{}/api/wake", daemon.url)).send_json(json!({"project": "t", "codex_thread": id})) {
        Ok(response) | Err(ureq::Error::Status(_, response)) => response.status(),
        Err(e) => panic!("{e}"),
    };
    for id in ["-x", "a b", ""] {
        assert_eq!(status(id), 400, "{id:?} was accepted");
    }
    assert_eq!(status("0199-abc"), 200);
}
