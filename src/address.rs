//! Which daemon this CLI talks to. `--url` wins, then `JELLY_URL`, then the
//! address saved with `jelly use` in `<home>/use.json`, then the daemon on this
//! machine. The saved address reaches every shell and agent on the machine, so
//! one that misses `JELLY_URL` still finds the daemon instead of starting an
//! empty one here.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Where the address in use came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Flag,
    Env,
    Saved,
    Default,
}

impl From {
    pub fn describe(self) -> &'static str {
        match self {
            From::Flag => "from --url",
            From::Env => "from JELLY_URL",
            From::Saved => "saved with `jelly use`",
            From::Default => "this machine",
        }
    }
}

/// The address in use and where it came from, for error messages that have
/// no `Cli` at hand.
pub static IN_USE: OnceLock<(String, From)> = OnceLock::new();

fn file(home: &Path) -> PathBuf {
    home.join("use.json")
}

/// The address saved in this home.
pub fn read(home: &Path) -> Result<Option<String>, String> {
    let path = file(home);
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map(Some).map_err(|e| format!("{}: {e}; `jelly use \"\"` removes it", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Saves `address` (already checked to answer), or removes the saved one
/// when it is empty. Returns what is saved.
pub fn set(home: &Path, address: &str) -> Result<Option<String>, String> {
    let path = file(home);
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    if address.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(fail(e)),
            _ => Ok(None),
        };
    }
    std::fs::create_dir_all(home).map_err(|e| format!("{}: {e}", home.display()))?;
    std::fs::write(&path, serde_json::to_string(address).expect("serializes") + "\n").map_err(fail)?;
    Ok(Some(address.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_address_reads_back_and_an_empty_one_removes_it() {
        let home = tempfile::tempdir().unwrap();
        let inner = home.path().join("new");
        assert_eq!(read(&inner).unwrap(), None);
        assert_eq!(set(&inner, "https://mini.example.ts.net").unwrap().as_deref(), Some("https://mini.example.ts.net"));
        assert_eq!(read(&inner).unwrap().as_deref(), Some("https://mini.example.ts.net"));
        assert_eq!(set(&inner, "").unwrap(), None);
        assert_eq!(read(&inner).unwrap(), None);
        assert_eq!(set(&inner, "").unwrap(), None, "removing twice is fine");
    }
}
