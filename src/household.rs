//! Courtesy checks for CLI writes. No permission grants or persistent approvals.
use super::*;
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};

thread_local! {
    static MEMBER: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn person() -> String {
    MEMBER.with(|m| m.borrow().as_ref().map_or_else(|| "person".into(), |name| format!("person:{name}")))
}

pub fn attribute(req: ureq::Request) -> ureq::Request {
    MEMBER.with(|m| match m.borrow().as_ref() {
        Some(name) => req.set("x-jelly-member", &encode(name)),
        None => req,
    })
}

fn local_profiles() -> Result<(PathBuf, std::collections::BTreeMap<String, String>), String> {
    let path = default_home()?.join("identities.json");
    let profiles = match std::fs::read(&path) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
        Err(e) => return Err(e.to_string()),
    };
    Ok((path, profiles))
}

fn profiles(url: &str) -> Result<Option<Vec<String>>, String> {
    match ureq::get(&format!("{url}/api/household")).call() {
        Err(ureq::Error::Status(404, _)) => Ok(None), // older daemon
        Err(e) => Err(describe(e)),
        Ok(r) => {
            #[derive(Deserialize)]
            struct Profiles {
                members: Vec<String>,
            }
            r.into_json::<Profiles>()
                .map(|p| Some(p.members))
                .map_err(|e| e.to_string())
        }
    }
}

pub fn identity(url: &str, name: Option<String>, by: &str, json: bool) -> Result<(), CommandError> {
    let mut members = profiles(url)?.ok_or("upgrade this daemon to the household build first")?;
    let (path, mut local) = local_profiles()?;
    if let Some(name) = name {
        let name = name.trim();
        let selected = if let Some(existing) = members.iter().find(|m| m.to_lowercase() == name.to_lowercase()) {
            existing.clone()
        } else {
            send("POST", &format!("{url}/api/household"), json!({"by":by,"name":name}))?;
            members.push(name.into());
            name.into()
        };
        local.insert(url.into(), selected);
        std::fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| store::write_atomic(&path, &serde_json::to_vec(&local).unwrap()))
            .map_err(|e| e.to_string())?;
    }
    let selected = local.get(url).filter(|s| members.contains(s));
    if json {
        return print(json!({"member":selected,"members":members,"url":url}));
    }
    output(format_args!(
        "{} on {url} · profiles: {}\n",
        selected.map_or("no profile selected", String::as_str),
        members.join(", ")
    ))
}

// The task label and returned code travel together on each approved command.
// A different profile, jelly, transfer, or destructive operation needs a new check.
pub fn check(cli: &Cli, id: impl Fn(&str) -> Result<String, String>) -> Result<u64, CommandError> {
    use Cmd::*;
    MEMBER.with(|m| m.replace(None));
    let mut targets = Vec::new();
    let mut project = None;
    let mut template = None;
    let mut action = "edit".to_string();
    let mut destructive = false;
    let mut discussion = false;
    match &cli.cmd {
        Make { name, replace, .. } => {
            if *replace {
                targets.push(id(name)?);
                action = "replace".into();
                destructive = true;
            }
        }
        Duplicate { .. } | Answer { .. } => (),
        Owner {
            set: None,
            household: false,
            ..
        } => return Ok(0),
        Owner { name, set, .. } => {
            targets.push(id(name)?);
            action = format!("transfer to {}", set.as_deref().unwrap_or("household"));
            destructive = true;
        }
        Rm { name } => {
            targets.push(id(name)?);
            action = "delete".into();
            destructive = true;
        }
        Project {
            name: Some(p),
            to: Some(_),
            ..
        } => {
            project = Some(p.as_str());
            action = "move project".into();
        }
        Template {
            name: Some(t),
            upgrade,
            all,
            ..
        } if *all || !upgrade.is_empty() => {
            if *all {
                template = Some(t.as_str());
            } else {
                for n in upgrade {
                    targets.push(id(n)?);
                }
            }
        }
        Show { name: Some(file) } if file.ends_with(".html") && Path::new(file).is_file() => {
            let stem = Path::new(file).file_stem().unwrap().to_string_lossy();
            targets.push(id(&stem)?);
        }
        Reply { .. } | Unreply { .. } => discussion = true,
        Do { name, .. }
        | Set { name, .. }
        | Shape { name, .. }
        | Undo { name }
        | Keep { name }
        | Unkeep { name }
        | Move { name, .. }
        | Asset { name, .. }
        | Dev { name, .. }
        | Ask { name, .. }
        | Unask { name, .. }
        | Note { name, .. }
        | Working { name, .. }
        | Feed { name: Some(name), .. }
        | Look { name, poster: true, .. }
        | Share { name, link: true, .. }
        | Share { name, to: Some(_), .. }
        | Share { name, pin: true, .. }
        | Unshare { name, .. } => targets.push(id(name)?),
        _ => return Ok(0),
    }
    let Some(members) = profiles(&cli.url)? else {
        return Ok(0);
    };
    if members.is_empty() {
        return Ok(0);
    }
    let (_, local) = local_profiles()?;
    let Some(member) = local.get(&cli.url).filter(|s| members.contains(s)) else {
        if discussion {
            return Ok(0);
        }
        return Err(format!(
            "Select your household profile with jelly identity NAME first ({})",
            members.join(", ")
        )
        .into());
    };
    MEMBER.with(|m| m.replace(Some(member.clone())));
    if targets.is_empty() && project.is_none() && template.is_none() {
        return Ok(0);
    }
    let list = get(&format!("{}/api/jellies", cli.url))?;
    let mut pending = Vec::new();
    let mut seq = 0;
    let task = match cli.task.as_deref() {
        Some(t) if t.trim().is_empty() => return Err("use a non-empty task label".into()),
        Some(t) => t.into(),
        None => format!("{:016x}", getrandom::u64().map_err(|e| e.to_string())?),
    };
    for j in list.as_array().ok_or("could not check household ownership")? {
        let name = j["name"].as_str().ok_or("missing jelly name")?;
        if !targets.iter().any(|n| n == name)
            && !project.is_some_and(|p| j["project"] == p)
            && !template.is_some_and(|t| j["template"]["name"] == t)
        {
            continue;
        }
        let h = &j["household"];
        seq = h["ownership_seq"].as_u64().unwrap_or(0);
        let owner = h["owner"].as_str().unwrap_or("unassigned");
        if !destructive && (owner == member || owner == "household") {
            continue;
        }
        let mut hash = DefaultHasher::new();
        (
            &cli.url,
            member,
            name,
            owner,
            seq,
            j["created_ms"].as_u64(),
            &task,
            &action,
        )
            .hash(&mut hash);
        if destructive {
            j["version"].as_u64().hash(&mut hash);
        }
        let code = format!("{:016x}", hash.finish());
        if !cli.confirm.contains(&code) {
            pending.push(json!({"jelly":name,"owner":owner,"action":action,"confirm":code}));
        }
    }
    if !pending.is_empty() {
        return Err(CommandError::Confirmation(json!({
          "error":"household_confirmation_required","member":member,"task":task,"changes":pending,
          "message":"Ask the current person before proceeding. Offer an independent duplicate, the requested action, or cancel. Only after explicit approval repeat --task TASK and --confirm CODE for each listed jelly in this task."
        })));
    }
    Ok(seq)
}
