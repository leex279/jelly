//! Templates: a jelly's layout saved once and made in many projects. Each
//! version is a folder, `templates/<name>/<n>/` in the home, `n` counting from
//! 1, and is never changed once saved. A jelly made from a template names the
//! version it shows (`Jelly::template`); saving a new version changes no copy.
//! A recipe is a starting point that is copied; a template stays linked.

use crate::store::{valid_file, valid_name, Error};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// What a template is about and how its copies get their data, for people and agents.
pub const DOC: &str = "TEMPLATE.md";

/// Optional: how an agent sets up what feeds a copy (scripts, schedules, the
/// data a project must provide), with the files in `setup/`. Saved with each
/// version, never copied into a copy or served: `jelly template T --out DIR`
/// writes them for the agent that sets a copy up.
pub const SETUP: &str = "SETUP.md";

/// One version's files.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files {
    pub view: String,
    pub verbs: String,
    /// The example state a copy starts with when it is given none.
    pub state: Value,
    /// TEMPLATE.md: what it is for, the state it reads, how data comes in.
    pub doc: String,
    /// The template's own assets, copied into each copy.
    pub assets: Vec<(String, Vec<u8>)>,
    /// SETUP.md, empty when the template has none.
    pub setup: String,
    /// The files SETUP.md uses, from `setup/`: scripts, configs.
    pub setup_files: Vec<(String, Vec<u8>)>,
}

/// Who saved a version, when, and what changed.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Version {
    #[serde(default)]
    pub version: u64,
    #[serde(default)]
    pub note: String,
    pub by: String,
    pub at_ms: u64,
}

fn dir(home: &Path, name: &str) -> Result<PathBuf, Error> {
    if name.contains(':') {
        return Err(Error::Invalid(format!("bad template name {name:?}: use 1-64 of a-z, 0-9, - and _")));
    }
    valid_name(name)?;
    Ok(home.join("templates").join(name))
}

/// Every template's name, sorted.
pub fn names(home: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(home.join("templates")).into_iter().flatten().flatten()
        .filter(|d| d.path().is_dir())
        .filter_map(|d| d.file_name().into_string().ok())
        .filter(|n| dir(home, n).is_ok())
        .collect();
    out.sort();
    out
}

/// The versions of a template, oldest first. NotFound when there is no such template.
pub fn versions(home: &Path, name: &str) -> Result<Vec<Version>, Error> {
    let at = dir(home, name)?;
    let mut out: Vec<Version> = fs::read_dir(&at).map_err(|_| missing(name))?.flatten()
        .filter_map(|d| d.file_name().to_str()?.parse::<u64>().ok())
        .filter(|n| *n > 0)
        .map(|n| {
            let text = fs::read_to_string(at.join(n.to_string()).join("version.json")).unwrap_or_default();
            let mut v: Version = serde_json::from_str(&text).unwrap_or(Version { version: n, note: String::new(), by: String::new(), at_ms: 0 });
            v.version = n;
            v
        })
        .collect();
    if out.is_empty() {
        return Err(missing(name));
    }
    out.sort_by_key(|v| v.version);
    Ok(out)
}

/// A name under `setup/`: `/`-separated segments that each pass `valid_file`, so
/// it cannot be empty, absolute, `..`, or hold a backslash or colon.
pub fn valid_path(path: &str) -> Result<(), Error> {
    if path.is_empty() || path.split('/').any(str::is_empty) {
        return Err(Error::Invalid(format!("bad file path {path:?}: empty segment")));
    }
    path.split('/').try_for_each(valid_file)
}

/// The files of a folder, sorted, as (name, path); with `deep`, those of its
/// subfolders too, named `sub/file`. A missing folder has none.
pub fn list(root: &Path, deep: bool) -> Result<Vec<(String, PathBuf)>, String> {
    fn walk(dir: &Path, prefix: &str, deep: bool, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
        let Ok(entries) = fs::read_dir(dir) else { return Ok(()) };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|f| f.path()).collect();
        paths.sort();
        for p in paths {
            let name = p.file_name().and_then(|n| n.to_str()).ok_or_else(|| format!("{}: not a file name", p.display()))?;
            let rel = format!("{prefix}{name}");
            if p.is_file() {
                out.push((rel, p));
            } else if p.is_dir() && deep {
                walk(&p, &format!("{rel}/"), deep, out)?;
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, "", deep, &mut out)?;
    Ok(out)
}

/// The newest version of a template.
pub fn latest(home: &Path, name: &str) -> Result<u64, Error> {
    Ok(versions(home, name)?.last().map_or(0, |v| v.version))
}

/// Version `n` of a template, or its newest with `None`; returns which it read.
pub fn read(home: &Path, name: &str, n: Option<u64>) -> Result<(u64, Files), Error> {
    let n = match n {
        Some(n) => n,
        None => latest(home, name)?,
    };
    let at = dir(home, name)?.join(n.to_string());
    if !at.join("view.html").is_file() {
        versions(home, name)?; // says when the template itself is missing
        return Err(Error::NotFound(format!("template {name} v{n}; `jelly template {name}` lists its versions")));
    }
    let text = |file: &str| fs::read_to_string(at.join(file)).map_err(|e| Error::Invalid(format!("could not read {file} of template {name} v{n}: {e}")));
    let state = match fs::read_to_string(at.join("state.json")) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| Error::Invalid(format!("state.json of template {name} v{n} is not JSON: {e}")))?,
        Err(_) => Value::Object(Default::default()),
    };
    let folder = |sub: &str| -> Result<Vec<(String, Vec<u8>)>, Error> {
        let mut out = Vec::new();
        for (file, path) in list(&at.join(sub), sub == "setup").unwrap_or_default() {
            if valid_path(&file).is_err() { continue }
            let bytes = fs::read(&path).map_err(|e| Error::Invalid(format!("could not read {sub}/{file} of template {name} v{n}: {e}")))?;
            out.push((file, bytes));
        }
        Ok(out)
    };
    let optional = |file: &str| fs::read_to_string(at.join(file)).unwrap_or_default();
    Ok((n, Files {
        view: text("view.html")?,
        verbs: text("verbs.js")?,
        state,
        doc: optional(DOC),
        assets: folder("assets")?,
        setup: optional(SETUP),
        setup_files: folder("setup")?,
    }))
}

/// A template folder as `jelly pull` and `jelly template T --out` write it: view.html
/// and verbs.js are required, the rest is read when there. It reads names and
/// bytes only; `save` and the daemon judge them.
pub fn read_dir(dir: &Path) -> Result<Files, String> {
    let text = |f: &str| fs::read_to_string(dir.join(f)).map_err(|e| format!("{}: {e}", dir.join(f).display()));
    let state = match fs::read_to_string(dir.join("state.json")) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| format!("{}: not JSON: {e}", dir.join("state.json").display()))?,
        Err(_) => Value::Object(Default::default()),
    };
    let folder = |sub: &str| -> Result<Vec<(String, Vec<u8>)>, String> {
        let mut out = Vec::new();
        for (name, p) in list(&dir.join(sub), sub == "setup")? {
            out.push((name, fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?));
        }
        Ok(out)
    };
    Ok(Files {
        view: text("view.html")?,
        verbs: text("verbs.js")?,
        state,
        doc: fs::read_to_string(dir.join(DOC)).unwrap_or_default(),
        assets: folder("assets")?,
        setup: fs::read_to_string(dir.join(SETUP)).unwrap_or_default(),
        setup_files: folder("setup")?,
    })
}

/// The body of `PUT /api/templates/{name}` that saves `files` as a new version.
pub fn save_body(files: &Files, note: &str, by: &str) -> Value {
    use base64::Engine as _;
    let pack = |list: &[(String, Vec<u8>)]| -> serde_json::Map<String, Value> {
        list.iter().map(|(f, b)| (f.clone(), Value::String(base64::engine::general_purpose::STANDARD.encode(b)))).collect()
    };
    serde_json::json!({"view": files.view, "verbs": files.verbs, "state": files.state, "doc": files.doc, "assets": pack(&files.assets),
        "setup": files.setup, "setup_files": pack(&files.setup_files), "note": note, "by": by})
}

/// Saves `files` as the template's next version and returns its number. An
/// existing version is never changed, and no copy is.
pub fn save(home: &Path, name: &str, files: &Files, note: &str, by: &str) -> Result<u64, Error> {
    let at = dir(home, name)?;
    crate::verbs::check(&files.verbs).map_err(|e| Error::Invalid(format!("verbs rejected, template not saved: {e}")))?;
    for (file, _) in &files.assets {
        valid_file(file)?;
    }
    for (file, _) in &files.setup_files {
        valid_path(file)?;
    }
    if files.setup.trim().is_empty() && !files.setup_files.is_empty() {
        return Err(Error::Invalid(format!("setup/ needs a {SETUP} that says how to use its files; template not saved")));
    }
    let n = versions(home, name).map_or(0, |v| v.last().map_or(0, |v| v.version)) + 1;
    let fail = |e: std::io::Error| Error::Invalid(format!("could not save template {name}: {e}"));
    // Written beside the versions under a hidden name, then renamed: a version is there whole or not at all.
    let part = at.join(format!(".saving-{n}"));
    let _ = fs::remove_dir_all(&part);
    fs::create_dir_all(part.join("assets")).and_then(|()| fs::create_dir_all(part.join("setup"))).map_err(fail)?;
    let meta = Version { version: n, note: note.trim().into(), by: by.into(), at_ms: crate::server::now_ms() };
    let state = serde_json::to_string_pretty(&files.state).unwrap_or_else(|_| "{}".into());
    let written = fs::write(part.join("view.html"), &files.view)
        .and_then(|()| fs::write(part.join("verbs.js"), &files.verbs))
        .and_then(|()| fs::write(part.join("state.json"), state))
        .and_then(|()| fs::write(part.join(DOC), &files.doc))
        .and_then(|()| fs::write(part.join("version.json"), serde_json::to_string_pretty(&meta).unwrap_or_default()))
        .and_then(|()| files.assets.iter().try_for_each(|(f, b)| fs::write(part.join("assets").join(f), b)))
        .and_then(|()| if files.setup.trim().is_empty() { Ok(()) } else { fs::write(part.join(SETUP), &files.setup) })
        .and_then(|()| files.setup_files.iter().try_for_each(|(f, b)| {
            let to = part.join("setup").join(f);
            if let Some(up) = to.parent() { fs::create_dir_all(up)?; }
            fs::write(to, b)
        }))
        .and_then(|()| fs::rename(&part, at.join(n.to_string())));
    if let Err(e) = written {
        let _ = fs::remove_dir_all(&part);
        return Err(fail(e));
    }
    Ok(n)
}

/// Removes a template and every version of it. The caller refuses this while
/// a jelly is made from it.
pub fn remove(home: &Path, name: &str) -> Result<(), Error> {
    let at = dir(home, name)?;
    versions(home, name)?;
    fs::remove_dir_all(at).map_err(|e| Error::Invalid(format!("could not remove template {name}: {e}")))
}

/// The first line of TEMPLATE.md that says something, without heading marks.
pub fn about(doc: &str) -> String {
    doc.lines().map(|l| l.trim().trim_start_matches('#').trim()).find(|l| !l.is_empty()).unwrap_or("").to_string()
}

fn missing(name: &str) -> Error {
    Error::NotFound(format!("template {name}; `jelly template` lists them"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn files(view: &str) -> Files {
        Files { view: view.into(), verbs: "const verbs = {};".into(), state: json!({"repo": "example/repo"}), doc: "# Factory run\n\nState: repo.".into(), assets: vec![("logo.svg".into(), b"<svg/>".to_vec())], ..Files::default() }
    }

    #[test]
    fn each_save_is_a_new_version_and_never_changes_an_old_one() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(save(home.path(), "factory-run", &files("<p>one</p>"), "first", "agent").unwrap(), 1);
        assert_eq!(save(home.path(), "factory-run", &files("<p>two</p>"), "second", "agent").unwrap(), 2);
        assert_eq!(read(home.path(), "factory-run", Some(1)).unwrap(), (1, files("<p>one</p>")));
        assert_eq!(read(home.path(), "factory-run", None).unwrap().1.view, "<p>two</p>");
        let v = versions(home.path(), "factory-run").unwrap();
        assert_eq!(v.iter().map(|v| (v.version, v.note.as_str())).collect::<Vec<_>>(), [(1, "first"), (2, "second")]);
        assert_eq!(names(home.path()), ["factory-run"]);
        assert_eq!(about(&read(home.path(), "factory-run", None).unwrap().1.doc), "Factory run");
    }

    #[test]
    fn bad_verbs_names_and_files_save_nothing() {
        let home = tempfile::tempdir().unwrap();
        let mut bad = files("<p>x</p>");
        bad.verbs = "const verbs = {".into();
        assert!(save(home.path(), "t", &bad, "", "agent").is_err());
        let mut bad = files("<p>x</p>");
        bad.assets = vec![("../escape".into(), vec![])];
        assert!(save(home.path(), "t", &bad, "", "agent").is_err());
        for name in ["p:t", "../t", "T", ""] {
            assert!(save(home.path(), name, &files("<p>x</p>"), "", "agent").is_err(), "{name}");
        }
        assert!(names(home.path()).is_empty());
        assert!(matches!(read(home.path(), "t", None), Err(Error::NotFound(_))));
    }

    #[test]
    fn remove_takes_every_version() {
        let home = tempfile::tempdir().unwrap();
        save(home.path(), "t", &files("<p>x</p>"), "", "agent").unwrap();
        save(home.path(), "t", &files("<p>y</p>"), "", "agent").unwrap();
        remove(home.path(), "t").unwrap();
        assert!(names(home.path()).is_empty());
        assert!(remove(home.path(), "t").is_err());
    }

    #[test]
    fn setup_instructions_and_files_are_kept_with_their_version() {
        let home = tempfile::tempdir().unwrap();
        let mut with = files("<p>one</p>");
        with.setup = "# Setup\n\nRun setup/feed.sh every 5 minutes.".into();
        with.setup_files = vec![("feed.sh".into(), b"#!/bin/sh\necho {}".to_vec())];
        save(home.path(), "t", &with, "", "agent").unwrap();
        save(home.path(), "t", &files("<p>two</p>"), "", "agent").unwrap();
        let (_, one) = read(home.path(), "t", Some(1)).unwrap();
        assert_eq!((one.setup.as_str(), one.setup_files.clone()), (with.setup.as_str(), with.setup_files.clone()));
        let (_, two) = read(home.path(), "t", Some(2)).unwrap();
        assert!(two.setup.is_empty() && two.setup_files.is_empty(), "each version has its own");

        let mut orphan = files("<p>three</p>");
        orphan.setup_files = vec![("feed.sh".into(), b"x".to_vec())];
        assert!(save(home.path(), "t", &orphan, "", "agent").unwrap_err().to_string().contains("SETUP.md"));
        let mut bad = with.clone();
        bad.setup_files = vec![("../x.sh".into(), b"x".to_vec())];
        assert!(save(home.path(), "t", &bad, "", "agent").is_err());
        for path in ["a/../b", "../x", "/abs", "a//b", r"a\b", "a:b", "a/", "", "a/.hid"] {
            let mut bad = with.clone();
            bad.setup_files = vec![(path.into(), b"x".to_vec())];
            assert!(save(home.path(), "t", &bad, "", "agent").is_err(), "{path:?} accepted");
        }
        assert_eq!(latest(home.path(), "t").unwrap(), 2, "nothing saved by a refused save");
        let mut nested = with.clone();
        nested.setup_files = vec![("archon/x.yaml".into(), b"a: 1
".to_vec()), ("feed.sh".into(), b"x".to_vec())];
        assert_eq!(save(home.path(), "t", &nested, "", "agent").unwrap(), 3);
        let (_, three) = read(home.path(), "t", Some(3)).unwrap();
        assert_eq!(three.setup_files, nested.setup_files, "subfolders round-trip");
        let dir = home.path().join("out");
        fs::create_dir_all(dir.join("setup/archon")).unwrap();
        fs::write(dir.join("view.html"), "v").unwrap();
        fs::write(dir.join("verbs.js"), "").unwrap();
        fs::write(dir.join("setup/archon/x.yaml"), "a: 1
").unwrap();
        assert_eq!(read_dir(&dir).unwrap().setup_files, vec![("archon/x.yaml".to_string(), b"a: 1
".to_vec())]);
    }
}
