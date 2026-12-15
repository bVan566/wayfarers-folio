//! What the player writes: designations, plans and roleplay notes. Stored in
//! `personal/<id>.json`, apart from anything synchronization touches.

use super::store::write_atomic;
use engine::log;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Goal {
    pub kind: String,
    pub text: String,
    pub done: bool,
    /// Set when the goal follows a quest.
    pub quest: Option<i64>,
    pub created: i64,
}

/// `designation`, `status`, `server` and `ruleset` are the player's labels. The
/// game files do not say which server a character is on. Gold and goods may only
/// ever be added up between characters that share server, ruleset and faction.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Personal {
    pub designation: String,
    pub status: String,
    pub server: String,
    pub ruleset: String,
    pub goals: Vec<Goal>,
    pub session_notes: String,
    /// Journal texts by topic key; see [`TOPICS`].
    pub journal: BTreeMap<String, String>,
    /// Fields written by a newer version survive being saved by this one.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

pub const DESIGNATIONS: [&str; 3] = ["Main", "Secondary", "Alternate"];
pub const STATUSES: [&str; 3] = ["Active", "Parked", "Retired"];
pub const RULESETS: [&str; 5] = ["Normal", "PvP", "RP", "RP-PvP", "Hardcore"];
pub const GOAL_KINDS: [&str; 6] = ["Plan", "Quest", "Equipment", "Profession", "Dungeon", "PvP"];
/// Key, title and prompt of each journal topic.
pub const TOPICS: [(&str, &str, &str); 6] = [
    ("biography", "Biography", "Where they come from, and what made them who they are."),
    ("relationships", "Relationships", "Family, friends, rivals and debts."),
    ("goals", "Personal goals", "What they want, whether or not they would admit it."),
    ("story", "Story developments", "What has happened lately, and what it changed."),
    ("canon", "RP canon", "Facts you have settled on and should not contradict."),
    ("notes", "Player notes", "Out-of-character reminders."),
];

pub struct Notebook {
    dir: PathBuf,
    open: RefCell<HashMap<String, Personal>>,
    unsaved: RefCell<HashSet<String>>,
}

impl Notebook {
    pub fn new(data_dir: &Path) -> Self {
        Self { dir: data_dir.join("personal"), open: RefCell::default(), unsaved: RefCell::default() }
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    pub fn get(&self, id: &str) -> Personal {
        self.open.borrow_mut().entry(id.to_owned()).or_insert_with(|| load(&self.path(id))).clone()
    }

    /// Changes take effect at once and reach the disk with [`Self::save`].
    pub fn edit(&self, id: &str, f: impl FnOnce(&mut Personal)) {
        let before = self.get(id);
        let mut p = before.clone();
        f(&mut p);
        if p != before {
            self.open.borrow_mut().insert(id.to_owned(), p);
            self.unsaved.borrow_mut().insert(id.to_owned());
        }
    }

    /// Writes unsaved changes. Returns false if something could not be saved;
    /// it stays unsaved and is tried again next time.
    pub fn save(&self) -> bool {
        let ids: Vec<String> = self.unsaved.borrow().iter().cloned().collect();
        for id in ids {
            let json = serde_json::to_vec_pretty(&self.get(&id)).unwrap_or_default();
            let done = std::fs::create_dir_all(&self.dir).and_then(|_| write_atomic(&self.path(&id), &json));
            match done {
                Ok(()) => drop(self.unsaved.borrow_mut().remove(&id)),
                Err(e) => log!("folio: notes not saved: {e}"),
            }
        }
        self.unsaved.borrow().is_empty()
    }
}

fn load(path: &Path) -> Personal {
    let read = match std::fs::read(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Personal::default(),
        other => other,
    };
    read.and_then(|b| Ok(serde_json::from_slice(&b)?)).unwrap_or_else(|e| {
        // Never write over something the player may want to rescue.
        let kept = path.with_extension(format!("damaged-{}", super::sync::now()));
        log!("folio: {} not readable ({e}); kept as {}", path.display(), kept.display());
        let _ = std::fs::rename(path, kept);
        Personal::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_round_trip_and_damage_is_kept() {
        let dir = std::env::temp_dir().join(format!("bvan-ledger-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("personal")).unwrap();
        std::fs::write(dir.join("personal/a.json"), r#"{"server":"X","later":{"k":1}}"#).unwrap();
        let n = Notebook::new(&dir);
        n.edit("a", |p| drop(p.journal.insert("story".into(), "Once\n\"…\"".into())));
        assert!(n.save());
        let again = Notebook::new(&dir).get("a");
        assert_eq!((again.server.as_str(), again.journal["story"].as_str()), ("X", "Once\n\"…\""));
        assert_eq!(again.other["later"]["k"], 1, "unknown fields survive");

        std::fs::write(dir.join("personal/a.json"), "{ half").unwrap();
        assert_eq!(Notebook::new(&dir).get("a"), Personal::default());
        let kept = std::fs::read_dir(dir.join("personal")).unwrap().flatten();
        assert!(kept.into_iter().any(|e| std::fs::read_to_string(e.path()).unwrap() == "{ half"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
