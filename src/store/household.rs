//! Household attribution is independent of the agent that receives --mine.
use super::*;

tokio::task_local! {
    pub static MEMBER: String;
}

#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Household {
    pub creator: Option<String>,
    /// None for legacy jellies; "household" means everyone.
    pub owner: Option<String>,
    pub editor: Option<String>,
    #[serde(default)]
    pub ownership_seq: u64,
}

impl Household {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
}

impl Store {
    pub fn members(&self) -> &[String] {
        self.jellies.get(PAGE).map_or(&[], |e| &e.jelly.members)
    }

    pub(super) fn member(&self, by: &str) -> Option<String> {
        if by == FEED || self.members().is_empty() {
            return None;
        }
        let profile = MEMBER.try_with(Clone::clone).unwrap_or_default();
        let name = if profile.is_empty() { viewer(by)? } else { &profile };
        self.members().iter().find(|m| *m == name).cloned()
    }

    pub fn register(&mut self, member: &str, by: &str) -> Result<Event, Error> {
        if member.is_empty()
            || member.trim() != member
            || member.chars().count() > 40
            || member.chars().any(char::is_control)
            || ["household", "unassigned", "mine", "all"].contains(&member.to_lowercase().as_str())
        {
            return Err(Error::Invalid("choose a personal name of 1–40 characters".into()));
        }
        let previous = self.jellies.get(PAGE).cloned();
        let members = &mut self.entry(PAGE)?.jelly.members;
        if members.iter().any(|m| m.to_lowercase() == member.to_lowercase()) {
            return Err(Error::Invalid("that profile already exists".into()));
        }
        members.push(member.into());
        self.record(
            PAGE,
            EventKind::Identity,
            by,
            None,
            Some(serde_json::json!({"name":member})),
            vec![],
            previous,
        )
    }

    pub fn owner(&mut self, name: &str, owner: String, by: &str, expected: u64) -> Result<Event, Error> {
        if name == PAGE || self.members().is_empty() || (owner != "household" && !self.members().contains(&owner)) {
            return Err(Error::Invalid(
                "select an existing household profile or household".into(),
            ));
        }
        let previous = self.jellies.get(name).cloned();
        let seq = self.seq + 1;
        let h = &mut self.entry(name)?.jelly.household;
        if h.ownership_seq != expected {
            return Err(Error::Invalid("ownership changed, review it again".into()));
        }
        let from = h.owner.replace(owner.clone());
        h.ownership_seq = seq;
        self.record(
            name,
            EventKind::Owner,
            by,
            None,
            Some(serde_json::json!({"from":from,"to":owner})),
            vec![],
            previous,
        )
    }

    pub fn duplicate(&mut self, name: &str, to: &str, by: &str) -> Result<Event, Error> {
        valid_name(to)?;
        if name == PAGE || to == PAGE {
            return Err(Error::Invalid("the jelly page is internal".into()));
        }
        if self.jellies.contains_key(to) {
            return Err(Error::Exists(to.into()));
        }
        let src = self.get(name)?.clone();
        let files = self.try_assets(name).map_err(|e| Error::Invalid(e.to_string()))?;
        let dest = self.asset_dir(to);
        if dest.exists() {
            return Err(Error::Invalid("destination already has assets".into()));
        }
        // Stage assets before making the jelly visible. Never overwrite another folder.
        if !files.is_empty() {
            fs::create_dir_all(dest.parent().unwrap())
                .and_then(|_| fs::create_dir(&dest))
                .map_err(|e| Error::Invalid(e.to_string()))?;
        }
        let mut copied = Vec::new();
        let result = (|| {
            for file in files {
                valid_file(&file)?;
                let path = dest.join(&file);
                copied.push(path.clone());
                fs::copy(self.asset_dir(name).join(file), path).map_err(|e| Error::Invalid(e.to_string()))?;
            }
            self.make(to, src.view, src.verbs, src.state, by, false, &src.about, "")
        })();
        if result.is_err() && !copied.is_empty() {
            for file in copied {
                let _ = fs::remove_file(file);
            }
            let _ = fs::remove_dir(dest);
        }
        result
    }
}
