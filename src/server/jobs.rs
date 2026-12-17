//! Persistent runs of installed, explicitly declared extension jobs. The HTTP
//! handler never launches a process; it speaks to a worker started by the host.
use super::{ApiError, Shared};
use axum::{
    extract::{Path, State},
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs,
    path::{Path as FsPath, PathBuf},
    sync::{LazyLock, Mutex},
};

const MAX_ACTIVE: usize = 4;
static HEALTH_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
static ACTIVE: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

pub(super) fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/extensions/{id}/health", get(health))
        .route("/api/extensions/{id}/jobs", get(list).post(start))
        .route(
            "/api/extensions/{id}/jobs/{job_id}",
            get(detail).delete(cancel),
        )
}

fn home(app: &Shared) -> PathBuf {
    app.store.lock().expect("store lock").home().to_path_buf()
}

fn directory(home: &FsPath, extension: &str) -> Result<PathBuf, String> {
    if extension.is_empty()
        || !extension
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
    {
        return Err("invalid extension name".into());
    }
    Ok(home.join("extension-jobs").join(extension))
}

fn job_path(dir: &FsPath, id: &str) -> Result<PathBuf, String> {
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("invalid job id".into());
    }
    Ok(dir.join(format!("{id}.json")))
}

fn persist(path: &FsPath, job: &Value) -> Result<(), String> {
    crate::store::write_atomic(path, &serde_json::to_vec(job).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

fn read(path: &FsPath) -> Result<Value, String> {
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn running(job: &Value) -> bool {
    job["status"] == "queued" || job["status"] == "running"
}

fn finish(job: &mut Value, status: &str, error: Option<&str>) {
    job["status"] = json!(status);
    job["error"] = json!(error);
    job["updated_ms"] = json!(super::now_ms());
}

// A daemon restart leaves interrupted runs in their durable records. Never
// replay a job automatically: a worker might already have done its side effects.
fn recover(path: &FsPath, active: &HashSet<PathBuf>) -> Result<Value, String> {
    let mut job = read(path)?;
    if running(&job) && !active.contains(path) {
        finish(
            &mut job,
            "failed",
            Some("daemon interrupted this run; start a new job to retry"),
        );
        persist(path, &job)?;
    }
    Ok(job)
}

async fn list(
    State(app): State<Shared>,
    Path(extension): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let dir = directory(&home(&app), &extension)?;
    let active = ACTIVE.lock().expect("job lock");
    let mut jobs = Vec::new();
    match fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.extension().is_some_and(|ext| ext == "json") {
                    jobs.push(recover(&path, &active)?);
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string().into()),
    }
    jobs.sort_by_key(|j| std::cmp::Reverse(j["created_ms"].as_u64().unwrap_or_default()));
    Ok(Json(json!(jobs)))
}

async fn detail(
    State(app): State<Shared>,
    Path((extension, id)): Path<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let path = job_path(&directory(&home(&app), &extension)?, &id)?;
    let active = ACTIVE.lock().expect("job lock");
    Ok(Json(recover(&path, &active)?))
}

async fn cancel(
    State(app): State<Shared>,
    Path((extension, id)): Path<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let path = job_path(&directory(&home(&app), &extension)?, &id)?;
    let active = ACTIVE.lock().expect("job lock");
    let mut job = recover(&path, &active)?;
    if running(&job) {
        finish(&mut job, "cancelled", None);
        persist(&path, &job)?;
    }
    Ok(Json(job))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    job: String,
    jelly: String,
    by: String,
}

async fn start(
    State(app): State<Shared>,
    Path(extension): Path<String>,
    Json(body): Json<Start>,
) -> Result<Json<Value>, ApiError> {
    if !cfg!(target_os = "linux") {
        return Err("extension services require Linux with systemd"
            .to_string()
            .into());
    }
    let by = super::by(Some(body.by))?;
    let home = home(&app);
    let manifest = crate::extension_service::manifest(&home, &extension)?;
    let permits = |permission: &str| {
        manifest["permissions"]
            .as_array()
            .is_some_and(|p| p.iter().any(|v| v == permission))
    };
    if !permits("jobs.run")
        || !manifest["service"]["jobs"]
            .as_array()
            .is_some_and(|jobs| jobs.iter().any(|j| j["id"] == body.job))
    {
        return Err("job is not declared or permitted by the active extension"
            .to_string()
            .into());
    }
    let state = {
        let store = app.store.lock().expect("store lock");
        let jelly = store.get(&body.jelly)?;
        if permits("jellies.read") {
            jelly.state.clone()
        } else {
            Value::Null
        }
    };
    let dir = directory(&home, &extension)?;
    let mut active = ACTIVE.lock().expect("job lock");
    if active.len() >= MAX_ACTIVE || active.iter().any(|path| path.parent() == Some(&dir)) {
        return Err(ApiError::Conflict(
            "extension job capacity is full; retry when a run finishes".into(),
        ));
    }
    let mut random = [0u8; 16];
    getrandom::fill(&mut random)
        .map_err(|e| ApiError::Internal(format!("could not issue job id: {e}")))?;
    let id: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let path = job_path(&dir, &id)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let now = super::now_ms();
    let record = json!({"id":id,"extension":extension,"job":body.job,"jelly":body.jelly,"by":by,"status":"queued","progress":0,"result":null,"error":null,"created_ms":now,"updated_ms":now});
    persist(&path, &record)?;
    active.insert(path.clone());
    let request =
        json!({"type":"run","id":id,"job":body.job,"jelly":body.jelly,"by":by,"state":state});
    tokio::task::spawn_blocking(move || {
        let result = run(&home, &extension, &path, request);
        let mut active = ACTIVE.lock().expect("job lock");
        if let Ok(mut job) = read(&path) {
            if running(&job) {
                match result {
                    Ok(result) => {
                        finish(&mut job, "succeeded", None);
                        job["progress"] = json!(100);
                        job["result"] = result;
                    }
                    Err(error) => finish(&mut job, "failed", Some(&error)),
                }
                if let Err(error) = persist(&path, &job) {
                    eprintln!("extension job {id}: {error}");
                }
            }
        }
        active.remove(&path);
    });
    Ok(Json(record))
}

async fn health(
    State(app): State<Shared>,
    Path(extension): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let home = home(&app);
    crate::extension_service::manifest(&home, &extension)?;
    let permit = HEALTH_SLOTS
        .try_acquire()
        .map_err(|_| ApiError::Conflict("health checks busy; retry shortly".into()))?;
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        exchange(&home, &extension, json!({"type":"health"}), None)
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(Json(match result {
        Ok(value) => json!({"ok":true,"status":"healthy","worker":value}),
        Err(error) => json!({"ok":false,"status":"unavailable","error":error}),
    }))
}

fn run(home: &FsPath, extension: &str, path: &FsPath, request: Value) -> Result<Value, String> {
    {
        let _active = ACTIVE.lock().expect("job lock");
        let mut job = read(path)?;
        if !running(&job) {
            return Err("job cancelled".into());
        }
        finish(&mut job, "running", None);
        persist(path, &job)?;
    }
    exchange(home, extension, request, Some(path))
}

#[cfg(not(target_os = "linux"))]
fn exchange(
    _home: &FsPath,
    _extension: &str,
    _request: Value,
    _path: Option<&FsPath>,
) -> Result<Value, String> {
    Err("extension services require Linux with systemd".into())
}

#[cfg(target_os = "linux")]
fn exchange(
    home: &FsPath,
    extension: &str,
    request: Value,
    path: Option<&FsPath>,
) -> Result<Value, String> {
    use std::time::Duration;
    crate::extension_service::ready(home, extension)?;
    let socket = crate::extension_service::socket(home, extension)?;
    let stream = tokio::runtime::Handle::current()
        .block_on(async {
            tokio::time::timeout(
                Duration::from_secs(5),
                tokio::net::UnixStream::connect(socket),
            )
            .await
        })
        .map_err(|_| "worker connection timed out")?
        .map_err(|e| format!("worker unavailable: {e}"))?;
    let stream = stream.into_std().map_err(|e| e.to_string())?;
    stream.set_nonblocking(false).map_err(|e| e.to_string())?;
    exchange_stream(stream, request, path, || {
        crate::extension_service::ready(home, extension)
    })
}

#[cfg(target_os = "linux")]
fn exchange_stream(
    mut stream: std::os::unix::net::UnixStream,
    request: Value,
    path: Option<&FsPath>,
    check: impl Fn() -> Result<(), String>,
) -> Result<Value, String> {
    use std::{
        io::{BufRead, BufReader, ErrorKind, Write},
        time::{Duration, Instant},
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(1)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    if let Some(path) = path {
        let _active = ACTIVE.lock().expect("job lock");
        if !running(&read(path)?) {
            return Err("job cancelled".into());
        }
        check()?;
    }
    let mut bytes = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
    if bytes.len() > 1024 * 1024 {
        return Err("job request exceeds 1 MiB".into());
    }
    bytes.push(b'\n');
    stream.write_all(&bytes).map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    let started = Instant::now();
    let deadline = Duration::from_secs(if path.is_some() { 600 } else { 5 });
    loop {
        if started.elapsed() > deadline {
            return Err("worker timed out".into());
        }
        if let Some(path) = path {
            let _active = ACTIVE.lock().expect("job lock");
            if !running(&read(path)?) {
                return Err("job cancelled".into());
            }
            check()?;
        }
        let buffer = match reader.fill_buf() {
            Ok([]) => return Err("worker closed without a terminal response".into()),
            Ok(buffer) => buffer,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e.to_string()),
        };
        let end = buffer.iter().position(|&b| b == b'\n');
        let len = end.map_or(buffer.len(), |i| i + 1);
        if line.len() + len > 1024 * 1024 {
            return Err("worker message exceeds 1 MiB".into());
        }
        line.extend_from_slice(&buffer[..len]);
        reader.consume(len);
        if end.is_none() {
            continue;
        }
        let message: Value = serde_json::from_slice(&line).map_err(|e| e.to_string())?;
        line.clear();
        match (path, message["type"].as_str()) {
            (None, Some("health")) if message["ok"] == true => return Ok(message),
            (Some(_), Some("result")) => return Ok(message["result"].clone()),
            (_, Some("error")) => {
                return Err(message["error"]
                    .as_str()
                    .unwrap_or("worker error")
                    .to_string())
            }
            (Some(path), Some("progress")) => {
                let progress = message["progress"]
                    .as_u64()
                    .filter(|&p| p <= 100)
                    .ok_or("invalid worker progress")?;
                let _active = ACTIVE.lock().expect("job lock");
                let mut job = read(path)?;
                if !running(&job) {
                    return Err("job cancelled".into());
                }
                job["progress"] = json!(progress);
                job["message"] = message["message"].clone();
                job["updated_ms"] = json!(super::now_ms());
                persist(path, &job)?;
            }
            _ => return Err("invalid worker response".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_paths_cannot_escape_storage() {
        assert!(directory(FsPath::new("home"), "../escape").is_err());
        assert!(job_path(FsPath::new("home"), "../escape").is_err());
    }

    #[test]
    fn interrupted_jobs_are_failed_without_replaying() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("job.json");
        persist(&path, &json!({"status":"running"})).unwrap();
        let active = HashSet::from([path.clone()]);
        assert_eq!(recover(&path, &active).unwrap()["status"], "running");
        assert_eq!(recover(&path, &HashSet::new()).unwrap()["status"], "failed");
        assert_eq!(read(&path).unwrap()["status"], "failed");
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn mocked_worker_progress_and_result() {
        use std::{
            io::{BufRead, BufReader, Write},
            os::unix::net::UnixStream,
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("job.json");
        persist(&path, &json!({"status":"running"})).unwrap();
        let (client, mut worker) = UnixStream::pair().unwrap();
        let worker_thread = std::thread::spawn(move || {
            let mut line = String::new();
            BufReader::new(&worker).read_line(&mut line).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&line).unwrap()["job"],
                "sample"
            );
            worker.write_all(b"{\"type\":\"progress\",\"progress\":42,\"message\":\"working\"}\n{\"type\":\"result\",\"result\":{\"ok\":true}}\n").unwrap();
        });
        let result = exchange_stream(
            client,
            json!({"type":"run","job":"sample"}),
            Some(&path),
            || Ok(()),
        )
        .unwrap();
        worker_thread.join().unwrap();
        assert_eq!(result, json!({"ok":true}));
        let record = read(&path).unwrap();
        assert_eq!(record["progress"], 42);
        assert_eq!(record["message"], "working");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn cancellation_closes_worker_connection() {
        use std::os::unix::net::UnixStream;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("job.json");
        persist(&path, &json!({"status":"cancelled"})).unwrap();
        let (client, _worker) = UnixStream::pair().unwrap();
        assert_eq!(
            exchange_stream(client, json!({"type":"run"}), Some(&path), || Ok(())).unwrap_err(),
            "job cancelled"
        );
        assert_eq!(read(&path).unwrap()["status"], "cancelled");
    }
}
