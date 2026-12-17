//! Trusted host management of extension workers and their private transport.
use serde_json::Value;
use std::path::Path;

pub(crate) fn manifest(home: &Path, id: &str) -> Result<Value, String> {
    crate::extensions::dir(home, id)?;
    crate::extensions::list(home)?
        .into_iter()
        .find(|m| m["name"] == id)
        .ok_or_else(|| format!("unknown extension {id}"))
}

#[cfg(not(target_os = "linux"))]
pub fn manage(_home: &Path, _action: &str, _id: &str) -> Result<String, String> {
    Err("extension services require Linux with systemd".into())
}

#[cfg(target_os = "linux")]
use std::{fs, path::PathBuf, process::Command};

#[cfg(target_os = "linux")]
fn name(home: &Path, id: &str) -> Result<String, String> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
    {
        return Err("invalid extension name".into());
    }
    use std::os::unix::ffi::OsStrExt;
    let canonical = fs::canonicalize(home).map_err(|e| e.to_string())?;
    let mut hash = 0xcbf29ce484222325u64;
    for &byte in canonical
        .as_os_str()
        .as_bytes()
        .iter()
        .chain(&[0])
        .chain(id.as_bytes())
    {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    Ok(format!("jelly-ext-{hash:016x}"))
}

#[cfg(target_os = "linux")]
pub(crate) fn socket(home: &Path, id: &str) -> Result<PathBuf, String> {
    Ok(PathBuf::from("/run")
        .join(name(home, id)?)
        .with_extension("sock"))
}

#[cfg(target_os = "linux")]
fn package(home: &Path, id: &str) -> Result<PathBuf, String> {
    Ok(PathBuf::from("/var/lib/jelly-extension-packages").join(name(home, id)?))
}

#[cfg(target_os = "linux")]
pub fn manage(home: &Path, action: &str, id: &str) -> Result<String, String> {
    let name = name(home, id)?;
    let service_unit = format!("{name}.service");
    let socket_unit = format!("{name}.socket");
    let units = Path::new("/etc/systemd/system");
    let package = package(home, id)?;
    let systemctl = |args: &[&str]| privileged("systemctl", args);
    match action {
        "install" => {
            let m = manifest(home, id)?;
            let dir = crate::extensions::dir(home, id)?
                .canonicalize()
                .map_err(|e| e.to_string())?;
            let service = &m["service"];
            let runtime = match service["runtime"].as_str() {
                Some("python3") => "/usr/bin/python3",
                Some("node") => "/usr/bin/node",
                _ => return Err("extension has no supported service runtime".into()),
            };
            let entry = dir
                .join(service["entry"].as_str().ok_or("missing service entry")?)
                .canonicalize()
                .map_err(|e| e.to_string())?;
            if !entry.starts_with(&dir) || !entry.is_file() {
                return Err("service entry must be inside extension package".into());
            }
            let uid = unsafe { libc::geteuid() };
            if uid == 0 {
                return Err("run jelly extension service install as the daemon's ordinary user; sudo is invoked for system configuration".into());
            }
            let target = package.join("code");
            let executable = target.join(entry.strip_prefix(&dir).map_err(|e| e.to_string())?);
            let sock = socket(home, id)?;
            let service_text = format!("[Unit]\nDescription=Jelly extension {id}\nRequires={socket_unit}\nAfter={socket_unit}\n[Service]\nType=simple\nDynamicUser=yes\nExecStart={runtime} {}\nWorkingDirectory={}\nEnvironment=JELLY_EXTENSION_SOCKET={}\nEnvironment=JELLY_EXTENSION_DATA=/var/lib/{name}\nStateDirectory={name}\nStateDirectoryMode=0700\nNoNewPrivileges=yes\nPrivateTmp=yes\nPrivateDevices=yes\nProtectSystem=strict\nProtectHome=yes\nInaccessiblePaths={}\nRestrictAddressFamilies=AF_UNIX\nUMask=0077\nMemoryMax=512M\nTasksMax=32\nRestart=on-failure\nRestartSec=2\nTimeoutStopSec=5\n", quote(&executable)?, target.display(), sock.display(), quote(&PathBuf::from(format!("-{}", fs::canonicalize(home).map_err(|e| e.to_string())?.display())))?);
            let socket_text = format!("[Unit]\nDescription=Private socket for Jelly extension {id}\n[Socket]\nListenStream={}\nSocketUser={uid}\nSocketMode=0600\nRemoveOnStop=yes\n[Install]\nWantedBy=sockets.target\n", sock.display());
            if units.join(&socket_unit).exists() {
                systemctl(&["stop", &socket_unit, &service_unit])?;
            }
            install_package(&dir, &target)?;
            install_file(&units.join(&service_unit), service_text.as_bytes(), "0644")?;
            install_file(&units.join(&socket_unit), socket_text.as_bytes(), "0644")?;
            install_file(
                &package.join("version.json"),
                m["version"].to_string().as_bytes(),
                "0644",
            )?;
            systemctl(&["daemon-reload"])?;
            if let Err(error) = systemctl(&["enable", "--now", &socket_unit]) {
                let diagnostics = privileged(
                    "journalctl",
                    &[
                        "--no-pager",
                        "-b",
                        "-n",
                        "25",
                        "-u",
                        &socket_unit,
                        "-u",
                        &service_unit,
                    ],
                )
                .unwrap_or_else(|e| e);
                let verify =
                    privileged("systemd-analyze", &["verify", &service_unit, &socket_unit])
                        .unwrap_or_else(|e| e);
                let _ = systemctl(&["disable", "--now", &socket_unit]);
                return Err(format!("{error}\n{diagnostics}\n{verify}"));
            }
            Ok(format!("installed {service_unit}"))
        }
        "restart" => {
            ready(home, id)?;
            systemctl(&["restart", &socket_unit, &service_unit])
        }
        "status" => systemctl(&["status", "--no-pager", &socket_unit, &service_unit]),
        "logs" => privileged(
            "journalctl",
            &["-u", &service_unit, "--no-pager", "-n", "100"],
        ),
        "remove" => {
            systemctl(&["disable", "--now", &socket_unit])?;
            systemctl(&["stop", &service_unit])?;
            for path in [
                units.join(&socket_unit),
                units.join(&service_unit),
                package.join("version.json"),
            ] {
                privileged("rm", &["-f", "--", path.to_str().ok_or("non UTF-8 path")?])?;
            }
            privileged(
                "rm",
                &["-rf", "--", package.to_str().ok_or("non UTF-8 path")?],
            )?;
            systemctl(&["daemon-reload"])
        }
        _ => Err("expected install, restart, status, logs or remove".into()),
    }
}

#[cfg(target_os = "linux")]
fn install_package(source: &Path, target: &Path) -> Result<(), String> {
    // All target names come from a validated package, under a fixed root-owned
    // directory. Clear old code after stopping the unit, preserving StateDirectory.
    let target_text = target.to_str().ok_or("non UTF-8 path")?;
    privileged("rm", &["-rf", "--", target_text])?;
    fn walk(source: &Path, target: &Path) -> Result<(), String> {
        privileged(
            "install",
            &[
                "-d",
                "-m",
                "0755",
                "--",
                target.to_str().ok_or("non UTF-8 path")?,
            ],
        )?;
        for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let destination = target.join(entry.file_name());
            let ty = entry.file_type().map_err(|e| e.to_string())?;
            if ty.is_dir() {
                walk(&entry.path(), &destination)?;
            } else if ty.is_file() {
                install_file(
                    &destination,
                    &fs::read(entry.path()).map_err(|e| e.to_string())?,
                    "0444",
                )?;
            } else {
                return Err("unsafe package entry".into());
            }
        }
        Ok(())
    }
    walk(source, target)
}

#[cfg(target_os = "linux")]
fn install_file(destination: &Path, bytes: &[u8], mode: &str) -> Result<(), String> {
    use std::{io::Write, process::Stdio};
    // Read package bytes without privilege. sudo never opens a user-owned
    // source path, even if a local process swaps it for a symlink.
    let target = destination.to_str().ok_or("non UTF-8 path")?;
    let mut child = Command::new("sudo")
        .args(["--", "tee", "--", target])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let written = child
        .stdin
        .take()
        .ok_or("could not open privileged installer stdin")?
        .write_all(bytes);
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    written.map_err(|e| e.to_string())?;
    privileged("chmod", &[mode, "--", target])?;
    Ok(())
}
#[cfg(target_os = "linux")]
fn quote(path: &Path) -> Result<String, String> {
    let s = path.to_str().ok_or("service path is not UTF-8")?;
    if s.chars()
        .any(|c| c.is_control() || c == '"' || c == '\\' || c == '%' || c == '$')
    {
        return Err("unsupported character in systemd service path".into());
    }
    Ok(format!("\"{s}\""))
}

#[cfg(target_os = "linux")]
fn privileged(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new("sudo")
        .arg("--")
        .arg(program)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if out.status.success() {
        Ok(text)
    } else {
        Err(text)
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn ready(home: &Path, id: &str) -> Result<(), String> {
    let manifest = manifest(home, id)?;
    let path = package(home, id)?.join("version.json");
    let bytes = fs::read(path)
        .map_err(|_| "worker is not installed; run the host service install command")?;
    let version: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if version != manifest["version"] {
        return Err("worker package version changed; reinstall the host service".into());
    }
    Ok(())
}
