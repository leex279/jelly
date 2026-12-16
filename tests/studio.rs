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
