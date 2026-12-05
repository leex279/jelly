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
