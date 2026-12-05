#![cfg(unix)]

mod common;
use common::Daemon;

use serde_json::json;

/// `jelly serve --temp` is a throwaway daemon for agents and tests: a free port,
/// a fresh home in the temp dir, and nothing left behind after a clean stop.
#[test]
fn temp_daemons_are_separate_and_clean_up() {
    let tmp = tempfile::tempdir().unwrap();
    let start = || Daemon::spawn(common::jelly().args(["serve", "--temp"]).env("TMPDIR", tmp.path()));
    let (mut a, mut b) = (start(), start());
    assert_ne!(a.url, b.url);
    for url in [&a.url, &b.url] {
        ureq::post(&format!("{url}/api/jellies"))
            .send_json(json!({"name": "t:x", "view": "<p>x</p>", "verbs": "const verbs = {};", "state": {}, "by": "test"}))
            .unwrap();
    }
    let homes = || std::fs::read_dir(tmp.path()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("jelly-temp-")).count();
    assert_eq!(homes(), 2, "each daemon has its own home");
    for child in [&mut a.child, &mut b.child] {
        unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
        assert!(child.wait().unwrap().success());
    }
    assert_eq!(homes(), 0, "a clean stop removes the temporary home");
}
