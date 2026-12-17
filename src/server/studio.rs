//! Project-level template preferences and read-only Studio previews.
use super::*;
use crate::{recipes::RECIPES, template as tpl};
use base64::Engine as _;
use std::fs;

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Settings {
    pub default: Option<String>,
    #[serde(default)]
    pub pinned: Vec<String>,
}

pub(super) fn load(store: &Store, project: &str) -> Result<Settings, Error> {
    let path = store.project_dir(project)?.join("templates.json");
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| Error::Invalid(format!("invalid project templates: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(Error::Invalid(format!("cannot read project templates: {e}"))),
    }
}

pub(super) async fn settings(State(app): State<Shared>, Path(project): Path<String>) -> Result<Json<Settings>, ApiError> {
    Ok(Json(load(&app.store.lock().expect("store lock"), &project)?))
}

pub(super) async fn update(State(app): State<Shared>, Path(project): Path<String>, Json(mut prefs): Json<Settings>) -> Result<Json<Settings>, ApiError> {
    let _one = template::SAVING.lock().await;
    let store = app.store.lock().expect("store lock");
    let dir = store.project_dir(&project)?;
    if !store.projects().contains_key(&project) {
        return Err(Error::Invalid(format!("no project named {project}")).into());
    }
    let mut seen = std::collections::HashSet::new();
    prefs.pinned.retain(|n| seen.insert(n.clone()));
    for name in prefs.default.iter().chain(&prefs.pinned) {
        tpl::latest(store.home(), name)?;
    }
    let bytes = serde_json::to_vec(&prefs).expect("serializable preferences");
    fs::create_dir_all(&dir).and_then(|()| crate::store::write_atomic(&dir.join("templates.json"), &bytes))
        .map_err(|e| Error::Invalid(format!("cannot save project templates: {e}")))?;
    Ok(Json(prefs))
}

pub(super) async fn recipes(State(app): State<Shared>) -> Json<Value> {
    let mut items: Vec<_> = RECIPES.iter().map(|r| json!({"name":r.name, "title":r.title(), "about":r.summary()})).collect();
    items.extend(extensions::recipes(&extensions::home(&app)));
    Json(json!(items))
}

fn recipe_files(home: &std::path::Path, name: &str) -> Result<tpl::Files, Error> {
    let Ok(recipe) = crate::recipes::get(name) else {
        return extensions::recipe(home, name);
    };
    Ok(tpl::Files {
        view: recipe.text("view.html").unwrap_or_default().into(),
        verbs: recipe.text("verbs.js").unwrap_or_default().into(),
        state: serde_json::from_str(recipe.text("state.json").unwrap_or("{}")).map_err(|e| Error::Invalid(e.to_string()))?,
        assets: recipe.assets().map(|(f, bytes)| (f.into(), bytes.to_vec())).collect(),
        ..Default::default()
    })
}

#[derive(Deserialize)]
pub(super) struct Start {
    name: String,
    project: String,
    by: Option<String>,
    #[serde(default)]
    about: String,
}

pub(super) async fn make_recipe(State(app): State<Shared>, Path(recipe): Path<String>, Json(r): Json<Start>) -> Result<Json<Event>, ApiError> {
    let by = by(r.by)?;
    let files = recipe_files(&extensions::home(&app), &recipe)?;
    let made = app.change(|s| s.make(&r.name, files.view.clone(), files.verbs.clone(), files.state.clone(), &by, false, &r.about, &r.project))?;
    template::add_assets(&app, &made.jelly, &files, &by).await?;
    Ok(made)
}

pub(super) async fn css(State(app): State<Shared>, Path(name): Path<String>) -> Result<Response, ApiError> {
    let text = app.store.lock().expect("store lock").design(&name)?;
    Ok(([(header::CONTENT_TYPE, "text/css")], crate::design::stylesheet(&text)).into_response())
}

#[derive(Deserialize)]
pub(super) struct Preview {
    version: Option<u64>,
    project: Option<String>,
    design: Option<String>,
}

/// Render the example with the same read-only runtime used in an export.
/// The response is sandboxed even when its URL is opened outside Studio.
pub(super) async fn preview(State(app): State<Shared>, Path((kind, name)): Path<(String, String)>, Query(q): Query<Preview>) -> Result<Response, ApiError> {
    let (home, design) = {
        let store = app.store.lock().expect("store lock");
        let design = match q.design {
            Some(d) if d.is_empty() => None,
            Some(d) => Some(store.design(&d)?),
            None => q.project.and_then(|p| store.design_of(&p)),
        };
        (store.home().to_path_buf(), design)
    };
    let mut files = match kind.as_str() {
        "recipe" => recipe_files(&home, &name)?,
        "template" => tpl::read(&home, &name, q.version)?.1,
        _ => return Err(Error::Invalid("expected a recipe or template".into()).into()),
    };
    if let Some(md) = design.filter(|_| !files.assets.iter().any(|(f, _)| f == crate::design::ASSET)) {
        files.assets.push((crate::design::ASSET.into(), crate::design::stylesheet(&md).into_bytes()));
    }
    let assets: Vec<_> = files.assets.iter().map(|(file, bytes)| {
        (file, format!("data:{};base64,{}", content_type(file), base64::engine::general_purpose::STANDARD.encode(bytes)))
    }).collect();
    let boot = json!({"name":name, "state":files.state, "asks":[], "assets":assets, "rootMarker":"jelly-preview"})
        .to_string().replace("</", "<\\/");
    let inject = format!("<script>window.__JELLY__={boot};</script><script>{}</script>", SNAPSHOT_JS.as_str());
    Ok(([(header::CONTENT_SECURITY_POLICY, "sandbox allow-scripts; default-src 'none'; connect-src data:; script-src 'unsafe-inline'; style-src 'unsafe-inline' data:; img-src data: blob:; media-src data: blob:; font-src data:; base-uri 'none'; form-action 'none'")],
        Html(inject_head(&files.view, &inject))).into_response())
}
