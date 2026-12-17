mod common;
use common::Daemon;
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

fn ok(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

#[test]
fn extension_lifecycle_and_contributions_are_available_through_host_and_daemon() {
    let daemon = Daemon::start();
    let profile = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    std::fs::create_dir(profile.path().join(".claude")).unwrap();
    std::fs::create_dir(profile.path().join(".codex")).unwrap();
    copy_tree(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/hello-jelly")
            .as_path(),
        source.path(),
    );
    let root = source.path().to_str().unwrap();
    let command = |args: &[&str]| {
        let mut c = daemon.jelly();
        c.env("JELLY_HOME", daemon.home())
            .env("HOME", profile.path())
            .env("USERPROFILE", profile.path())
            .args(["--project", "testing"])
            .args(args);
        c
    };
    let api = format!("{}/api/extensions", daemon.url);
    let ext = format!("{api}/hello-jelly");
    let list = || {
        ureq::get(&api)
            .call()
            .unwrap()
            .into_json::<Value>()
            .unwrap()
    };
    ok(&mut command(&["extension", "check", root]));
    assert!(!command(&["extension", "install", root])
        .output()
        .unwrap()
        .status
        .success());
    assert_eq!(list(), json!([]));
    ok(&mut command(&["extension", "install", root, "--yes"]));
    assert_eq!(list()[0]["version"], "1.0.0");
    let toggle = format!("{ext}/enabled");
    assert!(ureq::put(&toggle)
        .send_json(json!({"enabled":false,"path":root}))
        .is_err());
    ureq::put(&toggle)
        .send_json(json!({"enabled":false}))
        .unwrap();
    assert_eq!(list()[0]["enabled"], false);
    ureq::put(&toggle)
        .send_json(json!({"enabled":true}))
        .unwrap();
    assert_eq!(list()[0]["enabled"], true);
    assert!(ok(&mut command(&["recipes"]))
        .lines()
        .any(|l| l.split_whitespace().next() == Some("demo")));
    assert_eq!(
        ok(&mut command(&["recipes", "demo"])),
        std::fs::read_to_string(source.path().join("recipes/demo/RECIPE.md")).unwrap()
    );
    ok(&mut command(&["make", "counter", "--recipe", "demo"]));
    ok(&mut command(&[
        "make",
        "copy",
        "--template",
        "demo-template",
    ]));
    let state: Value = ureq::get(&format!("{}/api/jellies/testing:counter/state", daemon.url))
        .call()
        .unwrap()
        .into_json()
        .unwrap();
    let expected: Value = serde_json::from_slice(
        &std::fs::read(source.path().join("recipes/demo/state.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(state, expected);
    let ui = ureq::get(&format!("{ext}/files/ui/main.html"))
        .call()
        .unwrap();
    assert!(ui
        .header("content-security-policy")
        .unwrap()
        .contains("sandbox allow-scripts"));
    assert!(ureq::get(&format!("{ext}/files/service/worker.py"))
        .call()
        .is_err());
    assert!(ureq::get(&format!("{ext}/files/skills/example/SKILL.md"))
        .call()
        .is_err());
    ureq::put(&format!("{ext}/storage"))
        .send_json(json!({"message":"test"}))
        .unwrap();
    let stored: Value = ureq::get(&format!("{ext}/storage"))
        .call()
        .unwrap()
        .into_json()
        .unwrap();
    assert_eq!(stored, json!({"message":"test"}));
    ok(&mut command(&["extension", "sync-skills", "--dry-run"]));
    let skill = profile
        .path()
        .join(".claude/skills/jelly-hello-jelly-example/SKILL.md");
    assert!(!skill.exists());
    ok(&mut command(&["extension", "sync-skills", "--yes"]));
    assert_eq!(
        std::fs::read_to_string(&skill).unwrap(),
        std::fs::read_to_string(source.path().join("skills/example/SKILL.md")).unwrap()
    );
    ok(&mut command(&["extension", "disable", "hello-jelly"]));
    assert_eq!(list()[0]["enabled"], false);
    assert!(!command(&["make", "blocked", "--recipe", "demo"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(ureq::get(&format!("{ext}/files/ui/main.html"))
        .call()
        .is_err());
    assert!(ureq::get(&format!("{ext}/storage")).call().is_err());
    std::fs::write(&skill, "local edit").unwrap();
    ok(&mut command(&["extension", "sync-skills", "--yes"]));
    assert_eq!(std::fs::read_to_string(&skill).unwrap(), "local edit");
    assert!(!profile
        .path()
        .join(".codex/skills/jelly-hello-jelly-example/SKILL.md")
        .exists());
    ok(&mut command(&["extension", "enable", "hello-jelly"]));
    assert_eq!(list()[0]["enabled"], true);
    let manifest = source.path().join("jelly-item.json");
    let mut m: Value = serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    m["version"] = json!("2.0.0");
    std::fs::write(&manifest, m.to_string()).unwrap();
    ok(&mut command(&["extension", "install", root, "--yes"]));
    assert_eq!(list()[0]["versions"], json!(["1.0.0", "2.0.0"]));
    ok(&mut command(&[
        "extension",
        "rollback",
        "hello-jelly",
        "1.0.0",
    ]));
    assert_eq!(list()[0]["version"], "1.0.0");
    ok(&mut command(&["extension", "remove", "hello-jelly"]));
    assert_eq!(list(), json!([]));
    // Materialized template versions and jellies remain available.
    ok(&mut command(&[
        "make",
        "second-copy",
        "--template",
        "demo-template",
    ]));
    ok(&mut command(&["extension", "install", root, "--yes"]));
    assert_eq!(list()[0]["version"], "2.0.0");
}

#[test]
fn catalog_extension_install_requires_consent_and_copies_a_pinned_package() {
    let daemon = Daemon::start();
    let catalog = tempfile::tempdir().unwrap();
    let source = catalog.path().join("extensions/hello-jelly");
    copy_tree(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/hello-jelly")
            .as_path(),
        &source,
    );
    std::fs::write(
        catalog.path().join("jelly-catalog.json"),
        json!({"schemaVersion":1,"name":"local-catalog"}).to_string(),
    )
    .unwrap();
    let command = |args: &[&str]| {
        let mut c = daemon.jelly();
        c.env("JELLY_HOME", daemon.home()).args(args);
        c
    };
    let root = catalog.path().to_str().unwrap();
    let path = source.join("jelly-item.json");
    let mut m: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    m["category"] = json!("Examples");
    m["requires"] = json!(["media"]);
    std::fs::write(&path, m.to_string()).unwrap();
    let check = command(&["catalog", "--check", root]).output().unwrap();
    assert!(check.status.success());
    assert!(!String::from_utf8_lossy(&check.stderr).contains("unknown key"));
    assert!(!String::from_utf8_lossy(&check.stdout).contains("unknown key"));
    ok(&mut command(&["catalog", "--add", root]));
    assert!(!command(&["catalog", "--install", "extension:hello-jelly"])
        .output()
        .unwrap()
        .status
        .success());
    ok(&mut command(&[
        "catalog",
        "--install",
        "extension:hello-jelly",
        "--yes",
    ]));
    let report: Value = serde_json::from_str(&ok(&mut command(&["extension", "doctor"]))).unwrap();
    assert_eq!(report[0]["media"]["ok"], false);
    let listing = ok(&mut command(&["catalog"]));
    assert!(listing.contains("installed (1.0.0, enabled)"), "{listing}");
    let url = format!(
        "{}/api/extensions/hello-jelly/files/ui/main.html",
        daemon.url
    );
    let before = ureq::get(&url).call().unwrap().into_string().unwrap();
    std::fs::write(source.join("ui/main.html"), "changed source").unwrap();
    assert_eq!(
        ureq::get(&url).call().unwrap().into_string().unwrap(),
        before
    );
    assert!(
        !command(&["catalog", "--install", "extension:hello-jelly", "--yes"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

// Explicitly selected by CI on a disposable Ubuntu VM. Never install a
// system service just because a developer ran the ordinary test suite.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires an ephemeral GitHub-hosted systemd runner with sudo"]
fn hosted_systemd_worker() {
    assert_eq!(
        std::env::var("JELLY_SYSTEMD_TEST").as_deref(),
        Ok("github-hosted")
    );
    let daemon = Daemon::start();
    let cli = |args: &[&str]| {
        let mut c = daemon.jelly();
        c.env("JELLY_HOME", daemon.home())
            .args(["--project", "testing"])
            .args(args);
        c
    };
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/hello-jelly");
    ok(&mut cli(&[
        "extension",
        "install",
        package.to_str().unwrap(),
        "--yes",
    ]));
    ok(&mut cli(&["make", "one", "--recipe", "demo"]));
    let service = |action: &str| cli(&["extension", "service", action, "hello-jelly"]);
    let installed = ok(&mut service("install"));
    let unit = installed.split_whitespace().last().unwrap();
    let test = std::panic::catch_unwind(|| {
        let info = ok(&mut cli(&["extension", "doctor"]));
        let status: Value = serde_json::from_str(&info).unwrap();
        assert_eq!(status[0]["health"]["ok"], true, "{info}");
        let mut inspect = Command::new("systemctl");
        inspect.args(["show", unit, "--property=DynamicUser", "--value"]);
        assert_eq!(ok(&mut inspect).trim(), "yes");
        let run = ok(&mut cli(&[
            "extension",
            "run",
            "hello-jelly",
            "example-job",
            "--jelly",
            "testing:one",
        ]));
        let job: Value = serde_json::from_str(&run).unwrap();
        let result = ok(&mut cli(&[
            "extension",
            "jobs",
            "hello-jelly",
            job["id"].as_str().unwrap(),
            "--wait",
        ]));
        let saved: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(saved["status"], "succeeded", "{result}");
        assert_eq!(saved["result"]["jelly"], "testing:one");
        assert_eq!(saved["result"]["message"], "Hello Jelly");
        ok(&mut cli(&["extension", "disable", "hello-jelly"]));
        assert!(!cli(&[
            "extension",
            "run",
            "hello-jelly",
            "example-job",
            "--jelly",
            "testing:one"
        ])
        .output()
        .unwrap()
        .status
        .success());
    });
    if test.is_err() {
        eprintln!("{}", ok(&mut service("logs")));
    }
    ok(&mut service("remove"));
    if let Err(failure) = test {
        std::panic::resume_unwind(failure)
    }
}
