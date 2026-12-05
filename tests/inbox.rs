mod common;
use common::Daemon;

use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_jelly");

/// Makes `p:sample` and clicks in it as the person.
fn person_event(daemon: &Daemon) -> Value {
    daemon.post("/api/jellies", json!({"name": "sample", "project": "p", "view": "<p>sample</p>", "verbs": "const verbs = {click(s,a){s.clicked=true;}};", "state": {}, "by": "agent"}));
    daemon.post("/api/jellies/p:sample/do", json!({"verb": "click", "args": {}, "by": "person"}))
}

/// `jelly` in project `p`, with `client` as its home.
fn command(daemon: &Daemon, client: &Path) -> Command {
    let mut cmd = common::jelly();
    configure(&mut cmd, &daemon.url, client);
    cmd
}

fn configure(cmd: &mut Command, url: &str, client: &Path) {
    cmd.env("JELLY_URL", url).env("JELLY_PROJECT", "p").env("JELLY_HOME", client)
        .env("HOME", client).stdin(Stdio::null());
}

fn stdout(output: Output) -> String {
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

fn has_event(text: &str) { assert!(text.contains("p:sample: click {}"), "{text}"); }
fn empty(text: &str) { assert_eq!(text.trim(), "Nothing new from the person."); }

#[test]
fn inbox_readers_are_independent_and_daemon_owned() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("daemon");
    let client = temp.path().join("client");
    let daemon = Daemon::start_in(&home);
    person_event(&daemon);
    assert!(!home.join("inbox-readers.json").exists());
    let read = |name: &str| stdout(command(&daemon, &client).env("JELLY_AS", name).arg("hear").output().unwrap());
    for name in ["reader-a", "reader-b"] { has_event(&read(name)); empty(&read(name)); }
    daemon.post("/api/jellies/p:sample/do", json!({"verb": "click", "args": {}, "by": "person"}));
    for name in ["reader-a", "reader-b"] { has_event(&read(name)); empty(&read(name)); }
    assert!(!client.join("inbox-readers.json").exists());
    assert!(home.join("inbox-readers.json").exists());
    stdout(command(&daemon, &client).args(["do", "p:sample", "click"]).output().unwrap());
    let last_event = || -> Value {
        serde_json::from_str(std::fs::read_to_string(home.join("events.jsonl")).unwrap().lines().last().unwrap()).unwrap()
    };
    assert_eq!(last_event()["by"], "agent");
    stdout(command(&daemon, &client).args(["--as", "writer", "do", "p:sample", "click"]).output().unwrap());
    assert_eq!(last_event()["by"], "writer");
    drop(daemon);
    let daemon = Daemon::start_in(&home);
    for name in ["reader-a", "reader-b"] {
        empty(&stdout(command(&daemon, &client).env("JELLY_AS", name).arg("hear").output().unwrap()));
    }
}

/// Two agents share a jelly page: `--mine` shows each the person's actions on its
/// own jellies, and the agent's plain inbox still has everything afterwards.
#[test]
fn inbox_mine_splits_agents_and_keeps_the_full_inbox() {
    let temp = tempfile::tempdir().unwrap();
    let client = temp.path().join("client");
    let daemon = Daemon::start_in(&temp.path().join("daemon"));
    for (name, agent) in [("a", "ana"), ("b", "bo")] {
        daemon.post("/api/jellies", json!({"name": name, "project": "p", "view": "<p>x</p>", "verbs": "const verbs = {click(s){s.n=(s.n||0)+1;}};", "state": {}, "by": agent}));
        daemon.post(&format!("/api/jellies/p:{name}/do"), json!({"verb": "click", "args": {}, "by": "person"}));
    }
    let read = |agent: &str, args: &[&str]| stdout(command(&daemon, &client).env("JELLY_AS", agent).arg("hear").args(args).output().unwrap());
    let ana = read("ana", &["--mine"]);
    assert!(ana.contains("p:a: click") && !ana.contains("p:b:"), "{ana}");
    let bo = read("bo", &["--mine"]);
    assert!(bo.contains("p:b: click") && !bo.contains("p:a:"), "{bo}");
    empty(&read("ana", &["--mine"]));
    let all = read("ana", &[]);
    assert!(all.contains("p:a: click") && all.contains("p:b: click"), "{all}");
}

#[test]
fn inbox_conversations_resume_across_commands_and_hooks() {
    let temp = tempfile::tempdir().unwrap();
    let daemon = Daemon::start_in(&temp.path().join("daemon"));
    person_event(&daemon);
    let client = temp.path().join("client");
    has_event(&stdout(command(&daemon, &client).env("CLAUDE_CODE_SESSION_ID", "conversation-a").arg("hear").output().unwrap()));
    let hook = |id: &str| {
        let mut child = command(&daemon, &client).args(["hear", "--hook"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        write!(child.stdin.take().unwrap(), "{}", json!({"session_id": id, "prompt": "ignored"})).unwrap();
        stdout(child.wait_with_output().unwrap())
    };
    assert_eq!(hook("conversation-a"), "");
    has_event(&hook("conversation-b"));
    empty(&stdout(command(&daemon, &client).env("JELLY_SESSION_ID", "conversation-a").arg("hear").output().unwrap()));
    has_event(&stdout(command(&daemon, &client).env("JELLY_AS", "agent").env("JELLY_SESSION_ID", "conversation-a").arg("hear").output().unwrap()));
    has_event(&stdout(command(&daemon, &client).env("JELLY_AS", "agent").args(["--as", "override", "hear"]).output().unwrap()));
    has_event(&stdout(command(&daemon, &client).env("JELLY_SESSION_ID", "conversation-a").args(["hear", "--session-id", "conversation-c"]).output().unwrap()));
    assert_eq!(stdout(command(&daemon, &client).env("CLAUDE_CODE_SESSION_ID", "conversation-a").args(["hear", "--hook"]).output().unwrap()), "");
    assert_eq!(stdout(command(&daemon, &client).env("JELLY_PROJECT", "").args(["hear", "--hook"]).output().unwrap()), "");

    let mut ordinary = command(&daemon, &client).arg("hear").stdin(Stdio::piped())
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while ordinary.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = ordinary.kill();
            let _ = ordinary.wait();
            panic!("ordinary inbox blocked on open stdin");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    has_event(&stdout(ordinary.wait_with_output().unwrap()));

    let request = json!({"project": "p", "reader": {"kind": "conversation", "id": "concurrent"}});
    let url = format!("{}/api/inbox", daemon.url);
    let responses = std::thread::scope(|scope| {
        let reads: Vec<_> = (0..2).map(|_| scope.spawn(|| -> Value {
            ureq::post(&url).send_json(request.clone()).unwrap().into_json().unwrap()
        })).collect();
        reads.into_iter().map(|t| t.join().unwrap()["events"].as_array().unwrap().len()).sum::<usize>()
    });
    assert_eq!(responses, 2);
}

#[cfg(unix)]
#[test]
fn inbox_parent_lifetime_and_fresh_shell_conversations() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("daemon");
    let daemon = Daemon::start_in(&home);
    person_event(&daemon);
    let client = temp.path().join("client");
    let shell = |session: Option<&str>| {
        let mut cmd = common::plain("sh");
        configure(&mut cmd, &daemon.url, &client);
        cmd.env("JELLY_TEST_BIN", BIN).args(["-c", "\"$JELLY_TEST_BIN\" hear; \"$JELLY_TEST_BIN\" hear; :"]);
        if let Some(session) = session { cmd.env("JELLY_SESSION_ID", session); }
        stdout(cmd.output().unwrap())
    };
    for _ in 0..2 {
        let result = shell(None);
        has_event(&result);
        assert_eq!(result.matches("p:sample: click {}").count(), 1);
        assert!(result.contains("Nothing new from the person."));
    }
    has_event(&shell(Some("resumed")));
    assert_eq!(shell(Some("resumed")).matches("Nothing new from the person.").count(), 2);
    let records: Vec<Value> = serde_json::from_slice(&std::fs::read(home.join("inbox-readers.json")).unwrap()).unwrap();
    let parents: Vec<_> = records.iter().filter(|c| c["reader"]["kind"] == "parent").collect();
    assert_eq!(parents.len(), 2);
    assert!(parents.iter().all(|c| c["reader"]["start_time"].as_u64().unwrap() > 0));
}

#[test]
fn inbox_daemon_failures_are_visible_in_hooks() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("daemon");
    let daemon = Daemon::start_in(&home);
    person_event(&daemon);
    std::fs::create_dir(home.join("inbox-readers.json")).unwrap();
    let client = temp.path().join("client");
    let result = command(&daemon, &client).args(["--as", "a", "hear"]).output().unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("could not read inbox"));
    assert!(stdout(command(&daemon, &client).args(["--as", "a", "hear", "--hook"]).output().unwrap()).contains("jelly hear failed: could not read inbox"));
    std::fs::remove_dir(home.join("inbox-readers.json")).unwrap();
    let log = std::fs::read_to_string(home.join("events.jsonl")).unwrap();
    let event: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    // A line that is not an event: every such line fails the same parse, which
    // the store's own tests cover line by line.
    let mut malformed = event.clone();
    malformed.as_object_mut().unwrap().remove("seq");
    std::fs::write(home.join("events.jsonl"), format!("{malformed}\n{log}")).unwrap();
    let result = command(&daemon, &client).args(["--as", "a", "hear"]).output().unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("could not read inbox"));
    for _ in 0..2 {
        let warning = stdout(command(&daemon, &client).args(["--as", "a", "hear", "--hook"]).output().unwrap());
        assert!(warning.contains("jelly hear failed: could not read inbox"), "{warning}");
    }
    assert!(!home.join("inbox-readers.json").exists());
    std::fs::write(home.join("events.jsonl"), log).unwrap();
    has_event(&stdout(command(&daemon, &client).args(["--as", "a", "hear"]).output().unwrap()));
    assert_eq!(stdout(command(&daemon, &client).args(["--as", "a", "hear", "--hook"]).output().unwrap()), "");
    // With no daemon, `hear` fails. That the hook then says nothing is in inbox_hook.rs.
    let url = daemon.url.clone();
    drop(daemon);
    let mut cmd = common::jelly();
    configure(&mut cmd, &url, &client);
    assert!(!cmd.args(["--as", "a", "hear"]).output().unwrap().status.success());
}

#[test]
fn inbox_missing_indexed_log_reports_failure_and_replays_after_restoration() {
    let temp = tempfile::tempdir().unwrap();
    let daemon = Daemon::start_in(temp.path());
    let request = json!({"project": "p", "reader": {"kind": "named", "name": "retry"}});
    let event = person_event(&daemon);
    let first = daemon.post("/api/inbox", request);
    assert_eq!(first["events"][0]["seq"], event["seq"]);
    let cursors = temp.path().join("inbox-readers.json");
    let saved_cursors = std::fs::read(&cursors).unwrap();
    let path = temp.path().join("events.jsonl");
    let saved_log = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    for reader in ["fresh", "retry"] {
        let failed = command(&daemon, temp.path()).args(["--as", reader, "hear"]).output().unwrap();
        assert!(!failed.status.success());
        assert!(String::from_utf8_lossy(&failed.stderr).contains("could not read inbox"));
        let warning = stdout(command(&daemon, temp.path()).args(["--as", reader, "hear", "--hook"]).output().unwrap());
        assert!(warning.contains("jelly hear failed: could not read inbox"), "{warning}");
        assert_eq!(std::fs::read(&cursors).unwrap(), saved_cursors);
    }
    std::fs::write(&path, saved_log).unwrap();
    for reader in ["fresh", "retry"] {
        has_event(&stdout(command(&daemon, temp.path()).args(["--as", reader, "hear"]).output().unwrap()));
        empty(&stdout(command(&daemon, temp.path()).args(["--as", reader, "hear"]).output().unwrap()));
    }
}

#[test]
fn inbox_uncommitted_reads_replay_and_commits_preserve_new_events() {
    let temp = tempfile::tempdir().unwrap();
    let daemon = Daemon::start_in(temp.path());
    let event = person_event(&daemon);
    let request = json!({"project": "p", "reader": {"kind": "named", "name": "retry"}});
    let first = daemon.post("/api/inbox", request.clone());
    assert_eq!(first["events"][0]["seq"], event["seq"]);
    assert_eq!(daemon.post("/api/inbox", request.clone()), first);
    let later = daemon.post("/api/jellies/p:sample/do", json!({"verb": "click", "args": {}, "by": "person"}));
    let mut commit = request.clone();
    commit["through"] = first["through"].clone();
    daemon.post("/api/inbox/commit", commit.clone());
    let next = daemon.post("/api/inbox", request.clone());
    assert_eq!(next["events"].as_array().unwrap().len(), 1);
    assert_eq!(next["events"][0]["seq"], later["seq"]);
    let mut newer = commit.clone();
    newer["through"] = next["through"].clone();
    daemon.post("/api/inbox/commit", newer);
    daemon.post("/api/inbox/commit", commit);
    assert!(daemon.post("/api/inbox", request)["events"].as_array().unwrap().is_empty());
}

#[test]
fn inbox_failed_progress_commit_reports_failure_and_replays() {
    let temp = tempfile::tempdir().unwrap();
    let daemon = Daemon::start_in(temp.path());
    person_event(&daemon);
    let read = |hook: bool| {
        let mut cmd = command(&daemon, temp.path());
        cmd.args(["--as", "retry", "hear"]);
        if hook { cmd.arg("--hook"); }
        cmd.output().unwrap()
    };
    has_event(&stdout(read(false)));
    daemon.post("/api/jellies/p:sample/do", json!({"verb": "click", "args": {}, "by": "person"}));
    let saved = std::fs::read(temp.path().join("inbox-readers.json")).unwrap();
    let tmp = temp.path().join("inbox-readers.json.tmp");
    std::fs::create_dir(&tmp).unwrap();
    let failed = read(false);
    assert!(!failed.status.success());
    has_event(std::str::from_utf8(&failed.stdout).unwrap());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("could not commit inbox progress"));
    let hook = stdout(read(true));
    has_event(&hook);
    assert!(hook.contains("jelly hear failed: could not commit inbox progress"));
    assert_eq!(std::fs::read(temp.path().join("inbox-readers.json")).unwrap(), saved);
    std::fs::remove_dir(tmp).unwrap();
    has_event(&stdout(read(false)));
    empty(&stdout(read(false)));
}

#[test]
fn closed_stdout_leaves_inbox_events_available_for_retry() {
    let temp = tempfile::tempdir().unwrap();
    let daemon = Daemon::start_in(temp.path());
    person_event(&daemon);
    for hook in [false, true] {
        let mut cmd = command(&daemon, temp.path());
        cmd.args(["--as", "retry", "hear"]).stdout(common::closed_pipe());
        if hook { cmd.arg("--hook"); }
        let out = cmd.output().unwrap();
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    }
    has_event(&stdout(command(&daemon, temp.path()).args(["--as", "retry", "hear"]).output().unwrap()));
    empty(&stdout(command(&daemon, temp.path()).args(["--as", "retry", "hear"]).output().unwrap()));
}
