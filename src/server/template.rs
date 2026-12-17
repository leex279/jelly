//! Templates over HTTP: save a version, list and read them, make a copy, and
//! move copies to another version. A copy is reshaped through `apply` with
//! `Op::Shape`, so it keeps its state and gets an event, an undo step and, while
//! shared, the change on its relay, exactly as any other shape.

use super::*;
use crate::store::TemplateRef;
use crate::template::{self as tpl, Files};
use base64::Engine as _;
use std::collections::BTreeMap;

/// One save at a time, so two saves never take the same version number.
pub(super) static SAVING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn home(app: &App) -> std::path::PathBuf {
    app.store.lock().expect("store lock").home().to_path_buf()
}

/// The jellies made from template `name`, with the version each shows.
fn copies(store: &Store, name: &str) -> Vec<(String, u64)> {
    store.list().filter_map(|j| j.template.as_ref().filter(|t| t.name == name).map(|t| (j.name.clone(), t.version))).collect()
}

fn b64(files: &[(String, Vec<u8>)]) -> BTreeMap<String, String> {
    files.iter().map(|(f, b)| (f.clone(), base64::engine::general_purpose::STANDARD.encode(b))).collect()
}

fn unb64(what: &str, files: BTreeMap<String, String>) -> Result<Vec<(String, Vec<u8>)>, ApiError> {
    files.into_iter().map(|(file, text)| {
        let bytes = base64::engine::general_purpose::STANDARD.decode(text.as_bytes()).map_err(|e| Error::Invalid(format!("{what} {file} is not base64: {e}")))?;
        Ok((file, bytes))
    }).collect()
}

/// Whether a version says how to set up what feeds a copy, and with how many files.
fn setup_json(files: &Files) -> Value {
    if files.setup.trim().is_empty() { Value::Null } else { json!({"files": files.setup_files.iter().map(|(f, _)| f).collect::<Vec<_>>()}) }
}

fn copies_json(copies: &[(String, u64)]) -> Value {
    json!(copies.iter().map(|(j, v)| json!({"jelly": j, "version": v})).collect::<Vec<_>>())
}

/// Every template: what it is for, its newest version and its copies.
pub(super) async fn list(State(app): State<Shared>) -> Json<Value> {
    let store = app.store.lock().expect("store lock");
    let home = store.home().to_path_buf();
    Json(json!(tpl::names(&home).into_iter().filter_map(|name| {
        let latest = tpl::latest(&home, &name).ok()?;
        let doc = tpl::read(&home, &name, Some(latest)).map(|(_, f)| f.doc).unwrap_or_default();
        Some(json!({"name": name, "about": tpl::about(&doc), "latest": latest, "copies": copies_json(&copies(&store, &name))}))
    }).collect::<Vec<_>>()))
}

/// One template: its TEMPLATE.md, its versions with their notes, and its copies.
pub(super) async fn show(State(app): State<Shared>, Path(name): Path<String>) -> Result<Json<Value>, ApiError> {
    let store = app.store.lock().expect("store lock");
    let home = store.home().to_path_buf();
    let versions = tpl::versions(&home, &name)?;
    let latest = versions.last().map_or(0, |v| v.version);
    let (_, files) = tpl::read(&home, &name, Some(latest))?;
    Ok(Json(json!({"name": name, "about": tpl::about(&files.doc), "doc": files.doc, "latest": latest, "versions": versions, "copies": copies_json(&copies(&store, &name)), "setup": setup_json(&files)})))
}

/// One version's files, assets and setup files in base64: what `jelly template T --out` writes.
pub(super) async fn version(State(app): State<Shared>, Path((name, n)): Path<(String, u64)>) -> Result<Json<Value>, ApiError> {
    let (n, files) = tpl::read(&home(&app), &name, Some(n))?;
    Ok(Json(json!({"name": name, "version": n, "view": files.view, "verbs": files.verbs, "state": files.state, "doc": files.doc,
        "assets": b64(&files.assets), "setup": files.setup, "setup_files": b64(&files.setup_files)})))
}

#[derive(Deserialize)]
pub(super) struct SaveReq {
    view: String,
    verbs: String,
    #[serde(default)]
    state: Value,
    #[serde(default)]
    doc: String,
    /// File name to its bytes in base64.
    #[serde(default)]
    assets: BTreeMap<String, String>,
    /// SETUP.md, optional.
    #[serde(default)]
    setup: String,
    /// The files in `setup/`, file name to its bytes in base64.
    #[serde(default)]
    setup_files: BTreeMap<String, String>,
    #[serde(default)]
    note: String,
    by: Option<String>,
}

/// Saves a new version of the template. No copy changes: each moves when
/// someone upgrades it.
pub(super) async fn save(State(app): State<Shared>, Path(name): Path<String>, Json(r): Json<SaveReq>) -> Result<Json<Value>, ApiError> {
    let by = by(r.by)?;
    let state = if r.state.is_null() { json!({}) } else { r.state };
    let files = Files { view: r.view, verbs: r.verbs, state, doc: r.doc, assets: unb64("asset", r.assets)?, setup: r.setup, setup_files: unb64("setup file", r.setup_files)? };
    let home = home(&app);
    let _one = SAVING.lock().await;
    let n = tpl::save(&home, &name, &files, &r.note, &by)?;
    let behind: Vec<String> = copies(&app.store.lock().expect("store lock"), &name).into_iter().filter(|(_, v)| *v < n).map(|(j, _)| j).collect();
    Ok(Json(json!({"name": name, "version": n, "behind": behind})))
}

/// Removes a template, refused while a jelly is made from it.
pub(super) async fn remove(State(app): State<Shared>, Path(name): Path<String>) -> Result<Json<Value>, ApiError> {
    let _one = SAVING.lock().await;
    let (home, made) = {
        let store = app.store.lock().expect("store lock");
        (store.home().to_path_buf(), copies(&store, &name))
    };
    if !made.is_empty() {
        let names: Vec<&str> = made.iter().map(|(j, _)| j.as_str()).collect();
        return Err(Error::Invalid(format!("{} still made from template {name}: {}. Remove them, or unlink one by shaping it", if names.len() == 1 { "a jelly is" } else { "jellies are" }, names.join(", "))).into());
    }
    let store = app.store.lock().expect("store lock");
    for project in store.projects().keys() {
        let prefs = studio::load(&store, project)?;
        if prefs.default.as_ref() == Some(&name) || prefs.pinned.contains(&name) {
            return Err(Error::Invalid(format!("unpin or clear {name} in project {project} first")).into());
        }
    }
    tpl::remove(&home, &name)?;
    Ok(Json(json!({"name": name, "removed": true})))
}

/// The copies an upgrade names: a list of jelly ids, or "all".
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Copies {
    Named(Vec<String>),
    All(String),
}

#[derive(Deserialize)]
pub(super) struct UpgradeReq {
    copies: Copies,
    /// The version to move to; the newest without it. An older one rolls back.
    to: Option<u64>,
    by: Option<String>,
}

/// Moves copies of the template to version `to`. Each copy is reshaped on its
/// own; one that fails does not stop the others, and says why.
pub(super) async fn upgrade(State(app): State<Shared>, Path(name): Path<String>, Json(r): Json<UpgradeReq>) -> Result<Json<Value>, ApiError> {
    let by = by(r.by)?;
    let (n, files) = tpl::read(&home(&app), &name, r.to)?;
    let made = copies(&app.store.lock().expect("store lock"), &name);
    let wanted: Vec<String> = match r.copies {
        Copies::All(all) if all == "all" => made.iter().map(|(j, _)| j.clone()).collect(),
        Copies::All(other) => return Err(Error::Invalid(format!("copies is a list of jellies or \"all\", not {other:?}")).into()),
        Copies::Named(names) if names.is_empty() => return Err(Error::Invalid("name the copies to upgrade, or \"all\"".into()).into()),
        Copies::Named(names) => names,
    };
    let mut out = Vec::new();
    for jelly in wanted {
        let Some(from) = made.iter().find(|(j, _)| *j == jelly).map(|(_, v)| *v) else {
            out.push(json!({"jelly": jelly, "error": format!("{jelly} is not made from template {name}; `jelly make {} --replace --template {name}` links it", jelly)}));
            continue;
        };
        if from == n {
            out.push(json!({"jelly": jelly, "from": from, "to": n, "unchanged": true}));
            continue;
        }
        match reshape(&app, &jelly, &name, n, &files, None, &by).await {
            Ok(ev) => out.push(json!({"jelly": jelly, "from": from, "to": n, "version": ev.version})),
            Err(e) => out.push(json!({"jelly": jelly, "from": from, "error": e.message()})),
        }
    }
    Ok(Json(json!({"name": name, "version": n, "copies": out})))
}

/// One copy to version `n`: the shape, the template's assets, then the link.
/// Through `apply`, so a shared copy changes on its relay.
async fn reshape(app: &Shared, jelly: &str, name: &str, n: u64, files: &Files, about: Option<String>, by: &str) -> Result<Event, ApiError> {
    let Json(ev) = apply(app, jelly, Change { by: by.into(), op: Op::Shape { view: Some(files.view.clone()), verbs: Some(files.verbs.clone()), about } }).await?;
    add_assets(app, jelly, files, by).await?;
    let _ = app.change(|s| s.set_template(jelly, Some(TemplateRef { name: name.into(), version: n }), by))?;
    Ok(ev)
}

/// The template's own assets into the jelly's folder, same names replaced; the
/// jelly's other assets (its data) stay.
pub(super) async fn add_assets(app: &Shared, jelly: &str, files: &Files, by: &str) -> Result<(), ApiError> {
    for (file, bytes) in &files.assets {
        let _ = add_asset(app, jelly, file, bytes.clone(), by).await?;
    }
    Ok(())
}

/// `make --template`: the version's view and verbs, the given state, else the
/// version's example; its assets; and the link. With `--replace`, a jelly that
/// is there already is linked in place: it is shaped as an upgrade shapes a
/// copy, so it keeps its state (unless `--state` replaces it), its about, its
/// history and, while it is shared, its relay.
pub(super) async fn make(app: &Shared, r: CreateReq, pick: TemplatePick) -> Result<Json<Event>, ApiError> {
    let by = by(r.by)?;
    let id = crate::store::full_name(&r.name, &r.project);
    let (n, files, exists) = {
        let store = app.store.lock().expect("store lock");
        let (n, files) = tpl::read(store.home(), &pick.name, pick.version)?;
        (n, files, store.get(&id).is_ok())
    };
    if r.replace && exists {
        if !r.state.is_null() {
            let _ = apply(app, &id, Change { by: by.clone(), op: Op::Set { pointer: String::new(), value: r.state, remove: false } }).await?;
        }
        let about = Some(r.about).filter(|a| !a.trim().is_empty());
        return reshape(app, &id, &pick.name, n, &files, about, &by).await.map(Json);
    }
    let state = if r.state.is_null() { files.state.clone() } else { r.state };
    let about = if r.about.trim().is_empty() { tpl::about(&files.doc) } else { r.about };
    let made = app.change(|s| s.make(&r.name, files.view.clone(), files.verbs.clone(), state, &by, r.replace, &about, &r.project))?;
    add_assets(app, &made.jelly, &files, &by).await?;
    let _ = app.change(|s| s.set_template(&made.jelly, Some(TemplateRef { name: pick.name.clone(), version: n }), &by))?;
    Ok(made)
}

/// Which template, and which version of it (the newest without one).
#[derive(Deserialize)]
pub(super) struct TemplatePick {
    pub name: String,
    pub version: Option<u64>,
}
