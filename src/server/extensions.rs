//! Public, data-only extension routes. Installation and service management stay local.
use super::*;
use crate::extensions as registry;
use std::{
    fs,
    path::{Path as FsPath, PathBuf},
};

pub(super) fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/extensions", get(list))
        .route("/api/extensions/{id}/enabled", axum::routing::put(toggle))
        .route("/api/extensions/{id}/files/{*file}", get(file))
        .route("/api/extensions/{id}/skills", get(skills))
        .route("/api/extensions/{id}/storage", get(load).put(save))
}

pub(super) fn home(app: &Shared) -> PathBuf {
    app.store.lock().expect("store lock").home().to_owned()
}

async fn list(State(app): State<Shared>) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(
        registry::list(&home(&app)).map_err(Error::Invalid)?
    )))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Toggle {
    enabled: bool,
}

// Only change the activation of an already trusted package. A request can
// never supply files, a version, a service command, or an installation path.
async fn toggle(
    State(app): State<Shared>,
    Path(id): Path<String>,
    Json(data): Json<Toggle>,
) -> Result<Json<Value>, ApiError> {
    let home = home(&app);
    let action = if data.enabled { "enable" } else { "disable" };
    tokio::task::spawn_blocking(move || registry::manage(&home, action, &id, None))
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?
        .map_err(Error::Invalid)?;
    Ok(Json(json!({"enabled":data.enabled})))
}

fn active(home: &FsPath, id: &str) -> Result<(Value, PathBuf), Error> {
    let item = registry::list(home)
        .map_err(Error::Invalid)?
        .into_iter()
        .find(|m| m["name"] == id && m["enabled"] == true)
        .ok_or_else(|| Error::Invalid("extension not enabled".into()))?;
    let root = registry::dir(home, id).map_err(Error::Invalid)?;
    Ok((item, root))
}

fn path(root: &FsPath, relative: &str) -> Result<PathBuf, Error> {
    let invalid = || Error::Invalid("invalid extension file".into());
    if relative
        .split('/')
        .any(|s| matches!(s, "" | "." | "..") || s.contains(['\\', ':']))
    {
        return Err(invalid());
    }
    let root = root.canonicalize().map_err(|_| invalid())?;
    let p = root.join(relative).canonicalize().map_err(|_| invalid())?;
    if !p.starts_with(root) || !p.is_file() {
        return Err(invalid());
    }
    Ok(p)
}

async fn file(
    State(app): State<Shared>,
    Path((id, file)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    let (_, root) = active(&home(&app), &id)?;
    let pieces: Vec<_> = file.split('/').collect();
    if !matches!(
        pieces.as_slice(),
        ["ui" | "assets", ..] | ["icon.svg"] | ["recipes", _, "thumbnail.svg"]
    ) {
        return Err(Error::Invalid("not a public extension file".into()).into());
    }
    let bytes = fs::read(path(&root, &file)?).map_err(|e| Error::Invalid(e.to_string()))?;
    // The only channel out of a page is its host bridge. Use self-contained HTML bundles.
    let csp="sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; media-src blob:; font-src data:; base-uri 'none'; form-action 'none'";
    let headers = [
        (header::CONTENT_SECURITY_POLICY, csp),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    if file.ends_with(".html") {
        let html = String::from_utf8(bytes).map_err(|e| Error::Invalid(e.to_string()))?;
        let sdk = include_str!("../../assets/extension-sdk.js");
        Ok((
            headers,
            Html(inject_head(&html, &format!("<script>{sdk}</script>"))),
        )
            .into_response())
    } else {
        Ok((
            headers,
            [(header::CONTENT_TYPE, content_type(&file))],
            bytes,
        )
            .into_response())
    }
}

async fn skills(
    State(app): State<Shared>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let (item, root) = active(&home(&app), &id)?;
    let mut result = Vec::new();
    for skill in item["contributes"]["skills"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let rel = skill["path"].as_str().unwrap_or_default();
        if !rel.starts_with("skills/") || !rel.ends_with("/SKILL.md") {
            return Err(Error::Invalid("bad skill path".into()).into());
        }
        let doc =
            fs::read_to_string(path(&root, rel)?).map_err(|e| Error::Invalid(e.to_string()))?;
        result.push(json!({"id":skill["id"],"content":doc,"version":item["version"]}));
    }
    Ok(Json(json!(result)))
}

fn storage(app: &Shared, id: &str) -> Result<PathBuf, Error> {
    let home = home(app);
    let (m, _) = active(&home, id)?;
    if !m["permissions"]
        .as_array()
        .is_some_and(|p| p.iter().any(|v| v == "extension.storage"))
    {
        return Err(Error::Invalid("extension.storage not granted".into()));
    }
    Ok(home.join("extension-data").join(id).join("settings.json"))
}

async fn load(State(app): State<Shared>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    let file = storage(&app, &id)?;
    if !file.exists() {
        return Ok(Json(json!({})));
    }
    let data = fs::read(file).map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(Json(
        serde_json::from_slice(&data).map_err(|e| Error::Invalid(e.to_string()))?,
    ))
}

async fn save(
    State(app): State<Shared>,
    Path(id): Path<String>,
    Json(data): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let file = storage(&app, &id)?;
    let bytes = data.to_string();
    if !data.is_object() || bytes.len() > 65536 {
        return Err(Error::Invalid("expected a settings object up to 64 KiB".into()).into());
    }
    fs::create_dir_all(file.parent().unwrap())
        .and_then(|_| crate::store::write_atomic(&file, bytes.as_bytes()))
        .map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(Json(data))
}

pub(super) fn recipes(home: &FsPath) -> Vec<Value> {
    let mut items = Vec::new();
    for m in registry::list(home)
        .unwrap_or_default()
        .into_iter()
        .filter(|v| v["enabled"] == true)
    {
        let Some(id) = m["name"].as_str() else {
            continue;
        };
        let Ok(dir) = registry::dir(home, id) else {
            continue;
        };
        for name in m["contributes"]["recipes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if crate::recipes::get(name).is_ok() {
                continue;
            }
            let folder = dir.join("recipes").join(name);
            let doc = fs::read_to_string(folder.join("RECIPE.md")).unwrap_or_default();
            let title = doc
                .lines()
                .next()
                .and_then(|s| s.strip_prefix("# "))
                .unwrap_or(name);
            let thumbnail = folder
                .join("thumbnail.svg")
                .is_file()
                .then(|| format!("/api/extensions/{id}/files/recipes/{name}/thumbnail.svg"));
            items.push(json!({"name":name,"title":title,"extension":id,"category":m["category"].as_str().unwrap_or("Extensions"),"thumbnail":thumbnail,"guide":doc,"about":doc.lines().skip(1).find(|s| !s.trim().is_empty()).unwrap_or_default()}));
        }
    }
    items
}

pub(super) fn recipe(home: &FsPath, name: &str) -> Result<crate::template::Files, Error> {
    let item = recipes(home)
        .into_iter()
        .find(|r| r["name"] == name)
        .ok_or_else(|| Error::Invalid(crate::recipes::get(name).err().unwrap_or_default()))?;
    let root = registry::dir(home, item["extension"].as_str().unwrap()).map_err(Error::Invalid)?;
    crate::template::read_dir(&root.join("recipes").join(name)).map_err(Error::Invalid)
}
