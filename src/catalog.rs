//! Catalogs: templates, designs and later kinds shared through git repos. The
//! CLI owns all of it. A catalog is cloned (or linked, when it is a folder) under
//! `<home>/catalogs/`, listed in `<home>/catalogs.json` and pinned to a commit; an
//! install goes through the daemon's existing routes and ends with a receipt in
//! `<home>/catalogs/installed/<kind>/<name>.json`. The daemon runs no git and has
//! no catalog route, and nothing a catalog holds runs at install.
//!
//! A catalog repo holds `jelly-catalog.json` and, in any folder, items: a
//! folder with a `jelly-item.json` that names its kind. The `KINDS` table says
//! what a kind is; the commands, the listing and the receipts know no kind.

use crate::store::{valid_name, write_atomic};
use crate::template::{self, Files};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The manifest at a catalog's root.
pub const CATALOG: &str = "jelly-catalog.json";
/// The manifest in every item's folder.
pub const ITEM: &str = "jelly-item.json";
/// The one manifest version this jelly reads; a breaking change bumps it.
const SCHEMA: u64 = 1;

/// Which jellies an item or catalog works with: `jelly` is a range such as `>=0.2,<1.0`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Compat {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jelly: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CatalogManifest {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u64,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatibility: Option<Compat>,
    /// Keys this jelly does not know: stripped, and warned about by `--check`.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ItemManifest {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u64,
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatibility: Option<Compat>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Parses a manifest. Only `schemaVersion` 1 is read: a newer one is reported, never guessed at.
fn parse<T: for<'a> Deserialize<'a>>(text: &str, what: &str) -> Result<T, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("{what} is not JSON: {e}"))?;
    match value.get("schemaVersion").and_then(Value::as_u64) {
        Some(SCHEMA) => {}
        Some(n) => return Err(format!("{what} has schemaVersion {n} (needs a newer jelly)")),
        None => return Err(format!("{what} has no schemaVersion (use {SCHEMA})")),
    }
    serde_json::from_value(value).map_err(|e| format!("{what}: {e}"))
}

fn unknown_keys(extra: &BTreeMap<String, Value>, compat: &Option<Compat>) -> Vec<String> {
    let inner = compat.iter().flat_map(|c| c.extra.keys().map(|k| format!("compatibility.{k}")));
    extra.keys().cloned().chain(inner).collect()
}

/// A version as `X`, `X.Y` or `X.Y.Z`; a release's `+N` build suffix is not part of it.
fn version(text: &str) -> Option<(u64, u64, u64)> {
    let text = text.split(['+', '-']).next()?;
    let mut parts = text.split('.');
    let major = parts.next()?.parse().ok()?;
    let mut next = || parts.next().map_or(Some(0), |p| p.parse().ok());
    let (minor, patch) = (next()?, next()?);
    parts.next().is_none().then_some((major, minor, patch))
}

/// Whether `have` is in `range`: comma-separated `>=X.Y[.Z]` and `<X.Y[.Z]`. A range
/// that does not parse is an error, never "matches all".
pub fn in_range(range: &str, have: &str) -> Result<bool, String> {
    let bad = |why: &str| format!("bad compatibility.jelly {range:?}: {why}; use e.g. \">=0.2,<1.0\"");
    let have = version(have).ok_or_else(|| format!("this jelly's version {have:?} is not X.Y.Z"))?;
    let mut fits = true;
    for clause in range.split(',') {
        let clause = clause.trim();
        let (at_least, rest) = match (clause.strip_prefix(">="), clause.strip_prefix('<')) {
            (Some(rest), _) => (true, rest),
            (None, Some(rest)) => (false, rest),
            _ => return Err(bad(&format!("{clause:?} starts with neither >= nor <"))),
        };
        let bound = version(rest.trim()).ok_or_else(|| bad(&format!("{rest:?} is not X[.Y[.Z]]")))?;
        fits &= if at_least { have >= bound } else { have < bound };
    }
    Ok(fits)
}

/// Ok when this jelly is in the manifest's range; the error is what the listing says.
fn check_compat(compat: &Option<Compat>) -> Result<(), String> {
    let Some(range) = compat.as_ref().and_then(|c| c.jelly.as_deref()) else { return Ok(()) };
    if in_range(range, env!("JELLY_VERSION"))? { Ok(()) } else { Err(format!("needs jelly {range}")) }
}

/// What installing a kind does to the machine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Safety {
    /// Only stores files. Installs without asking.
    Inert,
    /// Sets up something that runs: needs `--yes`, after the person has read what.
    Runs,
}

/// How an item stands against what the daemon has.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Missing,
    /// The daemon has these bytes already, at this version (templates have versions).
    Same(Option<u64>),
    /// The daemon has something else under this name.
    Differs(Option<u64>),
    Extension { installed: String, offered: String, enabled: bool },
}

impl Status {
    fn text(&self) -> String {
        let v = |v: &Option<u64>| v.map(|v| format!(" v{v}")).unwrap_or_default();
        match self {
            Status::Missing => "not installed".into(),
            Status::Same(n) => n.map_or("installed".into(), |n| format!("installed (v{n})")),
            Status::Differs(n) => format!("newer in catalog (installed{})", v(n)),
            Status::Extension { installed, offered, enabled } => {
                let state = if *enabled { "enabled" } else { "disabled" };
                if installed == offered { format!("installed ({installed}, {state})") } else { format!("catalog {offered} (installed {installed}, {state})") }
            }
        }
    }
}

/// Where an install came from.
pub struct Origin<'a> {
    pub catalog: &'a str,
    pub commit: &'a str,
}

impl Origin<'_> {
    fn short(&self) -> &str {
        self.commit.get(..7).unwrap_or(self.commit)
    }
    fn note(&self) -> String {
        format!("from {} @{}", self.catalog, self.short())
    }
}

/// What an install did.
pub struct Installed {
    pub version: Option<u64>,
    pub said: String,
}

/// One item in a catalog.
pub struct Item {
    pub dir: PathBuf,
    pub manifest: ItemManifest,
}

/// A kind of thing a catalog can hold: one entry here, and its tests, adds it.
pub struct Kind {
    pub name: &'static str,
    /// Where the kind's items usually live in a catalog.
    pub folder: &'static str,
    pub safety: Safety,
    /// Judges the item's files, and changes nothing.
    pub read: fn(&Item) -> Result<(), String>,
    /// How the item stands against the daemon.
    pub installed: fn(&Path, &Client, &Item) -> Result<Status, String>,
    /// Puts the item in through the daemon's existing route.
    pub install: fn(&Path, &Client, &Item, &Origin, bool) -> Result<Installed, String>,
}

pub const KINDS: &[Kind] = &[
    Kind { name: "template", folder: "templates", safety: Safety::Inert, read: template_read, installed: template_installed, install: template_install },
    Kind { name: "design", folder: "designs", safety: Safety::Inert, read: design_read, installed: design_installed, install: design_install },
    Kind { name: "extension", folder: "extensions", safety: Safety::Runs, read: extension_read, installed: extension_installed, install: extension_install },
];

/// The daemon an install goes to.
pub struct Client {
    pub url: String,
    pub by: String,
}

impl Client {
    /// The JSON at `path`, or None when the daemon has none there.
    fn get(&self, path: &str) -> Result<Option<Value>, String> {
        match ureq::get(&format!("{}{path}", self.url)).call() {
            Ok(r) => r.into_json().map(Some).map_err(|e| e.to_string()),
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(e) => Err(crate::describe(e)),
        }
    }

    fn text(&self, path: &str) -> Result<Option<String>, String> {
        match ureq::get(&format!("{}{path}", self.url)).call() {
            Ok(r) => r.into_string().map(Some).map_err(|e| e.to_string()),
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(e) => Err(crate::describe(e)),
        }
    }
}

fn plain_name(name: &str) -> Result<(), String> {
    if name.contains(':') { return Err(format!("bad item name {name:?}: use 1-64 of a-z, 0-9, - and _")); }
    valid_name(name).map_err(|e| e.to_string())
}

fn template_read(item: &Item) -> Result<(), String> {
    plain_name(&item.manifest.name)?;
    let files = template::read_dir(&item.dir)?;
    crate::verbs::check(&files.verbs).map_err(|e| format!("verbs.js does not load: {e}"))?;
    if !files.setup_files.is_empty() && files.setup.trim().is_empty() {
        return Err(format!("setup/ needs a {}", template::SETUP));
    }
    Ok(())
}

fn template_installed(_home: &Path, c: &Client, item: &Item) -> Result<Status, String> {
    let name = &item.manifest.name;
    let Some(info) = c.get(&format!("/api/templates/{name}"))? else { return Ok(Status::Missing) };
    let latest = info["latest"].as_u64().unwrap_or(0);
    let Some(have) = c.get(&format!("/api/templates/{name}/{latest}"))? else { return Ok(Status::Missing) };
    let files = template::read_dir(&item.dir)?;
    let want = template::save_body(&files, "", "");
    let same = ["view", "verbs", "state", "doc", "assets", "setup", "setup_files"].iter().all(|k| have[*k] == want[*k]);
    Ok(if same { Status::Same(Some(latest)) } else { Status::Differs(Some(latest)) })
}

fn template_install(_home: &Path, c: &Client, item: &Item, from: &Origin, _yes: bool) -> Result<Installed, String> {
    let name = &item.manifest.name;
    let files: Files = template::read_dir(&item.dir)?;
    let saved = crate::send("PUT", &format!("{}/api/templates/{name}", c.url), template::save_body(&files, &from.note(), &c.by))?;
    let n = saved["version"].as_u64().unwrap_or(0);
    let behind: Vec<&str> = saved["behind"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut said = format!("template {name} v{n} installed from {} @{}; no copy changed.", from.catalog, from.short());
    if behind.is_empty() {
        said += &format!(" Make one: jelly make NAME --template {name}");
    } else {
        said += &format!(" Behind now: {}. `jelly template {name} --upgrade --all` moves every copy", behind.join(", "));
    }
    if !files.setup.trim().is_empty() {
        said += &format!("\nIt has a {}: read it, and setup/, before you run anything it says; `jelly template {name} --out DIR` writes them", template::SETUP);
    }
    Ok(Installed { version: Some(n), said })
}

fn extension_read(item: &Item) -> Result<(), String> {
    crate::extensions::validate(&item.dir).map(|_| ())
}

fn extension_local(c: &Client) -> Result<(), String> {
    let url = url::Url::parse(&c.url).map_err(|e| e.to_string())?;
    if matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")) { Ok(()) }
    else { Err("extensions are installed only on the local host".into()) }
}

fn extension_installed(home: &Path, c: &Client, item: &Item) -> Result<Status, String> {
    extension_local(c)?;
    let installed = crate::extensions::list(home)?;
    Ok(if let Some(m) = installed.iter().find(|m| m["name"] == item.manifest.name) {
        Status::Extension {
            installed: m["version"].as_str().unwrap_or_default().into(),
            offered: item.manifest.extra["version"].as_str().unwrap_or_default().into(),
            enabled: m["enabled"].as_bool().unwrap_or(false),
        }
    } else { Status::Missing })
}

fn extension_install(home: &Path, c: &Client, item: &Item, _from: &Origin, yes: bool) -> Result<Installed, String> {
    extension_local(c)?;
    Ok(Installed { version: None, said: crate::extensions::install(home, &item.dir, yes)? })
}

const DESIGN: &str = "DESIGN.md";

fn design_text(item: &Item) -> Result<String, String> {
    let file = item.dir.join(DESIGN);
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    if text.trim().is_empty() { Err(format!("{DESIGN} is empty")) } else { Ok(text) }
}

fn design_read(item: &Item) -> Result<(), String> {
    plain_name(&item.manifest.name)?;
    design_text(item).map(|_| ())
}

fn design_installed(_home: &Path, c: &Client, item: &Item) -> Result<Status, String> {
    let want = design_text(item)?;
    Ok(match c.text(&format!("/api/designs/{}", item.manifest.name))? {
        None => Status::Missing,
        Some(have) if have == want => Status::Same(None),
        Some(_) => Status::Differs(None),
    })
}

fn design_install(_home: &Path, c: &Client, item: &Item, from: &Origin, yes: bool) -> Result<Installed, String> {
    let name = &item.manifest.name;
    let text = design_text(item)?;
    let exists = c.text(&format!("/api/designs/{name}"))?.is_some_and(|have| have != text);
    // Designs are live-linked: a changed one reaches every project that uses it at once.
    let users: Vec<String> = c.get("/api/designs")?.as_ref().and_then(Value::as_array).into_iter().flatten()
        .filter(|d| d["name"] == name.as_str()).flat_map(|d| d["projects"].as_array().cloned().unwrap_or_default())
        .filter_map(|p| p.as_str().map(String::from)).collect();
    if exists && !users.is_empty() && !yes {
        return Err(format!("design {name} is in use and differs: installing it from {} @{} would change it at once for {}. Pass --yes to install it anyway", from.catalog, from.short(), users.join(", ")));
    }
    ureq::put(&format!("{}/api/designs/{name}", c.url)).send_string(&text).map_err(crate::describe)?;
    let reached = if exists && !users.is_empty() { format!("; {} {} it now", users.join(", "), if users.len() == 1 { "has" } else { "have" }) } else { String::new() };
    Ok(Installed { version: None, said: format!("design {name} installed from {} @{}{reached}. A project uses it with: jelly --project P design --use {name}", from.catalog, from.short()) })
}

/// Names the files in a folder may not have: they leave the folder, or are not stored as given on Windows.
fn bad_name(name: &str) -> Option<&'static str> {
    if name == ".." || name.contains("..") { Some("contains ..") }
    else if name.contains('\\') { Some("contains a backslash") }
    else if name.contains(':') { Some("contains a colon") }
    else if name.starts_with('/') { Some("is absolute") }
    else { None }
}

/// Refuses anything in a folder but regular files and plain folders: symlinks,
/// submodules and names that could land outside it. Run before anything is read.
pub fn check_tree(root: &Path) -> Result<(), String> {
    fn walk(root: &Path, dir: &Path) -> Result<(), String> {
        let mut entries: Vec<_> = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let path = e.path();
            let name = e.file_name().into_string().map_err(|n| format!("{n:?}: not a file name"))?;
            let rel = path.strip_prefix(root).unwrap_or(&path).display().to_string();
            if dir == root && name == ".git" { continue; }
            if let Some(why) = bad_name(&name) { return Err(format!("{rel}: the name {why}")); }
            if name == ".git" { return Err(format!("{rel}: submodules and nested repositories are not allowed")); }
            let kind = e.file_type().map_err(|e| format!("{rel}: {e}"))?;
            if kind.is_symlink() { return Err(format!("{rel}: symlinks are not allowed")); }
            if kind.is_dir() { walk(root, &path)?; } else if !kind.is_file() { return Err(format!("{rel}: not a regular file")); }
        }
        Ok(())
    }
    walk(root, root)
}

/// What `scan` found in one folder.
pub struct Scanned {
    pub dir: PathBuf,
    pub item: Result<Item, String>,
}

/// Every item in a catalog: a folder with a `jelly-item.json` one level below a
/// top-level folder. In a kind's own folder, a folder without one is reported.
pub fn scan(root: &Path, kinds: &[Kind]) -> Vec<Scanned> {
    let dirs = |at: &Path| -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = fs::read_dir(at).into_iter().flatten().flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !e.file_name().to_string_lossy().starts_with('.'))
            .map(|e| e.path()).collect();
        out.sort();
        out
    };
    let mut out = Vec::new();
    for top in dirs(root) {
        let known = kinds.iter().any(|k| top.file_name().is_some_and(|n| n == k.folder));
        for dir in dirs(&top) {
            let file = dir.join(ITEM);
            let item = match fs::read_to_string(&file) {
                Ok(text) => parse::<ItemManifest>(&text, ITEM).map(|manifest| Item { dir: dir.clone(), manifest }),
                Err(_) if known => Err(format!("no {ITEM}")),
                Err(_) => continue,
            };
            out.push(Scanned { dir, item });
        }
    }
    out
}

/// Whether this jelly can install the item, and the kind that does: its range,
/// its kind, its files. The error is what the listing says about it.
pub fn inspect<'k>(item: &Item, kinds: &'k [Kind]) -> Result<&'k Kind, String> {
    check_compat(&item.manifest.compatibility)?;
    let kind = kinds.iter().find(|k| k.name == item.manifest.kind)
        .ok_or_else(|| format!("unknown kind {} (needs a newer jelly)", item.manifest.kind))?;
    check_tree(&item.dir).map_err(|e| format!("refused: {e}"))?;
    (kind.read)(item).map_err(|e| format!("refused: {e}"))?;
    Ok(kind)
}

/// `--set` takes a folder `--out` wrote: when it carries a manifest, it must be for this template.
pub fn check_item_name(dir: &Path, kind: &str, name: &str) -> Result<(), String> {
    let Ok(text) = fs::read_to_string(dir.join(ITEM)) else { return Ok(()) };
    let m: ItemManifest = parse(&text, &dir.join(ITEM).display().to_string())?;
    if m.kind == kind && m.name == name { Ok(()) } else { Err(format!("{} is for {} {}, not {kind} {name}", dir.join(ITEM).display(), m.kind, m.name)) }
}

/// `--out` writes the manifest that makes the folder a catalog item. One that
/// is there keeps its description and range.
pub fn write_item(dir: &Path, kind: &str, name: &str, about: &str) -> Result<(), String> {
    let file = dir.join(ITEM);
    let mut m = fs::read_to_string(&file).ok().and_then(|t| parse::<ItemManifest>(&t, ITEM).ok()).unwrap_or_else(|| {
        let (major, minor, _) = version(env!("JELLY_VERSION")).unwrap_or((0, 0, 0));
        ItemManifest { schema_version: SCHEMA, kind: kind.into(), name: name.into(), description: about.into(), compatibility: Some(Compat { jelly: Some(format!(">={major}.{minor}")), extra: BTreeMap::new() }), extra: BTreeMap::new() }
    });
    (m.kind, m.name) = (kind.into(), name.into());
    let text = serde_json::to_string_pretty(&m).map_err(|e| e.to_string())? + "\n";
    fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))
}

/// A catalog the person added.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    /// What was given to `--add`, without a tag.
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// A folder linked in place, not cloned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The pinned commit, or `local` for a folder that is not a repo.
    pub commit: String,
}

#[derive(Serialize, Deserialize, Default)]
struct Config {
    #[serde(default)]
    catalogs: Vec<Entry>,
}

fn config_file(home: &Path) -> PathBuf {
    home.join("catalogs.json")
}

fn dir_of(home: &Path, e: &Entry) -> PathBuf {
    match &e.path {
        Some(p) => PathBuf::from(p),
        None => home.join("catalogs").join(&e.name),
    }
}

pub fn load(home: &Path) -> Result<Vec<Entry>, String> {
    let file = config_file(home);
    match fs::read_to_string(&file) {
        Ok(text) => serde_json::from_str::<Config>(&text).map(|c| c.catalogs).map_err(|e| format!("{}: {e}", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

fn save_config(home: &Path, catalogs: &[Entry]) -> Result<(), String> {
    let file = config_file(home);
    let text = serde_json::to_string_pretty(&json!({"catalogs": catalogs})).map_err(|e| e.to_string())?;
    fs::create_dir_all(home).and_then(|()| write_atomic(&file, text.as_bytes())).map_err(|e| format!("{}: {e}", file.display()))
}

/// Runs git in `dir`, never asking on a terminal and never using a transport
/// that runs a command. Its words, when it fails, with where to look.
fn git(dir: Option<&Path>, args: &[&str], source: &str) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.autocrlf=false"]);
    if let Some(dir) = dir { cmd.arg("-C").arg(dir); }
    cmd.args(args).env("GIT_TERMINAL_PROMPT", "0").env("GIT_ALLOW_PROTOCOL", "file:git:http:https:ssh");
    let out = cmd.output().map_err(|e| format!("could not run git: {e}. Is git installed, and can you reach {source}?"))?;
    if !out.status.success() {
        return Err(format!("git {} failed: {}\nIs git installed, and can you reach {source}?", args.first().unwrap_or(&""), String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The commit of a folder that is a repo, else `local`.
fn head(dir: &Path) -> String {
    git(Some(dir), &["rev-parse", "HEAD"], "").unwrap_or_else(|_| "local".into())
}

/// `SOURCE[@tag]`: a tag is what follows an `@` that is not part of a URL's login.
fn split_tag(source: &str) -> (&str, Option<&str>) {
    match source.rsplit_once('@') {
        Some((s, t)) if !s.is_empty() && !t.is_empty() && !t.contains(['/', ':', '\\']) => (s, Some(t)),
        _ => (source, None),
    }
}

/// A git URL for what the person gave: `owner/repo` is GitHub, a URL is as it is.
fn url_of(source: &str) -> Result<String, String> {
    let owner_repo = source.split_once('/').is_some_and(|(o, r)| {
        let part = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.');
        part(o) && part(r)
    });
    if owner_repo { Ok(format!("https://github.com/{source}.git")) }
    else if source.contains("://") || source.starts_with("git@") { Ok(source.into()) }
    else { Err(format!("{source:?} is not a folder, a git URL or owner/repo")) }
}

fn catalog_manifest(dir: &Path, source: &str) -> Result<CatalogManifest, String> {
    let text = fs::read_to_string(dir.join(CATALOG)).map_err(|_| format!("{source} has no {CATALOG}: is it a jelly catalog?"))?;
    let m: CatalogManifest = parse(&text, CATALOG)?;
    check_compat(&m.compatibility).map_err(|e| format!("catalog {}: {e}", m.name))?;
    plain_name(&m.name).map_err(|e| format!("{CATALOG}: {e}"))?;
    if m.name == "installed" { return Err(format!("{CATALOG}: the name \"installed\" is kept for receipts")); }
    Ok(m)
}

/// Adds a catalog and pins its commit: a folder is linked where it is, anything
/// else is cloned one commit deep.
pub fn add(home: &Path, given: &str) -> Result<Entry, String> {
    if given.starts_with('-') { return Err(format!("{given:?} is not a source: it starts with -")); }
    let mut catalogs = load(home)?;
    let taken = |name: &str| if catalogs.iter().any(|c| c.name == name) { Err(format!("a catalog named {name} is added already; `jelly catalog {name} --rm` removes it")) } else { Ok(()) };
    let entry = if Path::new(given).is_dir() {
        let path = fs::canonicalize(given).map_err(|e| format!("{given}: {e}"))?;
        let path = path.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let m = catalog_manifest(Path::new(&path), given)?;
        taken(&m.name)?;
        Entry { name: m.name, source: path.clone(), tag: None, commit: head(Path::new(&path)), path: Some(path) }
    } else {
        let (source, tag) = split_tag(given);
        if Path::new(source).is_dir() { return Err(format!("{source} is a folder, linked as it is: it has no tag")); }
        let url = url_of(source)?;
        let catalogs_dir = home.join("catalogs");
        let staging = catalogs_dir.join(format!(".adding-{}", std::process::id()));
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&catalogs_dir).map_err(|e| format!("{}: {e}", catalogs_dir.display()))?;
        let staged = staging.to_string_lossy().to_string();
        let mut args = vec!["clone", "--depth", "1"];
        if let Some(t) = tag { args.extend(["--branch", t]); }
        args.extend(["--", &url, &staged]);
        let made = git(None, &args, source).and_then(|_| {
            let m = catalog_manifest(&staging, source)?;
            taken(&m.name)?;
            let dest = catalogs_dir.join(&m.name);
            if dest.exists() { return Err(format!("{} exists already and is not a catalog of yours: move it away", dest.display())); }
            let commit = git(Some(&staging), &["rev-parse", "HEAD"], source)?;
            fs::rename(&staging, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
            Ok(Entry { name: m.name, source: source.into(), tag: tag.map(String::from), path: None, commit })
        });
        match made {
            Ok(e) => e,
            Err(e) => {
                let _ = fs::remove_dir_all(&staging);
                return Err(e);
            }
        }
    };
    catalogs.push(entry.clone());
    save_config(home, &catalogs)?;
    Ok(entry)
}

/// Moves a catalog's pin to the newest commit (of `tag`, or of the one it was
/// added with). The new commit's manifest is read before anything moves.
fn update_one(home: &Path, e: &Entry, tag: Option<&str>) -> Result<Entry, String> {
    let dir = dir_of(home, e);
    let mut next = e.clone();
    if e.path.is_some() {
        if tag.is_some() { return Err(format!("catalog {} is a folder, linked as it is: it has no tag", e.name)); }
        if catalog_manifest(&dir, &e.source)?.name != e.name { return Err(format!("{} is not catalog {} any more", e.source, e.name)); }
        next.commit = head(&dir);
        return Ok(next);
    }
    let tag = tag.or(e.tag.as_deref());
    git(Some(&dir), &["fetch", "--depth", "1", "origin", tag.unwrap_or("HEAD")], &e.source)?;
    next.commit = git(Some(&dir), &["rev-parse", "FETCH_HEAD"], &e.source)?;
    let text = git(Some(&dir), &["show", &format!("FETCH_HEAD:{CATALOG}")], &e.source)?;
    let m: CatalogManifest = parse(&text, CATALOG)?;
    check_compat(&m.compatibility).map_err(|x| format!("catalog {}: {x}", e.name))?;
    if m.name != e.name { return Err(format!("{} is catalog {} now, not {}: not updated", e.source, m.name, e.name)); }
    git(Some(&dir), &["checkout", "--detach", "--force", "FETCH_HEAD"], &e.source)?;
    next.tag = tag.map(String::from);
    Ok(next)
}

/// Updates one catalog (`NAME` or `NAME@tag`) or, with none, every catalog; returns each before and after.
pub fn update(home: &Path, which: Option<&str>) -> Result<Vec<(Entry, Entry)>, String> {
    let mut catalogs = load(home)?;
    let (name, tag) = match which {
        Some(w) => match w.split_once('@') { Some((n, t)) => (Some(n), Some(t)), None => (Some(w), None) },
        None => (None, None),
    };
    if let Some(n) = name {
        if !catalogs.iter().any(|c| c.name == n) { return Err(no_catalog(n)); }
    }
    let mut out = Vec::new();
    for c in catalogs.iter_mut().filter(|c| name.is_none_or(|n| c.name == n)) {
        let next = update_one(home, c, tag).map_err(|e| format!("catalog {}: {e}", c.name))?;
        out.push((std::mem::replace(c, next.clone()), next));
    }
    save_config(home, &catalogs)?;
    Ok(out)
}

fn no_catalog(name: &str) -> String {
    format!("no catalog {name}; `jelly catalog` lists them, `jelly catalog --add SOURCE` adds one")
}

/// What an install left behind: where it came from, and what the daemon then had.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Receipt {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u64,
    pub catalog: String,
    pub source: String,
    pub commit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    pub item: ItemManifest,
    #[serde(rename = "installedAt")]
    pub installed_at: u64,
    pub installed: Value,
}

fn receipt_file(home: &Path, kind: &str, name: &str) -> PathBuf {
    home.join("catalogs").join("installed").join(kind).join(format!("{name}.json"))
}

pub fn receipt(home: &Path, kind: &str, name: &str) -> Option<Receipt> {
    serde_json::from_str(&fs::read_to_string(receipt_file(home, kind, name)).ok()?).ok()
}

fn receipts(home: &Path) -> Vec<Receipt> {
    let mut out = Vec::new();
    for kind in fs::read_dir(home.join("catalogs").join("installed")).into_iter().flatten().flatten() {
        for file in fs::read_dir(kind.path()).into_iter().flatten().flatten() {
            if let Some(r) = fs::read_to_string(file.path()).ok().and_then(|t| serde_json::from_str(&t).ok()) { out.push(r); }
        }
    }
    out
}

fn write_receipt(home: &Path, e: &Entry, item: &Item, version: Option<u64>) -> Result<(), String> {
    let file = receipt_file(home, &item.manifest.kind, &item.manifest.name);
    let r = Receipt { schema_version: SCHEMA, catalog: e.name.clone(), source: e.source.clone(), commit: e.commit.clone(), tag: e.tag.clone(), item: item.manifest.clone(),
        installed_at: crate::server::now_ms(), installed: json!({"version": version}) };
    let text = serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?;
    let at = file.parent().expect("a receipt has a folder");
    fs::create_dir_all(at).and_then(|()| write_atomic(&file, text.as_bytes())).map_err(|e| format!("{}: {e}", file.display()))
}

/// Removes a catalog. Refused while an installed thing came from it, unless
/// `force`; the installed things stay either way. Returns how many came from it.
pub fn remove(home: &Path, name: &str, force: bool) -> Result<usize, String> {
    let mut catalogs = load(home)?;
    let at = catalogs.iter().position(|c| c.name == name).ok_or_else(|| no_catalog(name))?;
    let from: Vec<String> = receipts(home).into_iter().filter(|r| r.catalog == name).map(|r| format!("{} {}", r.item.kind, r.item.name)).collect();
    if !from.is_empty() && !force {
        return Err(format!("{} came from catalog {name}: {}. They stay if you remove it; --force removes it", if from.len() == 1 { "something installed" } else { "things installed" }, from.join(", ")));
    }
    let gone = catalogs.remove(at);
    if gone.path.is_none() {
        fs::remove_dir_all(dir_of(home, &gone)).map_err(|e| format!("could not remove {}: {e}", dir_of(home, &gone).display()))?;
    }
    save_config(home, &catalogs)?;
    Ok(from.len())
}

/// `[catalog/]kind:name`; `template` is the kind without one.
fn split_spec(spec: &str) -> (Option<&str>, &str, &str) {
    let (catalog, rest) = match spec.split_once('/') { Some((c, r)) => (Some(c), r), None => (None, spec) };
    match rest.split_once(':') { Some((k, n)) => (catalog, k, n), None => (catalog, "template", rest) }
}

fn label(catalog: &str, kind: &str, name: &str) -> String {
    if kind == "template" { format!("{catalog}/{name}") } else { format!("{catalog}/{kind}:{name}") }
}

/// Installs one item, adding what it says to `said`. The pin is the catalog's
/// own; nothing is installed from a catalog that is not added.
pub fn install_one(home: &Path, kinds: &[Kind], client: &Client, spec: &str, yes: bool, said: &mut Vec<String>) -> Result<(), String> {
    let (only, kind_name, name) = split_spec(spec);
    let catalogs = load(home)?;
    if let Some(c) = only {
        if !catalogs.iter().any(|e| e.name == c) { return Err(no_catalog(c)); }
    }
    let mut found: Vec<(Entry, Item)> = Vec::new();
    let mut refused: Option<String> = None;
    for e in catalogs.iter().filter(|e| only.is_none_or(|c| e.name == c)) {
        for s in scan(&dir_of(home, e), kinds) {
            match s.item {
                Ok(item) if item.manifest.kind == kind_name && item.manifest.name == name => found.push((e.clone(), item)),
                Err(why) if s.dir.file_name().is_some_and(|n| n == name) => refused = Some(why),
                _ => {}
            }
        }
    }
    if found.len() > 1 {
        let all: Vec<String> = found.iter().map(|(e, i)| label(&e.name, kind_name, &i.manifest.name)).collect();
        return Err(format!("{name} is in more than one catalog: {}. Say which: jelly catalog --install {}", all.join(", "), all[0]));
    }
    let Some((entry, item)) = found.pop() else {
        return Err(match refused {
            Some(why) => format!("{spec} is not installed: {why}"),
            None if !kinds.iter().any(|k| k.name == kind_name) => format!("{spec} is not installed: unknown kind {kind_name} (needs a newer jelly)"),
            None => format!("no {kind_name} {name} in your catalogs; `jelly catalog` lists them"),
        });
    };
    let kind = inspect(&item, kinds).map_err(|why| format!("{spec} is not installed: {why}"))?;
    if kind.safety == Safety::Runs && !yes {
        return Err(format!("{spec} sets up something that runs. Read what it will run in {}, then pass --yes", item.dir.display()));
    }
    let from = Origin { catalog: &entry.name, commit: &entry.commit };
    said.push(format!("{} {name}: published in {} ({}) @{}", kind.name, entry.name, entry.source, from.short()));
    let installed = match (kind.installed)(home, client, &item)? {
        Status::Same(version) => {
            if receipt(home, kind.name, name).is_none_or(|r| r.commit != entry.commit || r.catalog != entry.name) {
                write_receipt(home, &entry, &item, version)?;
            }
            said.push(format!("{} {name}: already at {} @{}{}", kind.name, entry.name, from.short(), version.map(|v| format!(" (v{v})")).unwrap_or_default()));
            return Ok(());
        }
        _ => (kind.install)(home, client, &item, &from, yes)?,
    };
    // Last, so a receipt always names something the daemon accepted.
    write_receipt(home, &entry, &item, installed.version)?;
    said.push(installed.said);
    Ok(())
}

/// One line of the listing.
pub struct Row {
    pub kind: String,
    pub name: String,
    pub text: String,
}

/// Every item of a catalog by kind, with how it stands. The first time the
/// daemon cannot be asked, the rest say only that and the reason is returned.
pub fn rows(home: &Path, root: &Path, kinds: &[Kind], client: &Client) -> (Vec<Row>, Option<String>) {
    let mut down: Option<String> = None;
    let mut out = Vec::new();
    for s in scan(root, kinds) {
        let name = s.dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let row = match s.item {
            Err(why) => Row { kind: "?".into(), name, text: format!("invalid: {why}") },
            Ok(item) => {
                let about = if item.manifest.description.is_empty() { String::new() } else { format!(" · {}", item.manifest.description) };
                let text = match inspect(&item, kinds) {
                    Err(why) => why,
                    Ok(_) if down.is_some() => "status unknown".into(),
                    Ok(kind) => match (kind.installed)(home, client, &item) {
                        Ok(status) => status.text(),
                        Err(e) => {
                            down = Some(e);
                            "status unknown".into()
                        }
                    },
                };
                Row { kind: item.manifest.kind.clone(), name: item.manifest.name.clone(), text: text + &about }
            }
        };
        out.push(row);
    }
    let rank = |k: &str| kinds.iter().position(|x| x.name == k).unwrap_or(kinds.len());
    out.sort_by(|a, b| (rank(&a.kind), a.kind == "?", &a.kind, &a.name).cmp(&(rank(&b.kind), b.kind == "?", &b.kind, &b.name)));
    (out, down)
}

/// The listing of every added catalog (or just `only`), as lines.
pub fn listing(home: &Path, kinds: &[Kind], client: &Client, only: Option<&str>) -> Result<Vec<String>, String> {
    let catalogs = load(home)?;
    if let Some(n) = only {
        if !catalogs.iter().any(|c| c.name == n) { return Err(no_catalog(n)); }
    }
    let mut lines = Vec::new();
    for e in catalogs.iter().filter(|c| only.is_none_or(|n| c.name == n)) {
        let tag = e.tag.as_ref().map(|t| format!(" ({t})")).unwrap_or_default();
        lines.push(format!("{}  {}{tag} @{}", e.name, e.source, e.commit.get(..7).unwrap_or(&e.commit)));
        let (rows, down) = rows(home, &dir_of(home, e), kinds, client);
        if rows.is_empty() { lines.push("  no items".into()); }
        lines.extend(rows.iter().map(|r| format!("  {} {}  {}", r.kind, r.name, r.text)));
        lines.extend(down.map(|d| format!("  status unknown: {d}")));
    }
    Ok(lines)
}

/// Validates a catalog folder before it is pushed: returns its errors and its warnings.
pub fn check(dir: &Path, kinds: &[Kind]) -> (Vec<String>, Vec<String>) {
    let (mut errors, mut warnings) = (Vec::new(), Vec::new());
    match fs::read_to_string(dir.join(CATALOG)) {
        Err(_) => errors.push(format!("{CATALOG}: missing")),
        Ok(text) => match parse::<CatalogManifest>(&text, CATALOG) {
            Err(e) => errors.push(e),
            Ok(m) => {
                if let Err(e) = catalog_manifest(dir, &dir.display().to_string()) { errors.push(e); }
                warnings.extend(unknown_keys(&m.extra, &m.compatibility).into_iter().map(|k| format!("{CATALOG}: unknown key {k} is ignored")));
            }
        },
    }
    if let Err(e) = check_tree(dir) { errors.push(e); }
    let scanned = scan(dir, kinds);
    if scanned.is_empty() { warnings.push("no items".into()); }
    for s in scanned {
        let at = s.dir.strip_prefix(dir).unwrap_or(&s.dir).display().to_string();
        match s.item {
            Err(why) => errors.push(format!("{at}: {why}")),
            Ok(item) => {
                let mut extra = item.manifest.extra.clone();
                if item.manifest.kind == "extension" {
                    for key in ["title", "version", "extensionApi", "permissions", "contributes", "service", "category", "requires"] { extra.remove(key); }
                }
                warnings.extend(unknown_keys(&extra, &item.manifest.compatibility).into_iter().map(|k| format!("{at}: unknown key {k} is ignored")));
                if let Err(why) = inspect(&item, kinds) { errors.push(format!("{at}: {why}")); }
            }
        }
    }
    (errors, warnings)
}

/// What the command line gave `jelly catalog`.
pub struct Args {
    pub name: Option<String>,
    pub add: Option<String>,
    pub update: bool,
    pub rm: bool,
    pub install: Vec<String>,
    pub check: Option<PathBuf>,
    pub yes: bool,
    pub force: bool,
}

/// `jelly catalog`. Everything it prints goes through `say`, one line at a time.
pub fn run(home: &Path, client: &Client, a: Args, say: &mut dyn FnMut(String)) -> Result<(), String> {
    if let Some(dir) = &a.check {
        let (errors, warnings) = check(dir, KINDS);
        warnings.iter().for_each(|w| say(format!("warning: {w}")));
        errors.iter().for_each(|e| say(format!("error: {e}")));
        return if errors.is_empty() { say(format!("{}: ok", dir.display())); Ok(()) } else { Err(format!("{}: {} error(s); nothing was published", dir.display(), errors.len())) };
    }
    if let Some(source) = &a.add {
        let e = add(home, source)?;
        say(format!("catalog {} added: {} @{}", e.name, e.source, e.commit.get(..7).unwrap_or(&e.commit)));
        listing(home, KINDS, client, Some(&e.name))?.into_iter().skip(1).for_each(&mut *say);
        say("Install one: jelly catalog --install ITEM".into());
        return Ok(());
    }
    if a.update {
        for (was, now) in update(home, a.name.as_deref())? {
            let short = |c: &str| c.get(..7).unwrap_or(c).to_string();
            say(if was.commit == now.commit { format!("catalog {}: already at @{}", now.name, short(&now.commit)) } else { format!("catalog {}: @{} → @{}; `jelly catalog --install ITEM` brings in what changed", now.name, short(&was.commit), short(&now.commit)) });
        }
        return Ok(());
    }
    if a.rm {
        let name = a.name.as_deref().ok_or("name the catalog: jelly catalog NAME --rm")?;
        let kept = remove(home, name, a.force)?;
        say(format!("catalog {name} removed{}", if kept > 0 { format!("; the {kept} thing(s) installed from it stay") } else { String::new() }));
        return Ok(());
    }
    if !a.install.is_empty() {
        let mut failed = 0;
        for spec in &a.install {
            let mut lines = Vec::new();
            let result = install_one(home, KINDS, client, spec, a.yes, &mut lines);
            lines.into_iter().for_each(&mut *say);
            if let Err(e) = result {
                failed += 1;
                say(e);
            }
        }
        return if failed > 0 { Err(format!("{failed} of {} not installed", a.install.len())) } else { Ok(()) };
    }
    if load(home)?.is_empty() {
        say("No catalogs. Add one: jelly catalog --add owner/repo (or a git URL, or a folder)".into());
        return Ok(());
    }
    listing(home, KINDS, client, a.name.as_deref())?.into_iter().for_each(&mut *say);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, file: &str, text: &str) {
        let at = dir.join(file);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }

    #[test]
    fn manifests_parse_and_keep_unknown_keys_for_check() {
        let m: ItemManifest = parse(r#"{"schemaVersion":1,"kind":"template","name":"t","description":"d","compatibility":{"jelly":">=0.1","x":1},"extra":true}"#, "m").unwrap();
        assert_eq!((m.kind.as_str(), m.name.as_str(), m.description.as_str()), ("template", "t", "d"));
        assert_eq!(unknown_keys(&m.extra, &m.compatibility), ["extra", "compatibility.x"]);
        let c: CatalogManifest = parse(r#"{"schemaVersion":1,"name":"leex279"}"#, "m").unwrap();
        assert!(c.description.is_empty() && c.compatibility.is_none());
        assert!(parse::<ItemManifest>(r#"{"schemaVersion":2,"kind":"template","name":"t"}"#, "m").unwrap_err().contains("needs a newer jelly"));
        assert!(parse::<ItemManifest>(r#"{"kind":"template","name":"t"}"#, "m").unwrap_err().contains("no schemaVersion"));
        assert!(parse::<ItemManifest>("{", "m").is_err());
        assert!(parse::<ItemManifest>(r#"{"schemaVersion":1,"name":"t"}"#, "m").is_err(), "a kind is required");
    }

    #[test]
    fn ranges_compare_without_the_build_suffix_and_a_bad_one_is_an_error() {
        assert_eq!(in_range(">=0.2", "0.2.0"), Ok(true));
        assert_eq!(in_range(">=0.2", "0.1.9"), Ok(false));
        assert_eq!(in_range(">=0.2,<1.0", "0.9.9+4"), Ok(true));
        assert_eq!(in_range(">=0.2, <1.0", "1.0.0"), Ok(false));
        assert_eq!(in_range("<0.1.4", "0.1.3"), Ok(true));
        for bad in ["", "0.2", "^0.2", ">=", ">=x.y", ">=0.2,", "=0.2", ">=1.2.3.4", ">0.2"] {
            assert!(in_range(bad, "0.5.0").is_err(), "{bad:?} must not match everything");
        }
        assert!(in_range(">=0.1", "nope").is_err());
        assert!(check_compat(&Some(Compat { jelly: Some("banana".into()), extra: BTreeMap::new() })).is_err());
        assert_eq!(check_compat(&Some(Compat { jelly: Some(">=99".into()), extra: BTreeMap::new() })), Err("needs jelly >=99".into()));
        assert_eq!(check_compat(&None), Ok(()));
    }

    #[test]
    fn sources_are_told_apart() {
        assert_eq!(split_tag("owner/repo@v1"), ("owner/repo", Some("v1")));
        assert_eq!(split_tag("git@github.com:o/r.git"), ("git@github.com:o/r.git", None));
        assert_eq!(split_tag("https://u@host/x"), ("https://u@host/x", None));
        assert_eq!(url_of("leex279/jelly-catalog").unwrap(), "https://github.com/leex279/jelly-catalog.git");
        assert_eq!(url_of("https://example.com/c.git").unwrap(), "https://example.com/c.git");
        assert!(url_of("just-a-word").is_err() && url_of("a/b/c").is_err());
        assert_eq!(split_spec("factory-run"), (None, "template", "factory-run"));
        assert_eq!(split_spec("design:acme"), (None, "design", "acme"));
        assert_eq!(split_spec("leex/design:acme"), (Some("leex"), "design", "acme"));
        let home = tempfile::tempdir().unwrap();
        assert!(add(home.path(), "-x").unwrap_err().contains("starts with -"));
        assert!(add(home.path(), "--upload-pack=evil").is_err());
    }

    #[test]
    fn a_tree_refuses_names_that_leave_it_and_symlinks() {
        for bad in ["..", "a..b", "a\\b", "c:d"] {
            assert!(bad_name(bad).is_some(), "{bad}");
        }
        assert!(bad_name("view.html").is_none() && bad_name(".hidden").is_none());
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "t/view.html", "<p/>");
        write(dir.path(), ".git/config", "");
        assert_eq!(check_tree(dir.path()), Ok(()), "the repo's own .git is not part of it");
        write(dir.path(), "t/sub/.git", "gitdir: elsewhere");
        assert!(check_tree(dir.path()).unwrap_err().contains("submodules"));
        fs::remove_file(dir.path().join("t/sub/.git")).unwrap();
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink("view.html", dir.path().join("t/link")).is_ok();
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_file("view.html", dir.path().join("t/link")).is_ok();
        if linked {
            assert!(check_tree(dir.path()).unwrap_err().contains("symlinks are not allowed"));
        } else {
            eprintln!("skipped: this OS user cannot make symlinks");
        }
    }

    // A kind that exists only here: the listing, the install driver and the receipts know no kind.
    fn fake_read(item: &Item) -> Result<(), String> {
        if item.dir.join("ok").exists() { Ok(()) } else { Err("no ok file".into()) }
    }
    fn fake_installed(_: &Path, _: &Client, item: &Item) -> Result<Status, String> {
        Ok(match item.manifest.name.as_str() {
            "same" => Status::Same(None),
            "old" => Status::Differs(Some(2)),
            _ => Status::Missing,
        })
    }
    fn fake_install(_: &Path, _: &Client, item: &Item, from: &Origin, _: bool) -> Result<Installed, String> {
        Ok(Installed { version: Some(1), said: format!("fake {} installed {}", item.manifest.name, from.note()) })
    }
    const FAKE: Kind = Kind { name: "fake", folder: "fakes", safety: Safety::Runs, read: fake_read, installed: fake_installed, install: fake_install };

    fn fake_catalog(root: &Path) {
        write(root, CATALOG, r#"{"schemaVersion":1,"name":"lab"}"#);
        for name in ["new", "same", "old", "broken"] {
            write(root, &format!("fakes/{name}/{ITEM}"), &format!(r#"{{"schemaVersion":1,"kind":"fake","name":"{name}","description":"{name} item"}}"#));
            if name != "broken" { write(root, &format!("fakes/{name}/ok"), ""); }
        }
        write(root, &format!("fakes/future/{ITEM}"), r#"{"schemaVersion":1,"kind":"fake","name":"future","compatibility":{"jelly":">=99"}}"#);
        write(root, &format!("misc/other/{ITEM}"), r#"{"schemaVersion":1,"kind":"widget","name":"other"}"#);
        write(root, &format!("fakes/v2/{ITEM}"), r#"{"schemaVersion":2,"kind":"fake","name":"v2"}"#);
        write(root, "fakes/bare/readme.txt", "no manifest");
        write(root, "notes/readme.txt", "ignored");
    }

    fn client() -> Client {
        Client { url: "http://127.0.0.1:1".into(), by: "agent".into() }
    }

    #[test]
    fn a_new_kind_is_one_table_entry_the_listing_and_install_know_nothing_about() {
        let dir = tempfile::tempdir().unwrap();
        fake_catalog(dir.path());
        let kinds = [FAKE];
        let (rows, down) = rows(dir.path(), dir.path(), &kinds, &client());
        assert_eq!(down, None);
        let text = |kind: &str, name: &str| rows.iter().find(|r| r.kind == kind && r.name == name).unwrap_or_else(|| panic!("{kind} {name}")).text.clone();
        assert_eq!(text("fake", "new"), "not installed · new item");
        assert_eq!(text("fake", "same"), "installed · same item");
        assert_eq!(text("fake", "old"), "newer in catalog (installed v2) · old item");
        assert_eq!(text("fake", "broken"), "refused: no ok file · broken item");
        assert_eq!(text("fake", "future"), "needs jelly >=99");
        assert_eq!(text("widget", "other"), "unknown kind widget (needs a newer jelly)");
        assert_eq!(text("?", "v2"), "invalid: jelly-item.json has schemaVersion 2 (needs a newer jelly)");
        assert_eq!(text("?", "bare"), "invalid: no jelly-item.json");
        assert!(rows.iter().all(|r| r.name != "readme.txt") && rows.len() == 8, "{}", rows.len());
        assert!(rows.windows(2).all(|w| (w[0].kind == "?") <= (w[1].kind == "?")), "invalid rows come last");

        // The driver: a Runs kind needs --yes, an unknown kind or a refused item never installs.
        let home = tempfile::tempdir().unwrap();
        save_config(home.path(), &[Entry { name: "lab".into(), source: dir.path().display().to_string(), tag: None, path: Some(dir.path().display().to_string()), commit: "abcdef0123".into() }]).unwrap();
        let mut said = Vec::new();
        let refuse = |spec: &str, yes: bool, said: &mut Vec<String>| install_one(home.path(), &kinds, &client(), spec, yes, said).unwrap_err();
        assert!(refuse("fake:new", false, &mut said).contains("--yes"));
        assert!(refuse("widget:other", true, &mut said).contains("unknown kind widget"));
        assert!(refuse("fake:future", true, &mut said).contains("needs jelly >=99"));
        assert!(refuse("fake:broken", true, &mut said).contains("no ok file"));
        assert!(refuse("fake:v2", true, &mut said).contains("schemaVersion 2"));
        assert!(refuse("fake:nope", true, &mut said).contains("no fake nope"));
        assert!(refuse("other/fake:new", true, &mut said).contains("no catalog other"));
        assert!(receipts(home.path()).is_empty(), "nothing refused left a receipt");
        install_one(home.path(), &kinds, &client(), "fake:new", true, &mut said).unwrap();
        assert_eq!(said, [format!("fake new: published in lab ({}) @abcdef0", dir.path().display()), "fake new installed from lab @abcdef0".to_string()]);
        let r = receipt(home.path(), "fake", "new").unwrap();
        assert_eq!((r.catalog.as_str(), r.commit.as_str(), r.installed["version"].as_u64()), ("lab", "abcdef0123", Some(1)));
        let mut said = Vec::new();
        install_one(home.path(), &kinds, &client(), "lab/fake:same", true, &mut said).unwrap();
        assert!(said[1].contains("already at lab @abcdef0"), "{said:?}");
        assert!(receipt(home.path(), "fake", "same").is_some(), "same bytes get a receipt too");
        assert!(remove(home.path(), "lab", false).unwrap_err().contains("--force"));
        assert_eq!(remove(home.path(), "lab", true), Ok(2));
        assert!(receipt(home.path(), "fake", "new").is_some(), "the installed things stay");
        assert!(dir.path().join(CATALOG).exists(), "a linked folder is never deleted");
    }

    #[test]
    fn the_same_item_in_two_catalogs_is_ambiguous() {
        let (a, b, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let entries: Vec<Entry> = [("one", &a), ("two", &b)].iter().map(|(name, d)| {
            write(d.path(), CATALOG, &format!(r#"{{"schemaVersion":1,"name":"{name}"}}"#));
            write(d.path(), &format!("fakes/x/{ITEM}"), r#"{"schemaVersion":1,"kind":"fake","name":"x"}"#);
            write(d.path(), "fakes/x/ok", "");
            Entry { name: name.to_string(), source: "s".into(), tag: None, path: Some(d.path().display().to_string()), commit: "local".into() }
        }).collect();
        save_config(home.path(), &entries).unwrap();
        let err = install_one(home.path(), &[FAKE], &client(), "fake:x", true, &mut Vec::new()).unwrap_err();
        assert!(err.contains("one/fake:x") && err.contains("two/fake:x"), "{err}");
        install_one(home.path(), &[FAKE], &client(), "two/fake:x", true, &mut Vec::new()).unwrap();
        assert_eq!(receipt(home.path(), "fake", "x").unwrap().catalog, "two");
    }

    #[test]
    fn check_reports_errors_and_warns_about_unknown_keys() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), CATALOG, r#"{"schemaVersion":1,"name":"lab","colour":"red"}"#);
        write(dir.path(), "templates/t/jelly-item.json", r#"{"schemaVersion":1,"kind":"template","name":"t","tags":[]}"#);
        write(dir.path(), "templates/t/view.html", "<p>x</p>");
        write(dir.path(), "templates/t/verbs.js", "const verbs = {};");
        write(dir.path(), "designs/d/jelly-item.json", r#"{"schemaVersion":1,"kind":"design","name":"d"}"#);
        write(dir.path(), "designs/d/DESIGN.md", "# d");
        let (errors, warnings) = check(dir.path(), KINDS);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        write(dir.path(), "templates/t/verbs.js", "const verbs = {");
        write(dir.path(), "designs/x/jelly-item.json", r#"{"schemaVersion":1,"kind":"recipe","name":"x"}"#);
        let (errors, _) = check(dir.path(), KINDS);
        assert!(errors.iter().any(|e| e.contains("verbs.js does not load")) && errors.iter().any(|e| e.contains("unknown kind recipe")), "{errors:?}");
    }

    #[test]
    fn write_item_makes_a_folder_a_catalog_item_and_keeps_an_authors_words() {
        let dir = tempfile::tempdir().unwrap();
        write_item(dir.path(), "template", "factory-run", "Factory run").unwrap();
        let m: ItemManifest = parse(&fs::read_to_string(dir.path().join(ITEM)).unwrap(), ITEM).unwrap();
        assert_eq!((m.kind.as_str(), m.name.as_str(), m.description.as_str()), ("template", "factory-run", "Factory run"));
        assert!(m.compatibility.unwrap().jelly.unwrap().starts_with(">="));
        write(dir.path(), ITEM, r#"{"schemaVersion":1,"kind":"template","name":"factory-run","description":"mine","compatibility":{"jelly":">=0.1"}}"#);
        write_item(dir.path(), "template", "factory-run", "Factory run").unwrap();
        assert!(fs::read_to_string(dir.path().join(ITEM)).unwrap().contains("mine"));
        assert_eq!(check_item_name(dir.path(), "template", "factory-run"), Ok(()));
        assert!(check_item_name(dir.path(), "template", "other").is_err());
        assert_eq!(check_item_name(tempfile::tempdir().unwrap().path(), "template", "x"), Ok(()));
    }
}
