mod common;
use common::Daemon;

use serde_json::{json, Value};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// A daemon with one jelly, `test:plan`, and an agent in project `test`.
struct Plan {
    daemon: Daemon,
    url: String,
}

impl Plan {
    fn start() -> Self {
        let daemon = Daemon::start();
        let plan = Self { url: daemon.url.clone(), daemon };
        plan.post("/api/jellies", json!({"name": "plan", "project": "test", "view": "<p>Choose</p>", "verbs": "const verbs = { tick(s) { s.n = (s.n || 0) + 1; } };", "state": {}, "by": "agent"}));
        plan
    }

    fn post(&self, path: &str, value: Value) -> Value {
        self.daemon.post(path, value)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.daemon.jelly();
        command.args(["--project", "test", "--as", "agent"]).args(args);
        command
    }

    fn cli(&self, args: &[&str]) -> Output { self.command(args).output().unwrap() }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.cli(args);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8(output.stdout).unwrap()
    }

    fn log(&self) -> Vec<Value> {
        std::fs::read_to_string(self.daemon.home().join("events.jsonl")).unwrap().lines()
            .map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    fn wait(&self, token: &str) -> Value {
        serde_json::from_str(&self.ok(&["hear", "--wait", "--every", "--json", "plan", "--since", token, "--timeout", "0"])).unwrap()
    }
}

fn token(output: &str) -> &str { output.split("since ").last().unwrap().trim() }

#[test]
fn answers_completed_before_wait_are_replayed_in_all_attention_forms() {
    let daemon = Plan::start();
    let cases = [
        (vec!["ask", "plan", "Which?", "--option", "a=Quiet", "--option", "b=Bold", "--recommend", "a", "--why", "Calmer"], json!({"option": "a", "text": "larger please", "by": "person"})),
        (vec!["ask", "plan", "Anything missing?"], json!({"text": "more space", "by": "person"})),
        (vec!["ask", "plan", "Check links", "--seen"], json!({"by": "person"})),
    ];
    for (args, answer) in cases {
        let output = daemon.ok(&args);
        assert!(output.contains("it shows in jelly's stack of questions"), "{output}");
        let asked = daemon.log().pop().unwrap();
        assert_eq!(token(&output), format!("seq:{}", asked["seq"]));
        let id = asked["args"]["id"].as_str().unwrap();
        let answered = daemon.post(&format!("/api/jellies/test:plan/asks/{id}/answer"), answer);
        let mut expected = answered.clone();
        // What a live listener gets and the log does not.
        expected.as_object_mut().unwrap().remove("state");
        expected.as_object_mut().unwrap().remove("unsent");
        assert_eq!(daemon.wait(token(&output)), expected);
        let line = daemon.ok(&["hear", "--wait", "--every", "plan", "--since", token(&output), "--timeout", "0"]);
        assert!(line.starts_with(&format!("test:plan v{}: person answered {id} ", expected["version"])), "{line}");
        assert_eq!(line.lines().count(), 1);
        let timeout = daemon.cli(&["hear", "--wait", "--every", "--json", "plan", "--since", &format!("seq:{}", answered["seq"]), "--timeout", "0"]);
        assert_eq!(timeout.status.code(), Some(2));
        assert!(timeout.stdout.is_empty());
    }
    assert!(daemon.log().iter().all(|ev| ev.get("state").is_none() && ev.get("unsent").is_none()));
}

#[test]
fn mutation_tokens_and_spec_rounds_refer_to_their_own_events() {
    let daemon = Plan::start();
    for args in [vec!["do", "plan", "tick"], vec!["shape", "plan", "--about", "updated"]] {
        let output = daemon.ok(&args);
        assert_eq!(token(&output), format!("seq:{}", daemon.log().last().unwrap()["seq"]));
    }
    let spec = daemon.daemon.home().join("spec.json");
    std::fs::write(&spec, json!({"title": "Choice", "questions": [{"id": "one", "question": "Which?", "options": [{"id": "a", "label": "Quiet"}]}]}).to_string()).unwrap();
    for round in 1..=2 {
        let output: Value = serde_json::from_str(&daemon.ok(&["ask", "sharing", "--spec", spec.to_str().unwrap(), "--json"])).unwrap();
        let log = daemon.log();
        let event = log.last().unwrap();
        assert_eq!(event["kind"], "ask");
        assert_eq!(output["round"], round);
        assert_eq!(output["jelly"], "test:sharing");
        assert_eq!(output["since"], format!("seq:{}", event["seq"]));
        assert!(output["next"].as_str().unwrap().contains(&format!("--since {}", output["since"].as_str().unwrap())));
        if round == 2 {
            assert!(log.iter().any(|e| e["kind"] == "unask"));
            let shown: Value = ureq::get(&format!("{}/api/jellies/test:sharing", daemon.url)).call().unwrap().into_json().unwrap();
            let item = shown["asks"].as_array().unwrap().iter().find(|a|
                a["anchor"]["selector"] == "#q-one" && a["group"] == "round-2").unwrap();
            assert_eq!(item["id"], "a2");
            daemon.post(&format!("/api/jellies/test:sharing/asks/{}/answer", item["id"].as_str().unwrap()), json!({"option": "a", "by": "person"}));
            let answer: Value = serde_json::from_str(&daemon.ok(&["hear", "--wait", "--every", "--json", "sharing", "--since", output["since"].as_str().unwrap(), "--timeout", "0"])).unwrap();
            assert_eq!(answer["args"]["id"], item["id"]);
            assert_eq!(answer["args"]["group"], "round-2");
        }
    }
    let bad_name = daemon.cli(&["hear", "--wait", "--every", "--json", "missing", "--since", "seq:0", "--timeout", "10"]);
    assert_eq!(bad_name.status.code(), Some(1));
    for bad in ["v2", "seq:-1", "seq:", "seq:+2", "seq:18446744073709551616"] {
        let result = daemon.cli(&["hear", "--wait", "--every", "--json", "plan", "--since", bad]);
        // A bad argument is not a timeout: only "nobody acted in time" exits 2.
        assert_eq!(result.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&result.stderr).contains("use seq:N"));
    }
    let too_long = daemon.cli(&["hear", "--wait", "--every", "--json", "plan", "--since", "seq:0", "--timeout", "18446744073709551615"]);
    assert_eq!(too_long.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&too_long.stderr).contains("timeout is too large"));
    for query in ["since=0", "since=0&by=", "since=no&by=agent"] {
        assert!(ureq::get(&format!("{}/api/wait?{query}", daemon.url)).call().is_err());
    }
}

#[test]
fn a_wait_without_since_starts_now_and_since_timeout_keeps_its_diagnostic() {
    let daemon = Plan::start();
    let asked = daemon.ok(&["ask", "plan", "Which?"]);
    daemon.post("/api/jellies/test:plan/asks/a1/answer", json!({"text": "yes", "by": "person"}));
    let timeout = daemon.cli(&["hear", "--wait", "--every", "--json", "plan", "--timeout", "1"]);
    assert_eq!(timeout.status.code(), Some(2));
    assert!(timeout.stdout.is_empty());
    assert!(daemon.wait(token(&asked)).get("state").is_none());

    for since_mode in [false, true] {
        let head = format!("seq:{}", daemon.log().last().unwrap()["seq"]);
        let mut args = vec!["hear", "--wait", "--every", "--json", "plan", "--timeout", "3"];
        if since_mode { args.extend(["--since", &head]); }
        let mut child = daemon.command(&args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() && Instant::now() < end {
            daemon.post("/api/jellies/test:plan/do", json!({"verb": "tick", "by": "person"}));
            std::thread::sleep(Duration::from_millis(20));
        }
        if child.try_wait().unwrap().is_none() {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("live wait did not finish");
        }
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let event: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(event["by"], "person");
        assert!(event.get("state").is_none());
    }

    let head = daemon.log().last().unwrap()["seq"].clone();
    let mut child = daemon.command(&["hear", "--wait", "--every", "--json", "plan", "--since", &format!("seq:{head}"), "--timeout", "1"])
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(4);
    while child.try_wait().unwrap().is_none() && Instant::now() < end {
        daemon.post("/api/jellies/test:plan/do", json!({"verb": "tick", "by": "agent"}));
        std::thread::sleep(Duration::from_millis(20));
    }
    if child.try_wait().unwrap().is_none() { child.kill().unwrap(); child.wait().unwrap(); panic!("ignored events extended timeout"); }
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(String::from_utf8(output.stderr).unwrap().trim(), "jelly: nobody changed test:plan in time");
    assert!(daemon.log().iter().all(|ev| ev.get("state").is_none() && ev.get("unsent").is_none()));
}

#[test]
fn historical_short_names_keep_the_current_project_after_removal() {
    for other_exists in [false, true] {
        let daemon = Plan::start();
        let asked = daemon.ok(&["ask", "plan", "Which?"]);
        let answer = daemon.post("/api/jellies/test:plan/asks/a1/answer", json!({"text": "yes", "by": "person"}));
        ureq::delete(&format!("{}/api/jellies/test:plan?by=agent", daemon.url)).call().unwrap();
        if other_exists {
            daemon.post("/api/jellies", json!({"name": "plan", "project": "other", "view": "", "verbs": "const verbs = {};", "state": {}, "by": "person"}));
        }
        assert_eq!(daemon.wait(token(&asked))["seq"], answer["seq"]);
    }
}

#[test]
fn reading_through_an_intervening_change_reaches_the_answer() {
    let daemon = Plan::start();
    let asked = daemon.ok(&["ask", "plan", "Which?"]);
    let change = daemon.post("/api/jellies/test:plan/do", json!({"verb": "tick", "by": "person"}));
    let answer = daemon.post("/api/jellies/test:plan/asks/a1/answer", json!({"text": "yes", "by": "person"}));
    let first = daemon.wait(token(&asked));
    assert_eq!(first["seq"], change["seq"]);
    assert_eq!(daemon.wait("seq:0")["seq"], change["seq"], "from the beginning, the agent's own events are passed over");
    assert_ne!(first["kind"], "answer");
    let next = daemon.wait(&format!("seq:{}", first["seq"]));
    assert_eq!(next["seq"], answer["seq"]);
    assert_eq!(next["kind"], "answer");
    assert_eq!(next["args"]["id"], "a1");
}

#[test]
fn an_unrelated_cursor_cannot_override_the_current_project() {
    for remove_local in [false, true] {
        let daemon = Plan::start();
        daemon.post("/api/jellies", json!({"name": "remote", "project": "test", "view": "", "verbs": "const verbs = {};", "state": {}, "by": "agent"}));
        daemon.ok(&["ask", "test:remote", "Which?"]);
        let cursor = daemon.post("/api/jellies", json!({"name": "remote", "project": "other", "view": "", "verbs": "const verbs = {};", "state": {}, "by": "agent"}));
        let answer = daemon.post("/api/jellies/test:remote/asks/a1/answer", json!({"text": "local answer", "by": "person"}));
        if remove_local {
            ureq::delete(&format!("{}/api/jellies/test:remote?by=agent", daemon.url)).call().unwrap();
        }
        daemon.post("/api/jellies/other:remote/asks", json!({"title": "Other question?", "by": "person"}));
        let result: Value = serde_json::from_str(&daemon.ok(&["hear", "--wait", "--every", "--json", "remote", "--since", &format!("seq:{}", cursor["seq"]), "--timeout", "0"])).unwrap();
        assert_eq!(result["seq"], answer["seq"]);
        assert_eq!(result["jelly"], "test:remote");
    }
}
