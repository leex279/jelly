//! Host-local installed extension packages. A package version is copied before
//! it becomes active; the registry is the only mutable activation record.
use crate::store::{valid_file, valid_name, write_atomic};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize)]
struct Installed {
    version: String,
    enabled: bool,
    versions: Vec<String>,
}
type Registry = BTreeMap<String, Installed>;

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn base(home: &Path) -> PathBuf {
    home.join("extensions")
}
fn registry(home: &Path) -> PathBuf {
    base(home).join("registry.json")
}
fn package(home: &Path, name: &str, version: &str) -> PathBuf {
    base(home).join(name).join("versions").join(version)
}
fn lock(home: &Path) -> Result<fs::File, String> {
    fs::create_dir_all(base(home)).map_err(error)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(base(home).join("registry.lock"))
        .map_err(error)?;
    file.lock().map_err(error)?;
    Ok(file)
}
fn read_registry(home: &Path) -> Result<Registry, String> {
    let text = match fs::read_to_string(registry(home)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Registry::new()),
        Err(e) => return Err(error(e)),
    };
    let records: Registry = serde_json::from_str(&text).map_err(error)?;
    for (name, record) in &records {
        name_id(name)?;
        semver(&record.version)?;
        for version in &record.versions {
            semver(version)?;
        }
        if !record.versions.contains(&record.version) {
            return Err(format!(
                "extension {name}: active version missing from registry"
            ));
        }
    }
    Ok(records)
}
fn save(home: &Path, records: &Registry) -> Result<(), String> {
    write_atomic(
        &registry(home),
        &serde_json::to_vec_pretty(records).map_err(error)?,
    )
    .map_err(error)
}
fn name_id(name: &str) -> Result<(), String> {
    if name.contains(':') {
        return Err(format!("invalid extension identifier {name:?}"));
    }
    valid_name(name).map_err(error)?;
    valid_file(name).map_err(error)
}
fn number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0'))
}
fn semver(s: &str) -> Result<(), String> {
    let (main, build) = s.split_once('+').map_or((s, None), |(a, b)| (a, Some(b)));
    let (core, pre) = main
        .split_once('-')
        .map_or((main, None), |(a, b)| (a, Some(b)));
    let identifiers = |part: &str, prerelease: bool| {
        part.split('.').all(|id| {
            !id.is_empty()
                && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && (!prerelease || !id.bytes().all(|b| b.is_ascii_digit()) || number(id))
        })
    };
    if core.split('.').count() != 3
        || !core.split('.').all(number)
        || !build.is_none_or(|b| identifiers(b, false))
        || !pre.is_none_or(|p| identifiers(p, true))
        || s.len() > 128
    {
        return Err(format!("invalid extension version {s:?}, expected semver"));
    }
    Ok(())
}
fn field<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("missing or invalid {key}"))
}
fn array<'a>(value: &'a Value, key: &str) -> Result<&'a [Value], String> {
    match value.get(key) {
        None => Ok(&[]),
        Some(v) => v
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| format!("{key} must be an array")),
    }
}
fn path(root: &Path, rel: &str, folder: bool) -> Result<PathBuf, String> {
    if rel.is_empty() || rel.split('/').any(|part| valid_file(part).is_err()) {
        return Err(format!("unsafe package path {rel:?}"));
    }
    let at = root.join(rel);
    if (folder && at.is_dir()) || (!folder && at.is_file()) {
        Ok(at)
    } else {
        Err(format!(
            "missing package {} {rel:?}",
            if folder { "folder" } else { "file" }
        ))
    }
}
fn ui_entry(root: &Path, rel: &str) -> Result<(), String> {
    if !rel.starts_with("ui/") || !rel.ends_with(".html") {
        return Err("entry must name an HTML file under ui/".into());
    }
    path(root, rel, false)?;
    Ok(())
}
fn ids(items: &[Value]) -> Result<BTreeSet<String>, String> {
    let mut ids = BTreeSet::new();
    for item in items {
        let id = field(item, "id")?;
        name_id(id)?;
        if !ids.insert(id.into()) {
            return Err(format!("duplicate id {id}"));
        }
    }
    Ok(ids)
}
fn manifest(root: &Path) -> Result<Value, String> {
    serde_json::from_slice(&fs::read(root.join(crate::catalog::ITEM)).map_err(error)?)
        .map_err(error)
}

/// Validates the manifest and all of its declared files without executing them.
pub fn validate(root: &Path) -> Result<Value, String> {
    crate::catalog::check_tree(root)?;
    let m = manifest(root)?;
    if m["schemaVersion"] != 1 || m["kind"] != "extension" || m["extensionApi"] != 1 {
        return Err("expected schemaVersion 1, kind extension and extensionApi 1".into());
    }
    name_id(field(&m, "name")?)?;
    field(&m, "title")?;
    semver(field(&m, "version")?)?;
    if m.get("category").is_some() {
        field(&m, "category")?;
    }
    let needs = array(&m, "requires")?;
    if needs.len() > 1 || needs.iter().any(|r| r != "media") {
        return Err("unsupported dependency, expected requires: [\"media\"]".into());
    }
    if !m["permissions"].is_array()
        || array(&m, "permissions")?
            .iter()
            .any(|p| p.as_str().is_none_or(|s| s.trim().is_empty()))
    {
        return Err("permissions must be an array of non-empty strings".into());
    }
    let permissions = array(&m, "permissions")?;
    for p in permissions {
        if !matches!(
            p.as_str(),
            Some(
                "jellies.read"
                    | "jellies.create"
                    | "jellies.invoke"
                    | "media.read"
                    | "media.upload"
                    | "extension.storage"
                    | "jobs.run"
            )
        ) {
            return Err(format!("unknown permission {p}"));
        }
    }
    let c = &m["contributes"];
    if let Some(item) = c.get("attachment") {
        name_id(field(item, "kind")?)?;
        let verb = field(item, "verb")?;
        if verb.len() > 64
            || !verb
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err("invalid attachment verb".into());
        }
        let formats = array(item, "extensions")?;
        if formats.is_empty()
            || formats.iter().any(|v| {
                v.as_str().is_none_or(|s| {
                    s.is_empty()
                        || s.len() > 16
                        || !s
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                })
            })
        {
            return Err("invalid attachment formats".into());
        }
        if !["media.upload", "jellies.invoke"]
            .iter()
            .all(|p| permissions.iter().any(|v| v == *p))
        {
            return Err("attachment requires media.upload and jellies.invoke".into());
        }
    }
    if !c.is_object() {
        return Err("contributes must be an object".into());
    }
    for (key, file) in [
        ("recipes", "RECIPE.md"),
        ("templates", "view.html"),
        ("designs", "DESIGN.md"),
    ] {
        let mut names = BTreeSet::new();
        for item in array(c, key)? {
            let rel = item
                .as_str()
                .ok_or_else(|| format!("{key} entries must be paths"))?;
            name_id(rel)?;
            let folder = path(&root.join(key), rel, true)?;
            let name = rel;
            name_id(name)?;
            if !names.insert(name) {
                return Err(format!("duplicate {key} name {name}"));
            }
            path(&folder, file, false)?;
            if key == "templates" {
                let files = crate::template::read_dir(&folder)?;
                crate::verbs::check(&files.verbs).map_err(error)?;
                if files.setup.trim().is_empty() && !files.setup_files.is_empty() {
                    return Err("template setup/ needs SETUP.md".into());
                }
            } else if key == "recipes" {
                path(&folder, "view.html", false)?;
                path(&folder, "verbs.js", false)?;
                if folder.join("state.json").exists() {
                    serde_json::from_slice::<Value>(
                        &fs::read(folder.join("state.json")).map_err(error)?,
                    )
                    .map_err(error)?;
                }
                crate::verbs::check(&fs::read_to_string(folder.join("verbs.js")).map_err(error)?)
                    .map_err(error)?;
            }
        }
    }
    let pages = array(c, "pages")?;
    let page_ids = ids(pages)?;
    for page in pages {
        field(page, "title")?;
        ui_entry(root, field(page, "entry")?)?;
    }
    for side in array(c, "sidebar")? {
        field(side, "title")?;
        if !page_ids.contains(field(side, "page")?) {
            return Err("sidebar refers to unknown page".into());
        }
    }
    let mut job_ids = BTreeSet::new();
    if let Some(service) = m.get("service") {
        if !matches!(field(service, "runtime")?, "python3" | "node") {
            return Err("unsupported service runtime".into());
        }
        path(root, field(service, "entry")?, false)?;
        let jobs = array(service, "jobs")?;
        job_ids = ids(jobs)?;
        for job in jobs {
            field(job, "title")?;
        }
    }
    let actions = array(c, "actions")?;
    ids(actions)?;
    for action in actions {
        field(action, "title")?;
        if !matches!(
            field(action, "location")?,
            "jelly.toolbar" | "jelly.context" | "project.context"
        ) {
            return Err("unsupported action location".into());
        }
        match (action.get("job"), action.get("page")) {
            (Some(j), None) if j.as_str().is_some_and(|id| job_ids.contains(id)) => {}
            (None, Some(p)) if p.as_str().is_some_and(|id| page_ids.contains(id)) => {}
            _ => return Err("action must refer to one declared job or page".into()),
        }
    }
    let panels = array(c, "panels")?;
    ids(panels)?;
    for panel in panels {
        field(panel, "title")?;
        let slot = field(panel, "slot")?;
        if slot != "jelly.panel" && !slot.starts_with("jelly.panel.") {
            return Err("unsupported panel slot".into());
        }
        ui_entry(root, field(panel, "entry")?)?;
    }
    for item in actions.iter().chain(panels) {
        if let Some(when) = item.get("when") {
            field(when, "kind")?;
        }
    }
    let skills = array(c, "skills")?;
    ids(skills)?;
    for skill in skills {
        let rel = field(skill, "path")?;
        if !rel.starts_with("skills/") || !rel.ends_with("/SKILL.md") {
            return Err("skill path must be skills/NAME/SKILL.md".into());
        }
        path(root, rel, false)?;
    }
    Ok(m)
}

fn names(m: &Value, kind: &str) -> Result<BTreeSet<String>, String> {
    Ok(array(&m["contributes"], kind)?
        .iter()
        .filter_map(Value::as_str)
        .map(|s| s.rsplit('/').next().unwrap_or(s).to_owned())
        .collect())
}
fn collision(home: &Path, records: &Registry, m: &Value) -> Result<(), String> {
    let own = field(m, "name")?;
    for kind in ["recipes", "templates", "designs"] {
        let want = names(m, kind)?;
        for name in &want {
            let occupied = match kind {
                "recipes" => crate::recipes::get(name).is_ok(),
                "templates" => crate::template::versions(home, name)
                    .is_ok_and(|v| v.iter().any(|v| v.by != format!("extension:{own}"))),
                "designs" => {
                    crate::design::preset(name).is_some() || design_conflict(home, own, name)?
                }
                _ => false,
            };
            if occupied {
                return Err(format!("{kind} name {name} already exists"));
            }
        }
        for (other, r) in records
            .iter()
            .filter(|(n, r)| n.as_str() != own && r.enabled)
        {
            let other_manifest = manifest(&package(home, other, &r.version))?;
            if let Some(target) = m["contributes"].get("attachment") {
                if other_manifest["contributes"]["attachment"]["kind"] == target["kind"] {
                    return Err(format!("attachment kind already handled by {other}"));
                }
            }
            let have = names(&other_manifest, kind)?;
            if let Some(name) = want.intersection(&have).next() {
                return Err(format!("{kind} name {name} is contributed by {other}"));
            }
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct DesignOwner {
    extension: String,
    revisions: Vec<Vec<u8>>,
}
fn design_owners(home: &Path) -> PathBuf {
    base(home).join("design-owners.json")
}
fn read_design_owners(home: &Path) -> Result<BTreeMap<String, DesignOwner>, String> {
    match fs::read(design_owners(home)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(error),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(error(e)),
    }
}
fn design_conflict(home: &Path, own: &str, name: &str) -> Result<bool, String> {
    let dest = home.join("designs").join(format!("{name}.md"));
    let have = match fs::read(&dest) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(error(e)),
    };
    let owners = read_design_owners(home)?;
    Ok(!owners
        .get(name)
        .is_some_and(|o| o.extension == own && o.revisions.contains(&have)))
}
/// Materializes contributed designs and normal immutable template versions.
fn activate(home: &Path, root: &Path, m: &Value) -> Result<(), String> {
    let own = field(m, "name")?;
    let by = format!("extension:{own}");
    for name in names(m, "templates")? {
        let files = crate::template::read_dir(&root.join("templates").join(&name))?;
        if crate::template::read(home, &name, None).is_ok_and(|(_, have)| have == files) {
            continue;
        }
        crate::template::save(
            home,
            &name,
            &files,
            &format!("extension {own} {}", field(m, "version")?),
            &by,
        )
        .map_err(error)?;
    }
    let mut owners = read_design_owners(home)?;
    for name in names(m, "designs")? {
        let bytes = fs::read(root.join("designs").join(&name).join("DESIGN.md")).map_err(error)?;
        let dest = home.join("designs").join(format!("{name}.md"));
        if design_conflict(home, own, &name)? {
            return Err(format!("design {name} has been edited"));
        }
        let owner = owners.entry(name).or_insert_with(|| DesignOwner {
            extension: own.into(),
            revisions: vec![],
        });
        if owner.extension != own {
            *owner = DesignOwner {
                extension: own.into(),
                revisions: vec![],
            };
        }
        if !owner.revisions.contains(&bytes) {
            owner.revisions.push(bytes.clone());
            write_atomic(
                &design_owners(home),
                &serde_json::to_vec_pretty(&owners).map_err(error)?,
            )
            .map_err(error)?;
        }
        if fs::read(&dest).is_ok_and(|b| b == bytes) {
            continue;
        }
        fs::create_dir_all(dest.parent().unwrap()).map_err(error)?;
        write_atomic(&dest, &bytes).map_err(error)?;
    }
    Ok(())
}

pub fn list(home: &Path) -> Result<Vec<Value>, String> {
    read_registry(home)?
        .into_iter()
        .map(|(name, r)| {
            // A missing package should not prevent unrelated extensions from loading.
            let mut m = match manifest(&package(home, &name, &r.version)) {
                Ok(m) if m["name"]==name && m["version"]==r.version => m,
                _ => json!({"name":name,"title":name,"version":r.version,"error":"Missing or invalid package. Reinstall on the host."}),
            };
            m["enabled"] = json!(r.enabled && m.get("error").is_none());
            m["versions"] = json!(r.versions);
            Ok(m)
        })
        .collect()
}
pub fn dir(home: &Path, id: &str) -> Result<PathBuf, String> {
    name_id(id)?;
    let records = read_registry(home)?;
    let r = records
        .get(id)
        .ok_or_else(|| format!("no extension {id}"))?;
    if !r.enabled {
        return Err(format!("extension {id} is disabled"));
    }
    Ok(package(home, id, &r.version))
}
fn files(root: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>, String> {
    fn walk(root: &Path, from: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) -> Result<(), String> {
        for entry in fs::read_dir(from).map_err(error)? {
            let entry = entry.map_err(error)?;
            if from == root && entry.file_name() == ".git" {
                continue;
            }
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "non-UTF8 package filename")?;
            valid_file(&name).map_err(error)?;
            let p = entry.path();
            let t = entry.file_type().map_err(error)?;
            if t.is_dir() {
                walk(root, &p, out)?;
            } else if t.is_file() {
                out.insert(
                    p.strip_prefix(root).map_err(error)?.into(),
                    fs::read(&p).map_err(error)?,
                );
            } else {
                return Err(format!("unsafe package entry {}", p.display()));
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out)?;
    Ok(out)
}
pub fn install(home: &Path, root: &Path, yes: bool) -> Result<String, String> {
    if !yes {
        return Err("extensions may run code; inspect the package, then pass --yes".into());
    }
    let m = validate(root)?;
    let (name, version) = (field(&m, "name")?, field(&m, "version")?);
    let bytes = files(root)?;
    let _lock = lock(home)?;
    let mut records = read_registry(home)?;
    collision(home, &records, &m)?;
    let target = package(home, name, version);
    if target.exists() {
        if files(&target)? != bytes {
            return Err(format!("extension {name} version {version} already exists with different bytes; use a new version"));
        }
    } else {
        let parent = target.parent().unwrap();
        let stage = parent.join(format!(".staging-{}", crate::server::now_ms()));
        fs::create_dir_all(parent).map_err(error)?;
        fs::create_dir(&stage).map_err(error)?;
        let result = (|| {
            for (p, b) in &bytes {
                let dest = stage.join(p);
                fs::create_dir_all(dest.parent().unwrap()).map_err(error)?;
                fs::write(dest, b).map_err(error)?;
            }
            if validate(&stage)? != m {
                return Err("package changed during install".into());
            }
            fs::rename(&stage, &target).map_err(error)
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&stage);
        }
        result?;
    }
    activate(home, &target, &m)?;
    let r = records.entry(name.into()).or_insert(Installed {
        version: version.into(),
        enabled: true,
        versions: vec![],
    });
    r.versions.retain(|v| v != version);
    r.versions.push(version.into());
    r.version = version.into();
    r.enabled = true;
    save(home, &records)?;
    Ok(format!("extension {name} {version} installed and enabled"))
}
pub fn manage(
    home: &Path,
    action: &str,
    name: &str,
    version: Option<&str>,
) -> Result<String, String> {
    name_id(name)?;
    let _lock = lock(home)?;
    let mut records = read_registry(home)?;
    let mut r = records
        .get(name)
        .cloned()
        .ok_or_else(|| format!("no extension {name}"))?;
    match action {
        "disable" => r.enabled = false,
        "enable" => r.enabled = true,
        "rollback" => {
            let wanted = version
                .or_else(|| {
                    r.versions
                        .iter()
                        .rev()
                        .find(|v| *v != &r.version)
                        .map(String::as_str)
                })
                .ok_or("no previous version")?
                .to_owned();
            if !r.versions.contains(&wanted) {
                return Err(format!("no installed version {wanted}"));
            }
            r.version = wanted;
        }
        "remove" => {
            records.remove(name);
            save(home, &records)?;
            fs::remove_dir_all(base(home).join(name)).map_err(error)?;
            return Ok(format!("extension {name} removed"));
        }
        _ => return Err(format!("unknown extension action {action}")),
    }
    if r.enabled {
        let root = package(home, name, &r.version);
        let m = validate(&root)?;
        collision(home, &records, &m)?;
        activate(home, &root, &m)?;
    }
    records.insert(name.into(), r);
    save(home, &records)?;
    Ok(format!("extension {name}: {action} complete"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_package(root: &Path, version: &str) {
        fs::create_dir_all(root.join("ui")).unwrap();
        fs::write(root.join("ui/page.html"), version).unwrap();
        fs::write(
            root.join(crate::catalog::ITEM),
            json!({
                "schemaVersion":1,"kind":"extension","extensionApi":1,"name":"example",
                "title":"Example","version":version,"permissions":[],
                "contributes":{"pages":[{"id":"home","title":"Home","entry":"ui/page.html"}]}
            })
            .to_string(),
        )
        .unwrap();
    }

    #[test]
    fn immutable_versions_activation_and_removal() {
        let home = tempfile::tempdir().unwrap();
        let source = tempfile::tempdir().unwrap();
        write_package(source.path(), "1.0.0");
        assert!(install(home.path(), source.path(), false).is_err());
        install(home.path(), source.path(), true).unwrap();
        fs::write(source.path().join("ui/page.html"), "different").unwrap();
        assert!(install(home.path(), source.path(), true)
            .unwrap_err()
            .contains("different bytes"));
        assert_eq!(
            fs::read_to_string(dir(home.path(), "example").unwrap().join("ui/page.html")).unwrap(),
            "1.0.0"
        );
        write_package(source.path(), "2.0.0");
        install(home.path(), source.path(), true).unwrap();
        assert_eq!(
            list(home.path()).unwrap()[0]["versions"],
            json!(["1.0.0", "2.0.0"])
        );
        manage(home.path(), "rollback", "example", None).unwrap();
        assert_eq!(list(home.path()).unwrap()[0]["version"], "1.0.0");
        manage(home.path(), "disable", "example", None).unwrap();
        assert!(dir(home.path(), "example").is_err());
        manage(home.path(), "enable", "example", None).unwrap();
        assert!(dir(home.path(), "example").is_ok());
        manage(home.path(), "remove", "example", None).unwrap();
        assert!(list(home.path()).unwrap().is_empty());
    }

    #[test]
    fn traversal_and_unknown_action_targets_are_refused() {
        let source = tempfile::tempdir().unwrap();
        write_package(source.path(), "1.0.0");
        let mut m = manifest(source.path()).unwrap();
        m["contributes"]["pages"][0]["entry"] = json!("../page.html");
        fs::write(source.path().join(crate::catalog::ITEM), m.to_string()).unwrap();
        assert!(validate(source.path()).is_err());
        m["contributes"]["pages"][0]["entry"] = json!("ui/page.html");
        m["contributes"]["actions"] =
            json!([{"id":"bad","title":"Bad","location":"jelly.toolbar","job":"shell"}]);
        fs::write(source.path().join(crate::catalog::ITEM), m.to_string()).unwrap();
        assert!(validate(source.path()).is_err());
    }
}
