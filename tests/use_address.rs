//! `jelly use`: a saved daemon address that every command on the machine
//! reaches when neither --url nor JELLY_URL is given.

mod common;

use common::{jelly, Daemon};
use std::path::Path;
use std::process::{Command, Output};

/// A client on its own machine: its own home, and no daemon address in its environment.
fn client(home: &Path) -> Command {
    let mut command = jelly();
    command.env("HOME", home).env("JELLY_HOME", home.join(".jelly")).current_dir(home);
    command
}

fn run(command: &mut Command) -> (bool, String, String) {
    let Output { status, stdout, stderr } = command.output().unwrap();
    (status.success(), String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap())
}

/// An address nothing listens on.
fn closed() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port())
}

/// The jelly under test never reads the person's own saved address: with one
/// in the home `cargo test` runs with, a test would reach their daemon.
#[test]
fn tests_do_not_see_the_address_saved_on_this_machine() {
    let (ok, out, err) = run(jelly().arg("use"));
    assert!(ok, "{err}");
    assert_eq!(out, "http://127.0.0.1:7878 (this machine)\n");
}

#[test]
fn a_saved_address_is_used_unless_the_flag_or_jelly_url_names_another() {
    let (saved, env, flag) = (Daemon::start(), Daemon::start(), Daemon::start());
    let home = tempfile::tempdir().unwrap();
    let (ok, out, err) = run(client(home.path()).args(["use", &saved.url]));
    assert!(ok, "{err}");
    assert!(out.starts_with(&format!("jelly uses {} (jelly ", saved.url)), "{out}");

    let (ok, out, _) = run(client(home.path()).arg("use"));
    assert!(ok);
    assert_eq!(out, format!("{} (saved with `jelly use`)\n", saved.url));
    let (ok, _, err) = run(client(home.path()).args(["ls", "--json"]));
    assert!(ok, "the saved daemon answers: {err}");

    let (_, out, _) = run(client(home.path()).env("JELLY_URL", &env.url).arg("use"));
    assert_eq!(out, format!("{} (from JELLY_URL)\n", env.url));
    let (_, out, _) = run(client(home.path()).env("JELLY_URL", &env.url).args(["--url", &flag.url, "use"]));
    assert_eq!(out, format!("{} (from --url)\n", flag.url));
}

#[test]
fn a_saved_address_that_stops_answering_fails_instead_of_starting_a_daemon_here() {
    let mut daemon = Daemon::start();
    let home = tempfile::tempdir().unwrap();
    assert!(run(client(home.path()).args(["use", &daemon.url])).0);
    daemon.child.kill().unwrap();
    daemon.child.wait().unwrap();

    let (ok, _, err) = run(client(home.path()).args(["ls", "--json"]));
    assert!(!ok);
    assert!(err.contains(&format!("cannot reach the daemon at {}, saved with `jelly use`", daemon.url)), "{err}");
    assert!(!err.contains("daemon started"), "{err}");
    assert!(!home.path().join(".jelly/daemon.lock").exists(), "no daemon was started on this home");

    let (ok, out, _) = run(client(home.path()).arg("doctor"));
    assert!(!ok, "doctor counts it as something to fix");
    assert!(out.contains(&format!("no daemon answers at {} (saved with `jelly use`)", daemon.url)), "{out}");
}

#[test]
fn an_address_where_no_daemon_answers_is_not_saved() {
    let home = tempfile::tempdir().unwrap();
    let address = closed();
    let (ok, _, err) = run(client(home.path()).args(["use", &address]));
    assert!(!ok);
    assert!(err.contains(&format!("no jelly daemon answers at {address}, so it is not saved")), "{err}");
    assert!(!home.path().join(".jelly/use.json").exists());
    let (ok, _, err) = run(client(home.path()).args(["use", "https://mini.example.ts.net/path"]));
    assert!(!ok);
    assert!(err.contains("no path"), "{err}");
}

#[test]
fn an_empty_address_goes_back_to_this_machine_and_repairs_a_broken_file() {
    let home = tempfile::tempdir().unwrap();
    let saved = home.path().join(".jelly/use.json");
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    std::fs::write(&saved, "not json").unwrap();

    let (ok, _, err) = run(client(home.path()).args(["ls", "--json"]));
    assert!(!ok, "an unreadable saved address does not fall back to a daemon here");
    assert!(err.contains("`jelly use \"\"` removes it"), "{err}");

    let (ok, out, err) = run(client(home.path()).args(["use", ""]));
    assert!(ok, "{err}");
    assert!(out.starts_with("jelly uses the daemon on this machine, http://127.0.0.1:7878"), "{out}");
    assert!(!saved.exists());
    let (_, out, _) = run(client(home.path()).arg("use"));
    assert_eq!(out, "http://127.0.0.1:7878 (this machine)\n");
}
