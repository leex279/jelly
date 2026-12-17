use super::*;
use std::collections::BTreeMap;
use std::fs;

pub fn recipes(url: &str) -> Vec<Value> {
    ureq::get(&format!("{url}/api/recipes"))
        .timeout(std::time::Duration::from_secs(2))
        .call()
        .ok()
        .and_then(|r| r.into_json::<Vec<Value>>().ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r["extension"].is_string())
        .collect()
}

#[derive(clap::Subcommand)]
pub enum Action {
    /// Show packages on the selected daemon.
    List,
    /// Inspect one installed manifest and available versions.
    Info { id: String },
    /// Inspect the registry and check installed worker health.
    Doctor,
    /// Validate a local package before installation.
    Check { path: PathBuf },
    /// Create a starter package in a new directory.
    Init { name: String },
    /// Start a temporary, isolated daemon with this package.
    Dev { path: PathBuf },
    /// Trust a local package on this host. Review it before passing --yes.
    Install {
        path: PathBuf,
        #[arg(long)]
        yes: bool,
    },
    /// Enable an installed package on this host.
    Enable { id: String },
    /// Hide contributions on this host and block worker calls.
    Disable { id: String },
    /// Remove local package copies. Remove its systemd service first.
    Remove { id: String },
    /// Reactivate a previously installed version on this host.
    Rollback { id: String, version: String },
    /// Manage the systemd worker on this host (install, restart, status, logs, remove).
    Service { action: String, id: String },
    /// Preview workstation skill changes. Use --yes to apply them.
    SyncSkills {
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Start a declared job on the selected daemon.
    Run {
        id: String,
        job: String,
        #[arg(long)]
        jelly: String,
    },
    /// Show runs or inspect a job ID. Use --wait for its result.
    Jobs {
        id: String,
        job_id: Option<String>,
        #[arg(long)]
        wait: bool,
    },
}

fn checked(id: &str) -> Result<&str, String> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
    {
        return Err(format!("invalid extension identifier {id:?}"));
    }
    Ok(id)
}

fn init(name: &str) -> Result<(), String> {
    let dir = Path::new(checked(name)?);
    fs::create_dir(dir).map_err(|e| e.to_string())?;
    macro_rules! copy { ($($f:literal),*) => { $(
        let dest=dir.join($f);
        fs::create_dir_all(dest.parent().unwrap()).map_err(|e|e.to_string())?;
        fs::write(dest,include_str!(concat!("../examples/hello-jelly/",$f)).replace("hello-jelly",name)).map_err(|e|e.to_string())?;
    )* }; }
    copy!(
        "jelly-item.json",
        "ui/main.html",
        "skills/example/SKILL.md",
        "service/worker.py",
        "recipes/demo/view.html",
        "recipes/demo/state.json",
        "recipes/demo/verbs.js",
        "recipes/demo/RECIPE.md",
        "templates/demo-template/TEMPLATE.md",
        "templates/demo-template/view.html",
        "templates/demo-template/state.json",
        "templates/demo-template/verbs.js",
        "designs/demo-design/DESIGN.md"
    );
    Ok(())
}

pub fn run(action: Action, url: &str, by: &str) -> Result<(), CommandError> {
    use Action::*;
    let home = default_home()?;
    let api = format!("{url}/api/extensions");
    let result = match action {
        List => return print(get(&api)?),
        Info { id } => {
            return print(
                get(&api)?
                    .as_array()
                    .and_then(|a| a.iter().find(|m| m["name"] == id))
                    .cloned()
                    .ok_or("extension not installed")?,
            )
        }
        Doctor => {
            let mut list = get(&api)?;
            let media = std::cell::OnceCell::new();
            for item in list.as_array_mut().into_iter().flatten() {
                if item["enabled"] == true
                    && item["requires"]
                        .as_array()
                        .is_some_and(|r| r.iter().any(|v| v == "media"))
                {
                    item["media"] = media
                        .get_or_init(|| {
                            let reachable = ureq::get(&format!("{url}/files/status"))
                                .timeout(std::time::Duration::from_secs(5))
                                .call()
                                .ok()
                                .and_then(|r| r.into_json::<Value>().ok())
                                .is_some_and(|v| v["service"] == "jelly-media");
                            json!({"ok":reachable,"endpoint":format!("{url}/files/status")})
                        })
                        .clone();
                }
                if item["enabled"] == true && item["service"].is_object() {
                    let id = checked(item["name"].as_str().unwrap_or_default())?;
                    item["health"] =
                        get(&format!("{api}/{id}/health")).unwrap_or_else(|e| json!({"error":e}));
                }
            }
            return print(list);
        }
        Check { path } => return print(extensions::validate(&path)?),
        Init { name } => {
            init(&name)?;
            format!("Created {name}. Try: jelly extension dev {name}")
        }
        Dev { path } => {
            let root = std::env::temp_dir().join(format!(
                "jelly-extension-dev-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).map_err(|e| e.to_string())?;
            extensions::install(&root, &path, true)?;
            let status =
                std::process::Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
                    .args(["serve", "--port", "0", "--home"])
                    .arg(&root)
                    .env("JELLY_HOME", &root)
                    .env_remove("JELLY_URL")
                    .status()
                    .map_err(|e| e.to_string())?;
            format!(
                "Development server {status}. Isolated home: {}",
                root.display()
            )
        }
        Install { path, yes } => extensions::install(&home, &path, yes)?,
        Enable { id } => extensions::manage(&home, "enable", checked(&id)?, None)?,
        Disable { id } => extensions::manage(&home, "disable", checked(&id)?, None)?,
        Remove { id } => extensions::manage(&home, "remove", checked(&id)?, None)?,
        Rollback { id, version } => {
            extensions::manage(&home, "rollback", checked(&id)?, Some(&version))?
        }
        Service { action, id } => extension_service::manage(&home, &action, checked(&id)?)?,
        SyncSkills { yes, dry_run } => sync(&api, &home, yes, dry_run)?,
        Run { id, job, jelly } => {
            return print(send(
                "POST",
                &format!("{api}/{}/jobs", checked(&id)?),
                json!({"job":job,"jelly":jelly,"by":by}),
            )?)
        }
        Jobs { id, job_id, wait } => {
            let mut endpoint = format!("{api}/{}/jobs", checked(&id)?);
            if let Some(job) = job_id {
                endpoint.push('/');
                endpoint.push_str(checked(&job)?);
            }
            loop {
                let data = get(&endpoint)?;
                if !wait || !matches!(data["status"].as_str(), Some("running" | "queued")) {
                    return print(data);
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
    };
    output(format_args!("{result}\n"))
}

// Store the exact installed bytes, so edits are detected without relying on timestamps.
fn sync(api: &str, home: &Path, yes: bool, dry: bool) -> Result<String, String> {
    let user = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .ok_or("missing user home")?;
    let receipts = home.join("extension-skills.json");
    let mut previous: BTreeMap<String, Value> = if receipts.exists() {
        serde_json::from_slice(&fs::read(&receipts).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?
    } else {
        BTreeMap::new()
    };
    let mut desired = BTreeMap::new();
    let list = get(api)?;
    if list
        .as_array()
        .is_some_and(|items| items.iter().any(|m| m.get("error").is_some()))
    {
        return Err("Repair unavailable extension packages before synchronizing skills.".into());
    }
    for item in list
        .as_array()
        .ok_or("invalid extension registry")?
        .iter()
        .filter(|m| m["enabled"] == true)
    {
        let id = checked(item["name"].as_str().ok_or("missing extension id")?)?;
        let skills = get(&format!("{api}/{id}/skills"))?;
        for entry in skills.as_array().ok_or("invalid skill list")? {
            let skill = checked(entry["id"].as_str().ok_or("missing skill id")?)?;
            let key = format!("jelly-{id}-{skill}");
            let mut managed = entry.clone();
            managed["source"] = json!(api);
            if desired.insert(key, managed).is_some() {
                return Err("duplicate managed skill".into());
            }
        }
    }
    let mut log = Vec::new();
    for agent in [".claude", ".codex"] {
        let root = user.join(agent);
        if !root.is_dir() {
            continue;
        }
        let skills = root.join("skills");
        let keys = previous
            .keys()
            .filter_map(|k| k.strip_prefix(&format!("{agent}/")))
            .chain(desired.keys().map(String::as_str))
            .map(str::to_owned)
            .collect::<std::collections::BTreeSet<_>>();
        for key in keys {
            if !key.starts_with("jelly-")
                || !key.bytes().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_')
                })
            {
                return Err("invalid receipt".into());
            }
            let rel = format!("{agent}/{key}");
            let path = skills.join(&key).join("SKILL.md");
            let old = previous.get(&rel);
            let new = desired.get(&key);
            if old.is_some_and(|m| m["source"] != api) {
                log.push(format!("protected {rel} (different server)"));
                continue;
            }
            if path.is_symlink() || skills.join(&key).is_symlink() || skills.is_symlink() {
                return Err(format!("refusing symlink {rel}"));
            }
            let have = match fs::read_to_string(&path) {
                Ok(v) => Some(v),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.to_string()),
            };
            if have.is_some() && have.as_deref() != old.and_then(|m| m["content"].as_str()) {
                log.push(format!("protected {rel}"));
                continue;
            }
            if old == new && have.is_some() {
                continue;
            }
            log.push(format!(
                "{} {rel} {}",
                if new.is_some() { "sync" } else { "remove" },
                new.and_then(|m| m["version"].as_str()).unwrap_or_default()
            ));
            if dry || !yes {
                continue;
            }
            if let Some(m) = new {
                let content = m["content"].as_str().ok_or("invalid skill")?;
                fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
                store::write_atomic(&path, content.as_bytes()).map_err(|e| e.to_string())?;
                previous.insert(rel, m.clone());
            } else {
                if have.is_some() {
                    fs::remove_file(path).map_err(|e| e.to_string())?
                }
                previous.remove(&rel);
            }
            fs::create_dir_all(home)
                .and_then(|_| {
                    store::write_atomic(&receipts, json!(previous).to_string().as_bytes())
                })
                .map_err(|e| e.to_string())?;
        }
    }
    if !yes || dry {
        log.push(format!(
            "Preview from {api}. Review the skills, then use sync-skills --yes to apply."
        ));
    }
    Ok(log.join("\n"))
}
