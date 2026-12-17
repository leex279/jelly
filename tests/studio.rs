mod common;

use common::Daemon;
use serde_json::{json, Value};

fn run(d: &Daemon, args: &[&str]) -> String {
    let output = d.jelly().args(["--project", "learn"]).args(args).output().unwrap();
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

fn get(d: &Daemon, path: &str) -> Value {
    ureq::get(&format!("{}{path}", d.url)).call().unwrap().into_json().unwrap()
}

#[test]
fn studio_shows_readable_titles_and_pulse_frames_without_renaming_recipes() {
    let d = Daemon::start();
    let recipes = get(&d, "/api/recipes");
    let items = recipes.as_array().unwrap();
    assert!(items.iter().any(|r| r["name"] == "video-review" && r["title"] == "Video Review"));
    for item in items {
        let id = item["name"].as_str().unwrap();
        let title = item["title"].as_str().unwrap();
        assert_ne!(title, id);
        assert!(title.starts_with(char::is_uppercase), "{id}: {title}");
        assert!(item["about"].as_str().unwrap().starts_with(char::is_uppercase), "{id}");
        let preview = ureq::get(&format!("{}/api/preview/recipe/{id}", d.url))
            .call().unwrap().into_string().unwrap();
        run(&d, &["make", id, "--recipe", id]);
        let made = get(&d, &format!("/api/jellies/learn:{id}"));
        for html in [preview.as_str(), made["view"].as_str().unwrap()] {
            if id == "compare" {
                assert!(html.contains(r#"<jelly-compare class="pulse">"#));
                assert!(html.contains(r#"<html lang="en">"#));
            } else {
                assert!(html.contains(r#"class="jy pulse"#), "{id}");
            }
        }
    }
}

#[test]
fn studio_presets_preview_and_make_independent_project_aware_examples() {
    let d = Daemon::start();
    let library = get(&d, "/api/designs");
    let presets = library.as_array().unwrap();
    assert_eq!(presets.len(), 10);
    for (recipe, verb, index) in [
        ("lesson","choose",0), ("flashcards","flip",0), ("architecture","advance",0),
        ("network","route",1), ("mockup","layout",1), ("checklist","toggle",0),
        ("matrix","prioritize",1), ("experiment","inspect",0), ("storyboard","ready",0),
        ("roadmap","toggle",0),
    ] {
        let preset = presets.iter().find(|p| p["example"] == recipe).unwrap();
        let design = preset["name"].as_str().unwrap();
        let preview = ureq::get(&format!("{}/api/preview/recipe/{recipe}?design={design}", d.url))
            .call().unwrap().into_string().unwrap();
        assert!(preview.contains("assets/design.css"));
        run(&d, &["design","--use",design]);
        run(&d, &["make",recipe,"--recipe",recipe]);
        let path = format!("/api/jellies/learn:{recipe}");
        let before = get(&d, &path);
        assert!(before["template"].is_null());
        let css = ureq::get(&format!("{}/j/learn:{recipe}/assets/design.css", d.url))
            .call().unwrap().into_string().unwrap();
        for token in ["--color-background:", "--color-primary:", "--font-display:", "--shape-radius:"] {
            assert!(css.contains(token), "{design} needs {token}");
        }
        d.post(&format!("{path}/do"), json!({"by":"person","verb":verb,"args":{"index":index}}));
        assert_ne!(before["state"], get(&d, &path)["state"], "{recipe}");
        run(&d, &["undo", recipe]);
        assert_eq!(before["state"], get(&d, &path)["state"], "{recipe} undo");
    }
}

#[test]
fn household_design_wins_over_preset_without_duplicating_it() {
    let d = Daemon::start();
    let url = format!("{}/api/designs/archon", d.url);
    let original = ureq::get(&url).call().unwrap().into_string().unwrap();
    assert!(ureq::delete(&url).call().is_err());
    ureq::put(&url).send_string("# Household").unwrap();
    assert_eq!(ureq::get(&url).call().unwrap().into_string().unwrap(), "# Household");
    assert_eq!(get(&d, "/api/designs").as_array().unwrap().len(), 10);
    ureq::delete(&url).call().unwrap();
    assert_eq!(ureq::get(&url).call().unwrap().into_string().unwrap(), original);
}

#[test]
fn explicit_chat_answer_clears_only_the_matching_ask() {
    let d = Daemon::start();
    run(&d, &["identity", "Thomas"]);
    run(&d, &["make", "review", "--recipe", "compare"]);
    run(&d, &["ask", "review", "Which?", "--option", "mix=Combined", "--option", "a=Gallery"]);
    run(&d, &["ask", "review", "Checked?", "--seen"]);
    let hook = run(&d, &["hear", "--hook"]);
    assert!(hook.contains("jelly answer") && hook.contains("learn:review"));
    let bad = |option: &str| d.jelly().args(["answer", "learn:review", "a1", "--option", option]).output().unwrap();
    assert!(!bad("missing").status.success());
    run(&d, &["answer", "review", "a1", "--option", "mix", "--text", "Variant D"]);
    assert!(!bad("a").status.success());
    let open = get(&d, "/api/asks");
    assert_eq!(open.as_array().unwrap().len(), 1);
    assert_eq!(open[0]["id"], "a2");
    let answer = &get(&d, "/api/asks?answered=true")[0]["answer"];
    assert_eq!(answer["option"], "mix");
    assert_eq!(answer["text"], "Variant D");
    assert_eq!(answer["by"], "person:Thomas");
    run(&d, &["answer", "review", "a2", "--seen"]);
    assert_eq!(get(&d, "/api/asks"), json!([]));
}

#[test]
fn studio_previews_preferences_and_creation() {
    let d = Daemon::start();
    d.post("/api/projects", json!({"name":"learn"}));
    let url = format!("{}/api/projects/learn/templates", d.url);
    let prefs = json!({"default":"report","pinned":["report"]});
    assert!(ureq::put(&url).send_json(prefs.clone()).is_err());
    let save = || ureq::put(&format!("{}/api/templates/report", d.url))
        .send_json(json!({"by":"person","view":"<p>Preview</p>","verbs":"const verbs = {};","state":{"count":3}})).unwrap();
    save();
    ureq::put(&url).send_json(prefs.clone()).unwrap();
    assert_eq!(get(&d,"/api/projects/learn/templates"), prefs);
    assert!(ureq::delete(&format!("{}/api/templates/report", d.url)).call().is_err());
    for path in ["template/report","recipe/compare"] {
        let r = ureq::get(&format!("{}/api/preview/{path}", d.url)).call().unwrap();
        assert!(r.all("content-security-policy").iter().any(|v| v.contains("sandbox allow-scripts")));
        assert!(r.into_string().unwrap().contains("window.__JELLY__"));
    }
    assert_eq!(get(&d,"/api/jellies"), json!([]));
    run(&d,&["make","first"]);
    save();
    run(&d,&["make","second"]);
    assert_eq!(get(&d,"/api/jellies/learn:first")["template"]["version"], 1);
    assert_eq!(get(&d,"/api/jellies/learn:second")["template"]["version"], 2);
    run(&d,&["make","other","--recipe","compare"]);
    assert!(get(&d,"/api/jellies/learn:other")["template"].is_null());
    d.post("/api/recipes/compare", json!({"project":"learn","name":"independent","by":"person"}));
    assert!(get(&d,"/api/jellies/learn:independent")["template"].is_null());
    assert!(!get(&d,"/api/jellies/learn:independent/assets").as_array().unwrap().is_empty());
    d.post("/api/projects", json!({"name":"merged"}));
    d.post("/api/projects/learn/move", json!({"to":"merged","by":"person"}));
    assert_eq!(get(&d,"/api/projects/merged/templates"), prefs);
    assert_eq!(get(&d,"/api/projects")[0]["templates"], prefs);
}

#[test]
fn everyday_progress_and_bookmarks_follow_the_actor() {
    let d = Daemon::start();
    for (recipe, verb, group, field) in [
        ("lesson", "choose", "learners", "choice"),
        ("network", "route", "learners", "route"),
        ("handbook", "bookmark", "bookmarks", ""),
        ("flashcards", "flip", "learners", "revealed"),
    ] {
        run(&d, &["make", recipe, "--recipe", recipe]);
        let path = format!("/api/jellies/learn:{recipe}");
        for (by, index) in [("person:Thomas", 1), ("person:Kerstin", 0)] {
            d.post(&format!("{path}/do"), json!({"by":by,"verb":verb,"args":{"index":index}}));
        }
        let state = &get(&d, &path)["state"];
        let progress = &state[group];
        for (key, index) in [("by:person:Thomas", 1), ("by:person:Kerstin", 0)] {
            match recipe {
                "handbook" => assert_eq!(progress[key], index),
                "flashcards" => assert_eq!(progress[key][field], true),
                _ => assert_eq!(progress[key][field], index),
            }
        }
        run(&d, &["undo", recipe]);
        assert!(get(&d, &path)["state"][group]["by:person:Kerstin"].is_null());
    }
}

#[test]
fn everyday_shared_edits_and_review_resolution_are_undoable() {
    let d = Daemon::start();
    for recipe in ["calculator", "checklist", "video-review"] {
        run(&d, &["make", recipe, "--recipe", recipe]);
    }
    let apply = |name: &str, verb: &str, args: Value| {
        let path = format!("/api/jellies/learn:{name}");
        d.post(&format!("{path}/do"), json!({"by":"person:Thomas","verb":verb,"args":args}));
        get(&d, &path)["state"].clone()
    };
    let saved = apply("calculator", "save", json!({"values":[45,27]}));
    assert_eq!(saved["values"], json!([45,27]));
    let checked = apply("checklist", "toggle", json!({"id":"plants","expected":false}));
    assert_eq!(checked["tasks"][1]["done"]["by"], "person:Thomas");
    for (name, verb, args) in [
        ("calculator", "save", json!({"values":[-1,27]})),
        ("checklist", "toggle", json!({"id":"plants","expected":false})),
    ] {
        let url = format!("{}/api/jellies/learn:{name}/do", d.url);
        assert!(ureq::post(&url).send_json(json!({"by":"person","verb":verb,"args":args})).is_err());
    }
    let src = format!("/media/{}.mp4", "a".repeat(64));
    let video = "video-review";
    apply(video, "addVersion", json!({"src":src,"title":"Cut"}));
    let before = apply(video, "feedback", json!({"src":src,"kind":"change","seconds":5,"text":"Slow down"}));
    let after = apply(video, "resolve", json!({"src":src,"index":0,"resolved":true}));
    let cut = &after["versions"][0];
    assert_eq!(cut["notes"][0]["resolution"]["by"], "person:Thomas");
    assert_eq!(cut["verdict"]["status"], "changes");
    run(&d, &["undo", video]);
    assert_eq!(get(&d, "/api/jellies/learn:video-review")["state"], before);
}
