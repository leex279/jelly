//! Local household metadata never goes to the sharing relay.
use super::*;

pub(super) async fn profiles(State(app): State<Shared>) -> Json<Value> {
    let store = app.store.lock().expect("store lock");
    Json(json!({"members":store.members()}))
}

#[derive(Deserialize)]
pub(super) struct Profile {
    name: String,
    by: Option<String>,
}

pub(super) async fn register(State(app): State<Shared>, Json(r): Json<Profile>) -> Result<Json<Event>, ApiError> {
    app.change(|s| s.register(&r.name, &by(r.by)?))
}

#[derive(Deserialize)]
pub(super) struct Transfer {
    owner: String,
    ownership_seq: u64,
    by: Option<String>,
}

pub(super) async fn owner(
    State(app): State<Shared>,
    Path(name): Path<String>,
    Json(r): Json<Transfer>,
) -> Result<Json<Event>, ApiError> {
    app.change(|s| s.owner(&name, r.owner, &by(r.by)?, r.ownership_seq))
}

pub(super) async fn duplicate(
    State(app): State<Shared>,
    Path(name): Path<String>,
    Json(r): Json<Profile>,
) -> Result<Json<Event>, ApiError> {
    app.change(|s| s.duplicate(&name, &r.name, &by(r.by)?))
}
