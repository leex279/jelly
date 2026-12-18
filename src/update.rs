//! Knowing when a newer jelly is out, and installing it. The daemon, `jelly
//! update`, `jelly doctor` and `jelly hear --hook` all work from here.

use crate::setup;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// The release this build is, or follows: see `version` in build.rs.
pub const VERSION: &str = env!("JELLY_VERSION");
const REGISTRY: &str = "https://registry.npmjs.org/jellyware/latest";

const FORK: &str = "https://api.github.com/repos/leex279/jelly";

fn valid_commit(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn commit() -> Option<&'static str> {
    option_env!("JELLY_COMMIT").filter(|s| valid_commit(s))
}

#[derive(Debug)]
pub enum Latest {
    Release(String),
    Development(String),
}

impl Latest {
    pub fn newer(&self) -> bool {
        match self {
            Self::Release(version) => newer(version, VERSION),
            // development() only returns an equal or verified descendant commit.
            Self::Development(head) => !head.eq_ignore_ascii_case(commit().unwrap_or_default()),
        }
    }

    pub fn description(&self) -> String {
        match self {
            Self::Development(head) if self.newer() => format!("Jelly {} is behind leex279/jelly development ({:.7})", revision(), head),
            Self::Development(_) => format!("Jelly {} matches leex279/jelly development", revision()),
            Self::Release(v) if self.newer() => format!("jelly {VERSION}, and {v} is out"),
            Self::Release(v) => format!("jelly {VERSION} is up to date (latest release: {v})"),
        }
    }
}

pub fn revision() -> String {
    commit().map_or_else(|| VERSION.to_owned(), |id| format!("{id:.7}"))
}

fn fetch(url: &str) -> Result<Value, String> {
    let failed = |e| format!("update check failed at {url} ({e})");
    ureq::get(url).set("User-Agent", concat!("jelly/", env!("JELLY_VERSION")))
        .timeout(Duration::from_secs(8)).call().map_err(|e| failed(e.to_string()))?
        .into_json().map_err(|e| failed(e.to_string()))
}

fn development(api: &str, local: &str) -> Result<Latest, String> {
    let api = api.trim_end_matches('/');
    let reference = fetch(&format!("{api}/git/ref/heads/development"))?;
    let head = reference["object"]["sha"].as_str().filter(|s| valid_commit(s))
        .ok_or("development did not return a valid commit")?;
    if !local.eq_ignore_ascii_case(head) {
        // Pin both ends. A moving branch, local feature or unrelated fork must
        // never turn a mere difference into a recommendation to downgrade.
        let comparison = fetch(&format!("{api}/compare/{local}...{head}?per_page=1"))?;
        if comparison["status"] != "ahead" {
            return Err(format!("development ({head:.7}) is not a verified update for {local:.7}"));
        }
    }
    Ok(Latest::Development(head.to_owned()))
}

pub fn latest() -> Result<Latest, String> {
    let install = Install::current();
    let default = if install == Install::Npm { REGISTRY } else { FORK };
    let url = std::env::var("JELLY_UPDATE_URL").unwrap_or_else(|_| default.into());
    if url == "off" {
        return Err("the check for a newer jelly is off (JELLY_UPDATE_URL=off)".into());
    }
    if install == Install::Source {
        return development(&url, commit().ok_or("source build has no commit to compare")?);
    }
    fetch(&url)?["version"].as_str().map(|v| Latest::Release(v.to_owned()))
        .ok_or_else(|| "missing release version".into())
}

/// Whether `latest` is a later release than `current`. A version that is not
/// three numbers (a pre-release) is never an update. What follows a `+` is left
/// out: a build three commits past 0.1.4 (0.1.4+3) counts as 0.1.4.
pub fn newer(latest: &str, current: &str) -> bool {
    let parts = |v: &str| -> Option<Vec<u64>> {
        let v = v.split('+').next().unwrap_or(v);
        let parts: Vec<u64> = v.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
        (parts.len() == 3).then_some(parts)
    };
    matches!((parts(latest), parts(current)), (Some(latest), Some(current)) if latest > current)
}

/// How this jelly got onto the machine, which decides how it is updated.
#[derive(PartialEq, Debug)]
pub enum Install {
    /// `npm install -g jellyware`: the binary sits in its platform package.
    Npm,
    /// Built with cargo from a checkout.
    Source,
}

impl Install {
    pub fn current() -> Self {
        std::env::current_exe().map(|exe| Self::of(&exe)).unwrap_or(Self::Source)
    }
    /// npm puts the binary in `node_modules/@getjellyware/jelly-<os>-<cpu>/bin`,
    /// and nothing else does.
    pub fn of(exe: &Path) -> Install {
        let parts: Vec<_> = exe.components().map(|c| c.as_os_str()).collect();
        if parts.windows(2).any(|w| w[0] == "node_modules" && w[1] == "@getjellyware") { Install::Npm } else { Install::Source }
    }
}

/// Build the fork without touching a possibly dirty or detached checkout.
pub const SOURCE_COMMANDS: [&str; 2] = [
    "cargo install --locked --git https://github.com/leex279/jelly.git --branch development jelly",
    "jelly setup",
];

/// Installs the latest release over the npm install `exe` belongs to, then has
/// the new binary write every agent's skill again. Returns what `setup` said.
pub fn apply(exe: &Path, latest: &str) -> Result<String, String> {
    // JELLY_NPM names another binary, as JELLY_CHROME does for the browser.
    // Windows has npm only as npm.cmd, and `Command` looks for a bare name as
    // name.exe alone.
    let npm = std::env::var("JELLY_NPM").unwrap_or_else(|_| if cfg!(windows) { "npm.cmd" } else { "npm" }.into());
    let run = |command: &mut Command| command.stdin(Stdio::null()).output();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
    let installed = run(Command::new(&npm).args(["install", "-g", "jellyware@latest"])).map_err(|e| format!("could not run {npm}: {e}"))?;
    if !installed.status.success() {
        let said = text(&installed.stderr);
        return Err(format!("`{npm} install -g jellyware@latest` failed: {}", said.lines().last().unwrap_or("it said nothing")));
    }
    // npm can install into another place than this jelly came from (a second
    // Node version), and then nothing here changed.
    let now = run(Command::new(exe).arg("--version")).map(|out| text(&out.stdout)).unwrap_or_default();
    if now != format!("jelly {latest}") {
        return Err(format!("`{npm} install -g jellyware@latest` ran, but {} is still {}: that npm installs somewhere else. Run the npm that installed this jelly",
            exe.display(), if now.is_empty() { "not running" } else { &now }));
    }
    let setup = run(Command::new(exe).arg("setup")).map_err(|e| format!("could not run {} setup: {e}", exe.display()))?;
    // No agent to set up is said, and is no reason to fail the update.
    Ok([text(&setup.stdout), text(&setup.stderr)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n"))
}

/// Whether the daemon that answered `/api/version` with `daemon` runs another
/// build than this binary: another version, or one started before this binary
/// was installed.
pub fn daemon_differs(daemon: &Value) -> bool {
    let installed_ms = std::env::current_exe().and_then(std::fs::metadata).and_then(|m| m.modified()).ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64);
    let differs = match (commit(), daemon["commit"].as_str().filter(|s| valid_commit(s))) {
        (Some(local), Some(remote)) if Install::current() == Install::Source => !local.eq_ignore_ascii_case(remote),
        _ => daemon["version"] != VERSION,
    };
    differs || daemon["started_ms"].as_u64().zip(installed_ms).is_some_and(|(started, installed)| started < installed)
}

pub enum Peer {
    Same,
    Info(String),
    Mismatch(String, &'static str),
}

/// Different source revisions alone tell us nothing about compatibility or order.
pub fn peer(url: &str, daemon: &Value) -> Peer {
    compare_peer(url, daemon, Install::current(), commit())
}

fn compare_peer(url: &str, daemon: &Value, install: Install, local: Option<&str>) -> Peer {
    if install != Install::Npm || daemon["install"] != "npm" {
        let Some((here, there)) = local.zip(daemon["commit"].as_str().filter(|s| valid_commit(s))) else {
            return Peer::Info(format!("daemon at {url} and this client have no comparable commit information"));
        };
        return if here.eq_ignore_ascii_case(there) {
            Peer::Same
        } else {
            Peer::Info(format!("daemon at {url} runs {there:.7}, this machine runs {here:.7}"))
        };
    }
    let Some(theirs) = daemon["version"].as_str() else {
        return Peer::Info(format!("daemon at {url} did not report a release"));
    };
    if theirs == VERSION { return Peer::Same; }
    let fix = if newer(theirs, VERSION) { "jelly update" } else { "run `jelly update` on the daemon's machine, or press Update now on its jelly page" };
    Peer::Mismatch(format!("the daemon at {url} runs jelly {theirs} and this machine has {VERSION}"), fix)
}

fn hook_update(url: &str, daemon: &Value, install: Install) -> Option<String> {
    // Older source daemons can advertise an unrelated npm release as newer.
    if install != Install::Npm || daemon["install"] != "npm" { return None; }
    if crate::startup::away(url) {
        if let Peer::Mismatch(what, fix) = compare_peer(url, daemon, install, commit()) {
            return Some(format!("jelly: {what}, so a command may not work as the skill says. To fix: {fix}. Tell the person."));
        }
    }
    let latest = daemon["latest"].as_str()?;
    (daemon["newer"] == true && newer(latest, VERSION)).then(|| format!("jelly {latest} is out; this is {VERSION}. `jelly update` installs it and updates your skill. Tell the person."))
}

const DAY_MS: u64 = 24 * 3600 * 1000;

/// What `jelly hear --hook` last told a session, kept in `hook-told.json` in the home.
#[derive(Serialize, Deserialize)]
struct Told {
    /// The jelly whose skill the session is taken to have read.
    version: String,
    /// When this session was last checked.
    at_ms: u64,
}

/// One line for a Claude Code session whose jelly skill is behind, or None.
/// It speaks once when jelly was updated under a running session, and
/// otherwise checks at most once a day per session: the skill folder against
/// this binary, then the daemon at `url` for a newer release.
pub fn hook_notice(url: &str, session: &str, user_home: &Path, jelly_home: &Path, now_ms: u64) -> Option<String> {
    let path = jelly_home.join("hook-told.json");
    let mut told: std::collections::HashMap<String, Told> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let seen = told.get(session);
    let updated = seen.is_some_and(|t| t.version != VERSION);
    if !updated && seen.is_some_and(|t| now_ms.saturating_sub(t.at_ms) < DAY_MS) {
        return None;
    }
    let skill: Option<PathBuf> = setup::items(user_home).into_iter().find(|i| i.agent == "Claude Code" && i.what == "skill")
        .map(|i| (i.path.clone(), i.state())).and_then(|(path, state)| match state {
            setup::State::Stale | setup::State::Missing => Some(path),
            setup::State::Current | setup::State::Link(_) | setup::State::Invalid => None,
        });
    let line = if let Some(skill) = skill {
        Some(format!("jelly: the jelly skill at {} is not the one this jelly ({VERSION}) comes with. Run `jelly setup`, then read the skill again before you use jelly.", skill.display()))
    } else if updated {
        Some(format!("jelly was updated to {VERSION} during this session. Read the jelly skill again before you use jelly: commands and `window.jelly` may have changed."))
    } else {
        let daemon: Option<Value> = ureq::get(&format!("{url}/api/version")).timeout(Duration::from_secs(1)).call().ok().and_then(|r| r.into_json().ok());
        daemon.as_ref().and_then(|d| hook_update(url, d, Install::current()))
    };
    // Sessions that went quiet a month ago are not coming back.
    told.retain(|_, t| now_ms.saturating_sub(t.at_ms) < 30 * DAY_MS);
    told.insert(session.into(), Told { version: VERSION.into(), at_ms: now_ms });
    if let Ok(text) = serde_json::to_vec(&told) {
        let _ = std::fs::write(&path, text);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_daemon_on_another_machine_with_another_release_says_which_side_to_update() {
        let mini = "https://mini.example.ts.net";
        let npm = |version: &str| compare_peer(mini, &json!({"version":version,"install":"npm"}), Install::Npm, None);
        let Peer::Mismatch(what, fix) = npm("0.0.1") else { panic!() };
        assert_eq!(what, format!("the daemon at {mini} runs jelly 0.0.1 and this machine has {VERSION}"));
        assert!(fix.contains("on the daemon's machine"), "{fix}");
        assert!(matches!(npm("999.0.0"), Peer::Mismatch(_, "jelly update")));
        assert!(matches!(npm(VERSION), Peer::Same));
    }

    #[test]
    fn source_builds_ignore_release_labels_and_legacy_registry_hints() {
        let url = "https://mini.example.ts.net";
        let pc = "0152b0b47002c5607834f455a710c521590a72e4";
        let host = "2c684759db9aa79e9903d58872bafed5576ca79d";
        let mut daemon = json!({"install":"source","version":"0.1.3+37","commit":host,
            "latest":"0.1.18","newer":true});
        let compare = |d: &Value| compare_peer(url, d, Install::Source, Some(pc));
        assert!(matches!(compare(&daemon), Peer::Info(s) if s.contains("2c68475") && s.contains("0152b0b")));
        assert_eq!(hook_update(url, &daemon, Install::Source), None);
        assert_eq!(hook_update(url, &daemon, Install::Npm), None);
        daemon["commit"] = json!(pc);
        assert!(matches!(compare(&daemon), Peer::Same));
        daemon["commit"] = Value::Null;
        assert!(matches!(compare(&daemon), Peer::Info(_)));
        daemon["commit"] = json!(host);
        daemon["version"] = json!(VERSION);
        assert!(matches!(compare(&daemon), Peer::Info(_)));
    }

    #[test]
    fn only_a_later_release_is_an_update() {
        assert!(newer("0.1.10", "0.1.9"));
        assert!(newer("1.0.0", "0.9.9"));
        // A build from a checkout, commits past a release, is behind only the next one.
        assert!(newer("0.1.5", "0.1.4+3"));
        for (latest, current) in [("0.1.1", "0.1.1"), ("0.1.0", "0.1.1"), ("0.2.0-beta.1", "0.1.1"), ("", "0.1.1"), ("0.1.4", "0.1.4+3")] {
            assert!(!newer(latest, current), "{latest} over {current}");
        }
    }

    #[test]
    fn an_npm_install_is_known_by_its_platform_package() {
        assert_eq!(Install::of(Path::new("/opt/node/lib/node_modules/jellyware/node_modules/@getjellyware/jelly-darwin-arm64/bin/jelly")), Install::Npm);
        assert_eq!(Install::of(Path::new("/home/me/.cargo/bin/jelly")), Install::Source);
        assert_eq!(Install::of(Path::new("/src/node_modules/jelly/target/release/jelly")), Install::Source);
    }
}
