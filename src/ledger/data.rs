//! What the addon recorded, and how to read it.
//!
//! A record keeps the whole addon table, converted but otherwise untouched, so
//! nothing is lost to a view that does not use it yet. Readers go through
//! [`Table`], where a missing value is `None`: unknown, never zero.

use super::discovery::Origin;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Lenient access to addon tables.
pub trait Table {
    fn at(&self, key: &str) -> Option<&Value>;
    /// Entries of a list, also when gaps made it an object with number keys.
    fn entries(&self) -> Vec<&Value>;

    fn text(&self, key: &str) -> Option<&str> {
        self.at(key)?.as_str().filter(|s| !s.is_empty())
    }
    fn num(&self, key: &str) -> Option<f64> {
        self.at(key)?.as_f64()
    }
    fn int(&self, key: &str) -> Option<i64> {
        self.num(key).map(|n| n as i64)
    }
    fn flag(&self, key: &str) -> Option<bool> {
        self.at(key)?.as_bool()
    }
    fn list(&self, key: &str) -> Vec<&Value> {
        self.at(key).map(Table::entries).unwrap_or_default()
    }
}

impl Table for Value {
    fn at(&self, key: &str) -> Option<&Value> {
        self.get(key).filter(|v| !v.is_null())
    }
    fn entries(&self) -> Vec<&Value> {
        match self {
            Value::Array(a) => a.iter().collect(),
            Value::Object(o) => {
                let mut v: Vec<_> = o.iter().filter_map(|(k, v)| Some((k.parse::<i64>().ok()?, v))).collect();
                v.sort_by_key(|(k, _)| *k);
                v.into_iter().map(|(_, v)| v).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// The last valid import of one character.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub origin: Origin,
    /// When the addon took the snapshot (Unix time).
    pub captured: i64,
    /// When it was imported.
    pub imported: i64,
    /// Titles seen in the quest log, because completed quests are stored as
    /// numbers only.
    #[serde(default)]
    pub quest_titles: BTreeMap<String, String>,
    pub data: Value,
}

impl Record {
    pub fn id(&self) -> String {
        self.origin.id()
    }
    pub fn character(&self) -> &Value {
        &self.data["character"]
    }
    pub fn full_name(&self) -> String {
        let c = self.character();
        [c.text("name"), c.text("surname")].into_iter().flatten().collect::<Vec<_>>().join(" ")
    }
}

/// Accepts the character table if it holds a usable snapshot.
pub fn validate(mut file: Map<String, Value>) -> Result<(i64, Value), String> {
    let data = file.remove("WoWToolsForever_Char").ok_or("no character data in the file")?;
    data.at("character").and_then(|c| c.text("name")).ok_or("the character has no name")?;
    let captured = data.int("updated").filter(|t| *t > 0).ok_or("the snapshot has no timestamp")?;
    Ok((captured, data))
}

/// Whether two snapshots differ in anything but when they were taken.
pub fn same_content(a: &Value, b: &Value) -> bool {
    fn strip(v: &Value) -> Value {
        match v {
            Value::Object(o) => Value::Object(
                o.iter()
                    .filter(|(k, _)| !matches!(k.as_str(), "updated" | "statsUpdated"))
                    .map(|(k, v)| (k.clone(), strip(v)))
                    .collect(),
            ),
            v => v.clone(),
        }
    }
    strip(a) == strip(b)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Worn {
    pub slot: i64,
    pub id: i64,
    pub name: String,
    pub quality: i64,
    pub ilvl: i64,
}

/// One line of a character's history: what is worth comparing over time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    pub captured: i64,
    pub level: Option<i64>,
    pub xp: Option<i64>,
    pub money: Option<i64>,
    pub zone: Option<String>,
    pub quests_completed: Option<i64>,
    pub talents_spent: Option<i64>,
    pub equipment: Option<Vec<Worn>>,
    pub professions: BTreeMap<String, i64>,
    pub reputation: BTreeMap<String, i64>,
}

impl Moment {
    pub fn of(captured: i64, data: &Value) -> Self {
        let c = &data["character"];
        let worn = |i: &&Value| {
            Some(Worn {
                slot: i.int("slot")?,
                id: i.int("id")?,
                name: i.text("name")?.into(),
                quality: i.int("quality").unwrap_or(1),
                ilvl: i.int("ilvl").unwrap_or(0),
            })
        };
        let figures = |rows: Vec<&Value>, key| {
            rows.iter().filter_map(|r| Some((r.text("name")?.to_owned(), r.int(key)?))).collect()
        };
        Self {
            captured,
            level: c.int("level"),
            xp: c.int("xp"),
            money: c.int("money"),
            zone: c.text("zone").map(Into::into),
            quests_completed: data.at("completedQuests").map(|q| q.entries().len() as i64),
            talents_spent: data.at("talents").map(|t| t.list("class").iter().filter_map(|t| t.int("spent")).sum()),
            equipment: data.at("equipment").map(|e| e.entries().iter().filter_map(worn).collect()),
            professions: figures(data.at("skills").map(|s| s.list("professions")).unwrap_or_default(), "rank"),
            reputation: figures(data.list("reputation"), "value"),
        }
    }

    pub fn same_state(&self, other: &Self) -> bool {
        Self { captured: 0, ..self.clone() } == Self { captured: 0, ..other.clone() }
    }
}
