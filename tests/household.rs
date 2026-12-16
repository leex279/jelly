mod common;
use common::Daemon;
use serde_json::{json, Value};
use std::path::Path;
use std::process::Output;

fn run(d: &Daemon, home: &Path, args: &[&str]) -> Output {
    common::jelly()
        .env("JELLY_HOME", home)
        .args(["--url", &d.url, "--project", "p", "--as", "worker"])
        .args(args)
        .output()
        .unwrap()
}
fn ok(out: Output) {
    assert!(out.status.success(), "{out:?}");
}
fn block(out: Output) -> Value {
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    let request: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(request["error"], "household_confirmation_required");
    request
}
fn read(d: &Daemon, name: &str) -> Value {
    ureq::get(&format!("{}/api/jellies/{name}", d.url))
        .call()
        .unwrap()
        .into_json()
        .unwrap()
}

#[test]
fn separate_clients_confirm_per_task_and_transfer_without_changing_inbox_or_content() {
    let home = tempfile::tempdir().unwrap();
    let d = Daemon::start_in(home.path());
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let first = |args: &[&str]| run(&d, a.path(), args);
    let second = |args: &[&str]| run(&d, b.path(), args);
    ok(first(&["make", "legacy", "--recipe", "plan"]));
    ok(first(&["identity", "Alex"]));
    assert_ne!(second(&["make", "x", "--recipe", "plan"]).status.code(), Some(0));
    ok(second(&["identity", "Sam"]));
    assert!(read(&d, "p:legacy")["household"]["owner"].is_null());
    ok(first(&["make", "x", "--recipe", "plan"]));
    let before = read(&d, "p:x");
    assert_eq!(before["household"]["creator"], "Alex");
    assert_eq!(before["made_by"], "worker");
    let request = block(second(&["set", "x", "{}"]));
    assert_eq!(request["changes"][0]["owner"], "Alex");
    assert_eq!(read(&d, "p:x"), before);
    let code = request["changes"][0]["confirm"].as_str().unwrap();
    let task = request["task"].as_str().unwrap();
    block(second(&["--task", "other", "--confirm", code, "set", "x", "{}"]));
    block(second(&["--task", task, "--confirm", code, "rm", "x"]));
    block(second(&[
        "--task",
        task,
        "--confirm",
        code,
        "make",
        "x",
        "--recipe",
        "plan",
        "--replace",
    ]));
    block(second(&["--task", task, "--confirm", code, "set", "legacy", "{}"]));
    ok(second(&["--task", task, "--confirm", code, "set", "x", "{}"]));
    ok(second(&["--task", task, "--confirm", code, "undo", "x"]));
    let edited = read(&d, "p:x");
    assert_eq!(edited["state"], before["state"]);
    assert_eq!(edited["household"]["editor"], "Sam");
    assert_eq!(edited["household"]["owner"], "Alex");
    let transfer = block(first(&["owner", "x", "--household"]));
    ok(first(&[
        "--task",
        transfer["task"].as_str().unwrap(),
        "--confirm",
        transfer["changes"][0]["confirm"].as_str().unwrap(),
        "owner",
        "x",
        "--household",
    ]));
    assert_eq!(read(&d, "p:x")["version"], edited["version"]);
    ok(second(&["keep", "x"]));
    d.post(
        "/api/jellies/p:x/owner",
        json!({"by":"person:Alex","owner":"Alex","ownership_seq":read(&d,"p:x")["household"]["ownership_seq"]}),
    );
    block(second(&["--task", task, "--confirm", code, "set", "x", "{}"]));
    let batch = block(second(&["project", "p", "--move", "new"]));
    assert_eq!(batch["changes"].as_array().unwrap().len(), 2);
    drop(d);
    let d = Daemon::start_in(home.path());
    let j = read(&d, "p:x");
    assert_eq!(j["household"]["creator"], "Alex");
    assert_eq!(j["household"]["owner"], "Alex");
    assert_eq!(j["household"]["editor"], "Sam");
    assert!(
        !run(&d, a.path(), &["keep", "x"]).status.success(),
        "a different endpoint must select a profile"
    );
}

#[test]
fn duplicates_are_independent_and_person_attribution_survives_replace() {
    let d = Daemon::start();
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let first = |args: &[&str]| run(&d, a.path(), args);
    let second = |args: &[&str]| run(&d, b.path(), args);
    ok(first(&["identity", "Alex"]));
    ok(second(&["identity", "Sam"]));
    d.post("/api/jellies",json!({"name":"p:x","by":"person:Alex","view":"<p>test</p>","verbs":"const verbs={inc(s){s.n++}}","state":{"n":0}}));
    ok(first(&["do", "x", "inc", "{}"]));
    let asset = a.path().join("photo.txt");
    std::fs::write(&asset, "picture").unwrap();
    ok(first(&["asset", "x", asset.to_str().unwrap()]));
    d.post(
        "/api/jellies/p:x/comment",
        json!({"by":"person:Alex","text":"original"}),
    );
    let src = read(&d, "p:x");
    ok(second(&["duplicate", "x", "copy"]));
    let copy = read(&d, "p:copy");
    for key in ["state", "verbs", "view"] {
        assert_eq!(copy[key], src[key]);
    }
    assert_eq!(copy["comments"], json!([]));
    assert_eq!(copy["household"]["creator"], "Sam");
    assert_eq!(copy["version"], 1);
    assert_eq!(
        ureq::get(&format!("{}/j/p:copy/assets/photo.txt", d.url))
            .call()
            .unwrap()
            .into_string()
            .unwrap(),
        "picture"
    );
    ok(second(&["do", "copy", "inc", "{}"]));
    assert_eq!(read(&d, "p:copy")["household"]["editor"], "Sam");
    assert_eq!(read(&d, "p:x"), src);
    let permit = block(second(&["make", "x", "--recipe", "plan", "--replace"]));
    ok(second(&[
        "--task",
        permit["task"].as_str().unwrap(),
        "--confirm",
        permit["changes"][0]["confirm"].as_str().unwrap(),
        "make",
        "x",
        "--recipe",
        "plan",
        "--replace",
    ]));
    let replaced = read(&d, "p:x");
    assert_eq!(replaced["household"]["creator"], "Alex");
    assert_eq!(replaced["household"]["owner"], "Alex");
    assert_eq!(replaced["household"]["editor"], "Sam");
}

#[test]
fn shaping_and_moving_keep_household_ownership_and_the_real_agent() {
    let d = Daemon::start();
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    ok(run(&d, a.path(), &["identity", "Alex"]));
    ok(run(&d, b.path(), &["identity", "Sam"]));
    ok(run(&d, a.path(), &["make", "x", "--recipe", "plan"]));
    let shape = ["shape", "x", "--about", "Edited"];
    let permit = block(run(&d, b.path(), &shape));
    let mut args = vec![
        "--task",
        permit["task"].as_str().unwrap(),
        "--confirm",
        permit["changes"][0]["confirm"].as_str().unwrap(),
    ];
    args.extend(shape);
    ok(run(&d, b.path(), &args));
    ok(run(&d, a.path(), &["move", "x", "work"]));
    let moved = read(&d, "work:x");
    assert_eq!(moved["household"]["owner"], "Alex");
    assert_eq!(moved["household"]["editor"], "Sam");
    assert_eq!(moved["shaped_by"], "worker");
    let list: Value = ureq::get(&format!("{}/api/jellies", d.url))
        .call()
        .unwrap()
        .into_json()
        .unwrap();
    assert_eq!(list[0]["owner"], "worker");
    args[5] = "work:x";
    block(run(&d, b.path(), &args));
    let stale = ureq::post(&format!("{}/api/jellies/work:x/owner", d.url))
        .send_json(json!({"by":"person:Alex","owner":"Sam","ownership_seq":9999}));
    assert!(matches!(stale, Err(ureq::Error::Status(400, _))));
    assert_eq!(read(&d, "work:x"), moved);
    let events = std::fs::read_to_string(d.home().join("events.jsonl")).unwrap();
    let edit = events
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|e| e["kind"] == "shape" && e["jelly"] == "p:x")
        .unwrap();
    assert_eq!(edit["member"], "Sam");
    assert_eq!(edit["by"], "worker");
    assert!(edit.get("state").is_none());
}
