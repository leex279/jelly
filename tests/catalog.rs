//! Catalogs: templates and designs installed from a git repo, pinned to a
//! commit, with a receipt. The repos are made here with `git init`; nothing
//! touches the network. The catalog state lives in the CLI's home, which each
//! test gives its own.

mod common;
use common::Daemon;

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn run(cmd: &mut Command) -> Output {
    cmd.stdin(Stdio::null()).output().unwrap()
}

fn ok(cmd: &mut Command) -> String {
    let out = run(cmd);
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// The words of a command that failed.
fn refused(cmd: &mut Command) -> String {
    let out = run(cmd);
    assert!(!out.status.success(), "should have failed: {}", String::from_utf8_lossy(&out.stdout));
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").arg("-C").arg(dir).args(args).stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn write(dir: &Path, file: &str, text: &str) {
    let at = dir.join(file);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

fn commit(dir: &Path, message: &str) -> String {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
    git(dir, &["rev-parse", "HEAD"])
}

fn item(kind: &str, name: &str, extra: &str) -> String {
    format!(r#"{{"schemaVersion": 1, "kind": "{kind}", "name": "{name}", "description": "the {name} {kind}"{extra}}}"#)
}

/// A catalog with a template (SETUP.md and setup/ included), a design, an item of a
/// kind this jelly does not know, one that needs a newer jelly and one with a newer manifest.
fn catalog(dir: &Path, view: &str, design: &str) -> String {
    git(dir, &["init", "-q"]);
    git(dir, &["config", "user.name", "Catalog Test"]);
    git(dir, &["config", "user.email", "catalog@example.com"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
    write(dir, "jelly-catalog.json", r#"{"schemaVersion": 1, "name": "lab", "description": "test catalog"}"#);
    template(dir, "t", view, "");
    write(dir, "templates/t/SETUP.md", "# Setup\n\nRun setup/feed.sh every 5 minutes.\n");
    write(dir, "templates/t/setup/feed.sh", "#!/bin/sh\necho {}\n");
    write(dir, "templates/t/setup/archon/x.yaml", "name: x\n");
    template(dir, "future", "<p>future</p>", r#", "compatibility": {"jelly": ">=99"}"#);
    write(dir, "designs/brand/jelly-item.json", &item("design", "brand", ""));
    write(dir, "designs/brand/DESIGN.md", design);
    write(dir, "recipes/x/jelly-item.json", &item("recipe", "x", ""));
    write(dir, "templates/next/jelly-item.json", r#"{"schemaVersion": 2, "kind": "template", "name": "next"}"#);
    commit(dir, "first")
}

fn template(dir: &Path, name: &str, view: &str, extra: &str) {
    let at = format!("templates/{name}");
    write(dir, &format!("{at}/jelly-item.json"), &item("template", name, extra));
    write(dir, &format!("{at}/view.html"), view);
    write(dir, &format!("{at}/verbs.js"), "const verbs = {};");
    write(dir, &format!("{at}/state.json"), r#"{"repo": "example/repo"}"#);
    write(dir, &format!("{at}/TEMPLATE.md"), &format!("# The {name} template\n"));
    write(dir, &format!("{at}/assets/logo.svg"), "<svg/>");
}

/// `jelly` against `daemon`, with its catalogs kept in `home`.
fn jelly(daemon: &Daemon, home: &Path) -> Command {
    let mut c = daemon.jelly();
    c.env("JELLY_HOME", home);
    c
}

fn json(daemon: &Daemon, path: &str) -> Value {
    ureq::get(&format!("{}{path}", daemon.url)).call().unwrap().into_json().unwrap()
}

fn text(daemon: &Daemon, path: &str) -> String {
    ureq::get(&format!("{}{path}", daemon.url)).call().unwrap().into_string().unwrap()
}

#[test]
fn a_catalog_is_added_pinned_listed_and_installed_with_receipts() {
    let daemon = Daemon::start();
    let (repo, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let sha = catalog(repo.path(), "<h1>one</h1>", "# Brand\n\ncolors: one\n");
    let short = &sha[..7];
    let c = |d: &Daemon| jelly(d, home.path());

    // AC1: added, pinned, and listed by kind with how each stands.
    let said = ok(c(&daemon).args(["catalog", "--add"]).arg(repo.path()));
    assert!(said.contains("catalog lab added") && said.contains(&format!("@{short}")), "{said}");
    for line in ["template t  not installed", "design brand  not installed", "recipe x  unknown kind recipe (needs a newer jelly)",
        "template future  needs jelly >=99", "invalid: jelly-item.json has schemaVersion 2"] {
        assert!(said.contains(line), "{line}\n{said}");
    }
    assert!(refused(c(&daemon).args(["catalog", "--add"]).arg(repo.path())).contains("added already"));
    let listed = ok(c(&daemon).arg("catalog"));
    assert!(listed.contains("lab  ") && listed.contains(&format!("@{short}")), "{listed}");

    // AC2: a new version with its note, SETUP.md and setup/ with it, and a receipt.
    let said = ok(c(&daemon).args(["catalog", "--install", "t"]));
    assert!(said.contains("published in lab ") && said.contains(&format!("@{short}")), "{said}");
    assert!(said.contains("template t v1 installed from lab") && said.contains("no copy changed") && said.contains("SETUP.md"), "{said}");
    let info = json(&daemon, "/api/templates/t");
    assert_eq!(info["versions"][0]["note"], format!("from lab @{short}"));
    let v1 = json(&daemon, "/api/templates/t/1");
    assert_eq!(v1["view"], "<h1>one</h1>");
    assert!(v1["setup"].as_str().unwrap().contains("setup/feed.sh") && v1["setup_files"]["feed.sh"].is_string() && v1["setup_files"]["archon/x.yaml"].is_string() && v1["assets"]["logo.svg"].is_string());
    let receipt: Value = serde_json::from_str(&std::fs::read_to_string(home.path().join("catalogs/installed/template/t.json")).unwrap()).unwrap();
    assert_eq!((receipt["catalog"].as_str(), receipt["commit"].as_str(), receipt["installed"]["version"].as_u64(), receipt["item"]["kind"].as_str()), (Some("lab"), Some(sha.as_str()), Some(1), Some("template")));
    let again = ok(c(&daemon).args(["catalog", "--install", "t"]));
    assert!(again.contains(&format!("already at lab @{short} (v1)")), "{again}");
    assert_eq!(json(&daemon, "/api/templates/t")["latest"], 1, "the same bytes are not a new version");
    assert!(ok(c(&daemon).arg("catalog")).contains("template t  installed (v1)"));

    // A copy made from it prints the SETUP hint.
    let made = ok(c(&daemon).args(["--project", "demo", "make", "run", "--template", "t"]));
    assert!(made.contains("SETUP.md"), "{made}");

    // AC3: updating moves the pin, a later install brings v2; no copy moves; v1 stays.
    write(repo.path(), "templates/t/view.html", "<h1>two</h1>");
    let sha2 = commit(repo.path(), "second");
    let said = ok(c(&daemon).args(["catalog", "lab", "--update"]));
    assert!(said.contains(&format!("@{short} → @{}", &sha2[..7])), "{said}");
    assert!(ok(c(&daemon).arg("catalog")).contains("template t  newer in catalog (installed v1)"));
    let said = ok(c(&daemon).args(["catalog", "--install", "t"]));
    assert!(said.contains("template t v2 installed") && said.contains("demo:run"), "{said}");
    assert_eq!(json(&daemon, "/api/templates/t")["versions"][1]["note"], format!("from lab @{}", &sha2[..7]));
    assert_eq!(json(&daemon, "/api/jellies/demo:run")["template"]["version"], 1, "a copy moves only with --upgrade");
    assert_eq!(json(&daemon, "/api/templates/t/1")["view"], "<h1>one</h1>");
    let said = ok(c(&daemon).args(["template", "t", "--upgrade", "demo:run", "--to", "1"]));
    assert!(said.contains("already at v1"), "{said}");

    // AC4: an unknown kind, a newer manifest and an incompatible range are never installed.
    for (spec, why) in [("recipe:x", "unknown kind recipe"), ("future", "needs jelly >=99"), ("next", "schemaVersion 2"), ("nothing", "no template nothing")] {
        let said = refused(c(&daemon).args(["catalog", "--install", spec]));
        assert!(said.contains(why), "{spec}: {said}");
    }
    assert_eq!(json(&daemon, "/api/templates").as_array().unwrap().len(), 1, "nothing half-installed");
    assert!(!home.path().join("catalogs/installed/recipe").exists());

    // AC6: a design installs; one in use that differs needs --yes and names its projects.
    let said = ok(c(&daemon).args(["catalog", "--install", "design:brand"]));
    assert!(said.contains("design brand installed from lab"), "{said}");
    assert_eq!(text(&daemon, "/api/designs/brand"), "# Brand\n\ncolors: one\n");
    ok(c(&daemon).args(["--project", "shop", "design", "--use", "brand"]));
    write(repo.path(), "designs/brand/DESIGN.md", "# Brand\n\ncolors: two\n");
    commit(repo.path(), "third");
    ok(c(&daemon).args(["catalog", "--update"]));
    let said = refused(c(&daemon).args(["catalog", "--install", "design:brand"]));
    assert!(said.contains("in use") && said.contains("shop") && said.contains("--yes"), "{said}");
    assert_eq!(text(&daemon, "/api/designs/brand"), "# Brand\n\ncolors: one\n", "refused, so unchanged");
    let said = ok(c(&daemon).args(["catalog", "--install", "design:brand", "--yes"]));
    assert!(said.contains("shop has it now"), "{said}");
    assert_eq!(text(&daemon, "/api/designs/brand"), "# Brand\n\ncolors: two\n");

    // Removing a catalog is refused while something installed came from it; the installed things stay.
    assert!(refused(c(&daemon).args(["catalog", "lab", "--rm"])).contains("--force"));
    let said = ok(c(&daemon).args(["catalog", "lab", "--rm", "--force"]));
    assert!(said.contains("stay"), "{said}");
    assert!(ok(c(&daemon).arg("catalog")).contains("No catalogs"));
    assert!(home.path().join("catalogs/installed/template/t.json").exists());
    assert_eq!(json(&daemon, "/api/templates/t")["latest"], 2);
    assert!(repo.path().join("jelly-catalog.json").exists(), "a folder that was linked is never deleted");
}

#[test]
fn a_git_url_with_a_tag_is_cloned_and_pinned_and_a_dash_source_is_refused() {
    let daemon = Daemon::start();
    let (repo, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = catalog(repo.path(), "<h1>one</h1>", "# Brand\n");
    git(repo.path(), &["tag", "v1"]);
    write(repo.path(), "templates/t/view.html", "<h1>two</h1>");
    let second = commit(repo.path(), "second");
    git(repo.path(), &["tag", "v2"]);
    let url = url::Url::from_file_path(repo.path()).unwrap().to_string();
    let c = || jelly(&daemon, home.path());

    // AC1: cloned from a URL at a tag; the clone is under the home and the commit is the tag's.
    let said = ok(c().args(["catalog", "--add"]).arg(format!("{url}@v1")));
    assert!(said.contains("catalog lab added") && said.contains(&format!("@{}", &first[..7])), "{said}");
    assert!(home.path().join("catalogs/lab/jelly-catalog.json").exists());
    assert_eq!(git(&home.path().join("catalogs/lab"), &["rev-parse", "HEAD"]), first);
    ok(c().args(["catalog", "--install", "t"]));
    assert_eq!(json(&daemon, "/api/templates/t/1")["view"], "<h1>one</h1>");

    // AC3: updating keeps the tag; naming another moves to it.
    assert!(ok(c().args(["catalog", "--update"])).contains(&format!("already at @{}", &first[..7])));
    let said = ok(c().args(["catalog", "lab@v2", "--update"]));
    assert!(said.contains(&format!("@{} → @{}", &first[..7], &second[..7])), "{said}");
    ok(c().args(["catalog", "--install", "t"]));
    assert_eq!(json(&daemon, "/api/templates/t")["latest"], 2);
    assert_eq!(git(&home.path().join("catalogs/lab"), &["rev-parse", "HEAD"]), second);

    // A source that starts with - is never given to git; a repo that is not a catalog adds nothing.
    let said = refused(c().arg("catalog").arg("--add=-x"));
    assert!(said.contains("starts with -"), "{said}");
    let said = refused(c().args(["catalog", "--add"]).arg(format!("{url}@nope")));
    assert!(said.contains("git clone failed") && said.contains("can you reach"), "{said}");
    let empty = tempfile::tempdir().unwrap();
    let said = refused(c().args(["catalog", "--add"]).arg(empty.path()));
    assert!(said.contains("jelly-catalog.json"), "{said}");
    assert!(std::fs::read_dir(home.path().join("catalogs")).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(".adding")), "no staging left behind");
}

/// Makes a symlink, or says the OS user cannot.
fn symlink(target: &str, at: &Path) -> bool {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, at).is_ok();
    #[cfg(windows)]
    return std::os::windows::fs::symlink_file(target, at).is_ok();
}

#[test]
fn check_passes_a_clean_catalog_and_fails_a_broken_one() {
    let daemon = Daemon::start();
    let (repo, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    catalog(repo.path(), "<h1>one</h1>", "# Brand\n");
    // The fixture's unknown kind, newer jelly and newer manifest are errors: take them out.
    for gone in ["recipes", "templates/future", "templates/next"] {
        std::fs::remove_dir_all(repo.path().join(gone)).unwrap();
    }
    let c = || jelly(&daemon, home.path());
    let said = ok(c().args(["catalog", "--check"]).arg(repo.path()));
    assert!(said.contains(": ok"), "{said}");
    write(repo.path(), "templates/t/jelly-item.json", &item("template", "t", r#", "tags": ["x"]"#));
    assert!(ok(c().args(["catalog", "--check"]).arg(repo.path())).contains("warning: templates") , "unknown keys are warnings");

    // AC5: a symlink anywhere in the catalog.
    if symlink("view.html", &repo.path().join("templates/t/link")) {
        let said = refused(c().args(["catalog", "--check"]).arg(repo.path()));
        assert!(said.contains("symlinks are not allowed"), "{said}");
        let (other, home2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        catalog(other.path(), "<h1>x</h1>", "# Brand\n");
        assert!(symlink("view.html", &other.path().join("templates/t/link")));
        git(other.path(), &["add", "-A"]);
        git(other.path(), &["commit", "-q", "-m", "link"]);
        ok(jelly(&daemon, home2.path()).args(["catalog", "--add"]).arg(other.path()));
        let said = refused(jelly(&daemon, home2.path()).args(["catalog", "--install", "t"]));
        assert!(said.contains("symlinks are not allowed"), "{said}");
        assert!(json(&daemon, "/api/templates").as_array().unwrap().is_empty(), "refused at install");
        std::fs::remove_file(repo.path().join("templates/t/link")).unwrap();
    } else {
        eprintln!("skipped the symlink checks: this OS user cannot make symlinks");
    }

    // Verbs that do not load, and a manifest that names another folder's template.
    write(repo.path(), "templates/t/verbs.js", "const verbs = {");
    let said = refused(c().args(["catalog", "--check"]).arg(repo.path()));
    assert!(said.contains("verbs.js does not load"), "{said}");
    let said = refused(c().args(["catalog", "--check"]).arg(repo.path().join("templates")));
    assert!(said.contains("jelly-catalog.json"), "{said}");
}

#[test]
fn template_out_writes_the_manifest_that_makes_it_a_catalog_item() {
    let daemon = Daemon::start();
    let (src, out, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    template(src.path(), "t", "<h1>one</h1>", "");
    let folder = src.path().join("templates/t");
    ok(daemon.jelly().args(["template", "t", "--set"]).arg(&folder));
    let said = ok(daemon.jelly().args(["template", "t", "--out"]).arg(out.path().join("t")));
    assert!(said.contains("jelly-item.json"), "{said}");
    let m: Value = serde_json::from_str(&std::fs::read_to_string(out.path().join("t/jelly-item.json")).unwrap()).unwrap();
    assert_eq!((m["schemaVersion"].as_u64(), m["kind"].as_str(), m["name"].as_str(), m["description"].as_str()), (Some(1), Some("template"), Some("t"), Some("The t template")));
    // --set ignores the manifest when it names this template, and refuses it when it names another.
    ok(daemon.jelly().args(["template", "t", "--set"]).arg(out.path().join("t")));
    let said = refused(daemon.jelly().args(["template", "other", "--set"]).arg(out.path().join("t")));
    assert!(said.contains("is for template t"), "{said}");

    // Published as `--out` into a catalog, it installs from there.
    let repo = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(repo.path().join("templates")).unwrap();
    write(repo.path(), "jelly-catalog.json", r#"{"schemaVersion": 1, "name": "pub"}"#);
    ok(daemon.jelly().args(["template", "t", "--out"]).arg(repo.path().join("templates/t")));
    let other = Daemon::start();
    ok(jelly(&other, home.path()).args(["catalog", "--add"]).arg(repo.path()));
    ok(jelly(&other, home.path()).args(["catalog", "--install", "t"]));
    assert_eq!(json(&other, "/api/templates/t/1")["view"], "<h1>one</h1>");
}
