//! A group's design is the one it was given: `jelly make` from a repo gives the
//! repo's DESIGN.md to the repo's own project only.

mod common;
use common::Daemon;

use std::path::Path;
use std::process::{Command, Output, Stdio};

const DESIGN: &str = "---\ncolors:\n  primary: \"#B8422E\"\n---\n\n## Overview\n";

/// A git repo called `shop` with a DESIGN.md, a view and verbs.
fn repo(dir: &Path) -> std::path::PathBuf {
    let repo = dir.join("shop");
    std::fs::create_dir_all(&repo).unwrap();
    assert!(Command::new("git").arg("init").arg("-q").current_dir(&repo).status().unwrap().success());
    std::fs::write(repo.join("DESIGN.md"), DESIGN).unwrap();
    std::fs::write(repo.join("view.html"), "<link rel=\"stylesheet\" href=\"assets/design.css\"><p>hi</p>").unwrap();
    std::fs::write(repo.join("verbs.js"), "const verbs = {};").unwrap();
    repo
}

fn make(daemon: &Daemon, repo: &Path, args: &[&str]) -> Output {
    let out = daemon.jelly().args(args).args(["--view", "view.html", "--verbs", "verbs.js"])
        .current_dir(repo).stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    out
}

fn design(daemon: &Daemon, project: &str) -> Option<String> {
    ureq::get(&format!("{}/api/projects/{project}/design", daemon.url)).call().ok().map(|r| r.into_string().unwrap())
}

#[test]
fn a_jelly_made_into_another_project_leaves_that_projects_design_alone() {
    let daemon = Daemon::start();
    let dir = tempfile::tempdir().unwrap();
    let repo = repo(dir.path());
    std::fs::create_dir_all(daemon.home().join("projects/fs")).unwrap();
    std::fs::write(daemon.home().join("projects/fs/DESIGN.md"), "---\ncolors:\n  primary: \"#004F9F\"\n---\n").unwrap();

    let out = make(&daemon, &repo, &["--project", "fs", "make", "report"]);
    assert_eq!(design(&daemon, "fs").unwrap(), "---\ncolors:\n  primary: \"#004F9F\"\n---\n", "fs keeps the design it was given");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("not applied to project fs") && said.contains("design --set"), "{said}");
    assert_eq!(design(&daemon, "shop"), None, "nor does the repo's own project get it from a make into fs");
    // The jelly in fs reaches fs's design at assets/design.css.
    let css = ureq::get(&format!("{}/j/fs:report/assets/design.css", daemon.url)).call().unwrap().into_string().unwrap();
    assert!(css.contains("--color-primary: #004F9F;"), "{css}");

    // Made in its own project, the repo's design goes there as before.
    let out = make(&daemon, &repo, &["make", "status"]);
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(design(&daemon, "shop").unwrap(), DESIGN);
    let css = ureq::get(&format!("{}/j/shop:status/assets/design.css", daemon.url)).call().unwrap().into_string().unwrap();
    assert!(css.contains("--color-primary: #B8422E;"), "{css}");
}

#[test]
fn a_project_with_the_repos_design_already_hears_nothing() {
    let daemon = Daemon::start();
    let dir = tempfile::tempdir().unwrap();
    let repo = repo(dir.path());
    std::fs::create_dir_all(daemon.home().join("projects/fs")).unwrap();
    std::fs::write(daemon.home().join("projects/fs/DESIGN.md"), DESIGN).unwrap();
    let out = make(&daemon, &repo, &["--project", "fs", "make", "report"]);
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
}

fn ok(cmd: &mut Command) -> Output {
    let out = cmd.stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    out
}

fn css(daemon: &Daemon, id: &str) -> String {
    ureq::get(&format!("{}/j/{id}/assets/design.css", daemon.url)).call().unwrap().into_string().unwrap()
}

#[test]
fn a_named_design_attached_to_two_groups_reaches_both_and_follows_its_changes() {
    let daemon = Daemon::start();
    let dir = tempfile::tempdir().unwrap();
    let repo = repo(dir.path());
    let (fs1, fs2) = (dir.path().join("fs1.md"), dir.path().join("fs2.md"));
    std::fs::write(&fs1, "---\ncolors:\n  primary: \"#004F9F\"\n---\n").unwrap();
    std::fs::write(&fs2, "---\ncolors:\n  primary: \"#00A0E0\"\n---\n").unwrap();

    let said = String::from_utf8(ok(daemon.jelly().args(["design", "firstspirit", "--set"]).arg(&fs1)).stdout).unwrap();
    assert!(said.contains("design firstspirit saved"), "{said}");
    for p in ["portal", "shop"] {
        ok(daemon.jelly().args(["--project", p, "design", "--use", "firstspirit"]));
    }
    make(&daemon, &repo, &["--project", "portal", "make", "a"]);
    // From the repo, into its own project: the named design stays, and the repo's is not applied.
    let out = make(&daemon, &repo, &["make", "b"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("uses design firstspirit"), "{}", String::from_utf8_lossy(&out.stderr));
    for id in ["portal:a", "shop:b"] {
        assert!(css(&daemon, id).contains("#004F9F"), "{id}");
    }

    // Replacing it changes both; `jelly design` names it.
    let said = String::from_utf8(ok(daemon.jelly().args(["design", "firstspirit", "--set"]).arg(&fs2)).stdout).unwrap();
    assert!(said.contains("portal, shop have it now"), "{said}");
    for id in ["portal:a", "shop:b"] {
        assert!(css(&daemon, id).contains("#00A0E0"), "{id}");
    }
    let shown = ok(daemon.jelly().args(["--project", "shop", "design"]));
    assert!(String::from_utf8_lossy(&shown.stderr).contains("shop uses design firstspirit"));
    assert_eq!(String::from_utf8(shown.stdout).unwrap(), std::fs::read_to_string(&fs2).unwrap());
    let listed = String::from_utf8(ok(daemon.jelly().args(["design", "--list"])).stdout).unwrap();
    assert!(listed.contains("firstspirit  used by portal, shop"), "{listed}");

    // Removing it is refused while used; --set gives a project its own and detaches it.
    let refused = daemon.jelly().args(["design", "firstspirit", "--rm"]).stdin(Stdio::null()).output().unwrap();
    assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("portal, shop"));
    let said = String::from_utf8(ok(daemon.jelly().args(["--project", "shop", "design", "--set"]).arg(repo.join("DESIGN.md"))).stdout).unwrap();
    assert!(said.contains("no longer uses design firstspirit"), "{said}");
    assert!(css(&daemon, "shop:b").contains("#B8422E"));
    assert!(css(&daemon, "portal:a").contains("#00A0E0"), "the other group still uses it");
    ok(daemon.jelly().args(["--project", "portal", "design", "--use", ""]));
    ok(daemon.jelly().args(["design", "firstspirit", "--rm"]));
}
