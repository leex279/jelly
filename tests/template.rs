//! Templates: one layout saved once and made in many projects, each copy with
//! its own state, pinned to a version until it is upgraded.

mod common;
use common::Daemon;

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn run(cmd: &mut Command) -> Output {
    cmd.stdin(Stdio::null()).output().unwrap()
}

fn ok(cmd: &mut Command) -> String {
    let out = run(cmd);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// A template folder as `jelly pull` writes it, with a TEMPLATE.md.
fn folder(dir: &Path, view: &str, verbs: &str) {
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("view.html"), view).unwrap();
    std::fs::write(dir.join("verbs.js"), verbs).unwrap();
    std::fs::write(dir.join("state.json"), r#"{"repo": "example/repo", "items": []}"#).unwrap();
    std::fs::write(dir.join("TEMPLATE.md"), "# Factory run\n\nState: `repo` (each project's own), `items`.\n").unwrap();
    std::fs::write(dir.join("assets/logo.svg"), view.len().to_string()).unwrap();
}

fn jelly_of(daemon: &Daemon, id: &str) -> Value {
    ureq::get(&format!("{}/api/jellies/{id}", daemon.url)).call().unwrap().into_json().unwrap()
}

fn asset(daemon: &Daemon, id: &str, file: &str) -> String {
    ureq::get(&format!("{}/j/{id}/assets/{file}", daemon.url)).call().unwrap().into_string().unwrap()
}

#[test]
fn one_template_many_copies_each_pinned_until_upgraded() {
    let daemon = Daemon::start();
    let dir = tempfile::tempdir().unwrap();
    let (v1, v2) = (dir.path().join("v1"), dir.path().join("v2"));
    folder(&v1, "<h1>one</h1>", "const verbs = { add(s, a) { s.items.push(a); } };");
    folder(&v2, "<h1>two</h1>", "const verbs = { add(s, a) { s.items.push(a); }, clear(s) { s.items = []; } };");

    let said = ok(daemon.jelly().args(["template", "factory-run", "--set"]).arg(&v1).args(["--note", "first"]));
    assert!(said.contains("factory-run v1 saved"), "{said}");

    // AC3: one template in two projects, same view and verbs, own state and assets.
    let state = dir.path().join("archon.json");
    std::fs::write(&state, r#"{"repo": "acme/archon", "items": [1]}"#).unwrap();
    ok(daemon.jelly().args(["--project", "archon", "make", "run", "--template", "factory-run", "--state"]).arg(&state));
    let said = ok(daemon.jelly().args(["--project", "shop", "make", "run", "--template", "factory-run@1"]));
    assert!(said.contains("made from template factory-run v1"), "{said}");
    let (a, b) = (jelly_of(&daemon, "archon:run"), jelly_of(&daemon, "shop:run"));
    assert_eq!((a["view"].clone(), a["verbs"].clone()), (b["view"].clone(), b["verbs"].clone()));
    assert_eq!(a["template"], json!({"name": "factory-run", "version": 1}));
    assert_eq!(a["state"]["repo"], "acme/archon");
    assert_eq!(b["state"]["repo"], "example/repo", "without --state, the template's example");
    assert_eq!(a["about"], "Factory run");
    assert_eq!(asset(&daemon, "shop:run", "logo.svg"), "12");
    ok(daemon.jelly().args(["do", "shop:run", "add", "7"]));

    // AC4: a new version changes no copy.
    let said = ok(daemon.jelly().args(["template", "factory-run", "--set"]).arg(&v2).args(["--note", "a clear button"]));
    assert!(said.contains("v2 saved") && said.contains("archon:run") && said.contains("shop:run"), "{said}");
    assert_eq!(jelly_of(&daemon, "shop:run")["view"], "<h1>one</h1>");
    let listed = ok(daemon.jelly().args(["template", "factory-run"]));
    assert!(listed.contains("first") && listed.contains("a clear button") && listed.contains("shop:run v1, 1 behind"), "{listed}");
    let ls = ok(daemon.jelly().args(["--project", "shop", "ls"]));
    assert!(ls.contains("template factory-run v1, 1 behind"), "{ls}");

    // Upgrading one copy moves only it, keeps its state, with an event and an undo step.
    let before = jelly_of(&daemon, "shop:run");
    let said = ok(daemon.jelly().args(["template", "factory-run", "--upgrade", "shop:run"]));
    assert!(said.contains("v1 → v2") && said.contains("jelly look shop:run"), "{said}");
    let after = jelly_of(&daemon, "shop:run");
    assert_eq!(after["view"], "<h1>two</h1>");
    assert_eq!(after["state"], before["state"], "state kept");
    assert_eq!(after["state"]["items"], json!([7]));
    assert_eq!(after["template"]["version"], 2);
    assert_eq!(after["version"].as_u64().unwrap(), before["version"].as_u64().unwrap() + 1);
    assert_eq!(asset(&daemon, "shop:run", "logo.svg"), "12");
    assert_eq!(jelly_of(&daemon, "archon:run")["view"], "<h1>one</h1>", "the other copy waits");
    ok(daemon.jelly().args(["do", "shop:run", "clear"]));

    // --all moves the rest; --to 1 rolls one back.
    let said = ok(daemon.jelly().args(["template", "factory-run", "--upgrade", "--all"]));
    assert!(said.contains("shop:run: already at v2") && said.contains("archon:run: template factory-run v1 → v2"), "{said}");
    assert_eq!(jelly_of(&daemon, "archon:run")["state"]["repo"], "acme/archon");
    ok(daemon.jelly().args(["template", "factory-run", "--upgrade", "archon:run", "--to", "1"]));
    assert_eq!(jelly_of(&daemon, "archon:run")["view"], "<h1>one</h1>");
    assert_eq!(jelly_of(&daemon, "archon:run")["template"]["version"], 1);

    // --out writes a version that --set takes back unchanged.
    let out = dir.path().join("out");
    ok(daemon.jelly().args(["template", "factory-run", "--out"]).arg(&out).args(["--to", "1"]));
    for f in ["view.html", "verbs.js", "TEMPLATE.md", "assets/logo.svg"] {
        assert_eq!(std::fs::read(out.join(f)).unwrap(), std::fs::read(v1.join(f)).unwrap(), "{f}");
    }

    // AC5: removing a template with copies is refused; a shape by hand unlinks a copy and says so.
    let refused = run(daemon.jelly().args(["template", "factory-run", "--rm"]));
    assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("archon:run"));
    std::fs::write(dir.path().join("mine.html"), "<h1>mine</h1>").unwrap();
    let said = ok(daemon.jelly().args(["shape", "shop:run", "--view"]).arg(dir.path().join("mine.html")));
    assert!(said.contains("no longer linked to template factory-run"), "{said}");
    assert_eq!(jelly_of(&daemon, "shop:run")["template"], Value::Null);
    // Linked again with --replace, it keeps its state.
    ok(daemon.jelly().args(["--project", "shop", "make", "run", "--replace", "--template", "factory-run"]));
    let relinked = jelly_of(&daemon, "shop:run");
    assert_eq!((relinked["template"]["version"].clone(), relinked["state"]["items"].clone()), (json!(2), json!([])));
}

#[test]
fn a_template_says_how_to_set_up_a_copys_data_without_giving_it_the_files() {
    let daemon = Daemon::start();
    let dir = tempfile::tempdir().unwrap();
    let v1 = dir.path().join("v1");
    folder(&v1, "<h1>one</h1>", "const verbs = {};");
    std::fs::write(v1.join("SETUP.md"), "# Setup\n\nRun `setup/feed.sh` every 5 minutes with JELLY=project:run.\n").unwrap();
    std::fs::create_dir_all(v1.join("setup")).unwrap();
    std::fs::write(v1.join("setup/feed.sh"), "#!/bin/sh\njelly set \"$JELLY\" --at /items '[]'\n").unwrap();
    std::fs::create_dir_all(v1.join("setup/archon")).unwrap();
    std::fs::write(v1.join("setup/archon/x.yaml"), "name: x
steps: [a, b]
").unwrap();
    ok(daemon.jelly().args(["template", "t", "--set"]).arg(&v1));

    let shown = ok(daemon.jelly().args(["template", "t"]));
    assert!(shown.contains("Setup: v1 says how to feed a copy its data in SETUP.md and setup/ (2 files)"), "{shown}");
    let made = ok(daemon.jelly().args(["--project", "p", "make", "run", "--template", "t"]));
    assert!(made.contains("t says how to feed p:run its data: `jelly template t --out DIR --to 1` writes SETUP.md and setup/ (2 files)"), "{made}");
    // The copy gets the template's assets, never its setup files.
    assert_eq!(asset(&daemon, "p:run", "logo.svg"), "12");
    assert!(ureq::get(&format!("{}/j/p:run/assets/feed.sh", daemon.url)).call().is_err());

    let out = dir.path().join("out");
    let said = ok(daemon.jelly().args(["template", "t", "--out"]).arg(&out));
    assert!(said.contains("SETUP.md  setup/ (2)") && said.contains("follow"), "{said}");
    for f in ["SETUP.md", "setup/feed.sh", "setup/archon/x.yaml"] {
        assert_eq!(std::fs::read(out.join(f)).unwrap(), std::fs::read(v1.join(f)).unwrap(), "{f}");
    }

    // A version without them says nothing about setup.
    let v2 = dir.path().join("v2");
    folder(&v2, "<h1>two</h1>", "const verbs = {};");
    ok(daemon.jelly().args(["template", "t", "--set"]).arg(&v2));
    assert!(!ok(daemon.jelly().args(["template", "t"])).contains("Setup:"));
    assert!(!ok(daemon.jelly().args(["--project", "q", "make", "run", "--template", "t"])).contains("says how to feed"));
}

#[test]
fn verbs_that_do_not_load_are_refused_at_save() {
    let daemon = Daemon::start();
    let dir = tempfile::tempdir().unwrap();
    folder(dir.path(), "<p>x</p>", "const verbs = {");
    let out = run(daemon.jelly().args(["template", "broken", "--set"]).arg(dir.path()));
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("verbs rejected"), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(ok(daemon.jelly().args(["template"])).contains("No templates"));
}

#[test]
fn an_upgrade_is_one_undoable_shape_and_undo_unlinks() {
    let daemon = Daemon::start();
    let dir = tempfile::tempdir().unwrap();
    let (v1, v2) = (dir.path().join("v1"), dir.path().join("v2"));
    folder(&v1, "<h1>one</h1>", "const verbs = {};");
    folder(&v2, "<h1>two</h1>", "const verbs = {};");
    ok(daemon.jelly().args(["template", "t", "--set"]).arg(&v1));
    ok(daemon.jelly().args(["--project", "p", "make", "c", "--template", "t"]));
    ok(daemon.jelly().args(["template", "t", "--set"]).arg(&v2));
    ok(daemon.jelly().args(["template", "t", "--upgrade", "p:c"]));
    ok(daemon.jelly().args(["undo", "p:c"]));
    let j = jelly_of(&daemon, "p:c");
    assert_eq!(j["view"], "<h1>one</h1>");
    assert_eq!(j["template"], Value::Null, "the view taken back is not the version it named");
}

#[test]
fn linking_a_jelly_in_place_keeps_its_history_about_and_assets() {
    let daemon = Daemon::start();
    let dir = tempfile::tempdir().unwrap();
    let (mine, v1) = (dir.path().join("mine"), dir.path().join("v1"));
    folder(&mine, "<h1>mine</h1>", "const verbs = { add(s, a) { s.items.push(a); } };");
    folder(&v1, "<h1>one</h1>", "const verbs = { add(s, a) { s.items.push(a); } };");
    ok(daemon.jelly().args(["--project", "rh", "make", "run", "--from"]).arg(&mine).args(["--about", "Our own report"]));
    ok(daemon.jelly().args(["do", "rh:run", "add", "1"]));
    std::fs::write(dir.path().join("data.json"), "{}").unwrap();
    ok(daemon.jelly().args(["asset", "rh:run"]).arg(dir.path().join("data.json")));
    let before = jelly_of(&daemon, "rh:run");
    ok(daemon.jelly().args(["template", "t", "--set"]).arg(&v1));

    ok(daemon.jelly().args(["--project", "rh", "make", "run", "--replace", "--template", "t"]));
    let after = jelly_of(&daemon, "rh:run");
    assert_eq!(after["template"], json!({"name": "t", "version": 1}));
    assert_eq!(after["view"], "<h1>one</h1>");
    assert_eq!(after["state"], before["state"], "state kept");
    assert_eq!(after["about"], "Our own report", "its about, not the template's");
    assert_eq!(after["version"].as_u64().unwrap(), before["version"].as_u64().unwrap() + 1, "one shape, not a new jelly at v1");
    assert_eq!(asset(&daemon, "rh:run", "data.json"), "{}");
    ok(daemon.jelly().args(["undo", "rh:run"]));
    assert_eq!(jelly_of(&daemon, "rh:run")["view"], "<h1>mine</h1>", "undoable like any shape");

    // --state replaces the state as well.
    std::fs::write(dir.path().join("s.json"), r#"{"repo": "a/b", "items": []}"#).unwrap();
    ok(daemon.jelly().args(["--project", "rh", "make", "run", "--replace", "--template", "t", "--state"]).arg(dir.path().join("s.json")));
    assert_eq!(jelly_of(&daemon, "rh:run")["state"], json!({"repo": "a/b", "items": []}));
}
