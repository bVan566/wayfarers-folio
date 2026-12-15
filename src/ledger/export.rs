//! Character data as JSON files on this computer, for use with other tools. What
//! identifies the account, this computer or other players is left out.

use super::data::{Record, Table};
use super::personal::Personal;
use super::store::write_atomic;
use super::{sync, text};
use serde_json::{Map, Value, json};
use std::io;
use std::path::{Path, PathBuf};

const READING_NOTES: [&str; 4] = [
    "character.stats were recorded with character.buffs and any stance active. They are not permanent values.",
    "equipment[].stats are the items' own attributes.",
    "A missing field was not recorded. It does not mean zero.",
    "Quest objective flags are as the game stored them. completedQuests holds quest ids.",
];

pub fn character(dir: &Path, r: &Record, p: &Personal, with_personal: bool) -> io::Result<PathBuf> {
    let name: String =
        r.full_name().to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    write(dir, &name, &character_json(r, p, with_personal))
}

pub fn roster(dir: &Path, characters: &[(&Record, Personal)]) -> io::Result<PathBuf> {
    write(dir, "roster", &roster_json(characters))
}

fn write(dir: &Path, name: &str, v: &Value) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{name}-{}.json", text::file_stamp(sync::now())));
    write_atomic(&path, &serde_json::to_vec_pretty(v)?)?;
    Ok(path)
}

fn labels(p: &Personal) -> Value {
    json!({ "server": p.server, "ruleset": p.ruleset, "role": p.designation, "status": p.status })
}

fn character_json(r: &Record, p: &Personal, with_personal: bool) -> Value {
    let mut out = json!({
        "format": "wayfarers-folio-character",
        "version": 1,
        "exported": sync::now(),
        "captured": r.captured,
        "notes": READING_NOTES,
        "labels": labels(p),
        "game": clean(&r.data),
    });
    if with_personal {
        out["player"] = json!({ "goals": p.goals, "session_notes": p.session_notes, "journal": p.journal });
    }
    out
}

fn roster_json(characters: &[(&Record, Personal)]) -> Value {
    let row = |(r, p): &(&Record, Personal)| {
        let c = r.character();
        let pick = |key| c.at(key).cloned().unwrap_or(Value::Null);
        let professions: Map<String, Value> = r
            .data
            .at("skills")
            .map(|s| s.list("professions"))
            .unwrap_or_default()
            .iter()
            .filter_map(|x| Some((x.text("name")?.to_owned(), json!([x.int("rank"), x.int("max")]))))
            .collect();
        json!({
            "name": r.full_name(),
            "labels": labels(p),
            "captured": r.captured,
            "level": pick("level"), "race": pick("race"), "class": pick("class"), "faction": pick("faction"),
            "xp": pick("xp"), "xpMax": pick("xpMax"), "rested": pick("rested"), "moneyCopper": pick("money"),
            "zone": pick("zone"),
            "professions": professions,
            "activeQuests": r.data.at("quests").map(|q| q.entries().len()),
            "completedQuests": r.data.at("completedQuests").map(|q| q.entries().len()),
        })
    };
    json!({
        "format": "wayfarers-folio-roster",
        "version": 1,
        "exported": sync::now(),
        "notes": ["Gold and goods can only be combined between characters with the same server, ruleset and faction."],
        "characters": characters.iter().map(row).collect::<Vec<_>>(),
    })
}

/// Drops links, display colours, addon diagnostics and crafter signatures.
fn clean(v: &Value) -> Value {
    match v {
        Value::Object(o) => {
            let keep = o.iter().filter(|(k, _)| !matches!(k.as_str(), "link" | "tipColors" | "errors" | "crafter"));
            Value::Object(keep.map(|(k, v)| (k.clone(), clean(v))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().filter(|v| !is_signature(v)).map(clean).collect()),
        Value::String(s) => text::plain(s).0.into(),
        v => v.clone(),
    }
}

/// "<Made by Someone>", in any language.
fn is_signature(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        let s = text::plain(s).0;
        s.starts_with('<') && s.ends_with('>')
    })
}

#[cfg(test)]
mod tests {
    use super::super::discovery::Origin;
    use super::*;

    #[test]
    fn exports_hold_no_account_or_other_players() {
        let origin = Origin {
            client: "_c_".into(),
            account: "123456789#1".into(),
            group: "91".into(),
            folder: "Ann-Folder".into(),
        };
        let data = json!({"character": {"name": "Ann", "money": 5}, "errors": {"1": "C:\\path"}, "equipment": [
            {"name": "Cap", "link": "|Hitem:1|h", "tipColors": ["ffffff"], "tooltip": ["Head", "|cff00ff00<Made by Stranger>|r"]}]});
        let r = Record { origin, captured: 1, imported: 1, quest_titles: Default::default(), data };
        let p = Personal { session_notes: "secret".into(), ..Default::default() };
        let text = character_json(&r, &p, false).to_string() + &roster_json(&[(&r, p.clone())]).to_string();
        for hidden in ["123456789", "Ann-Folder", "Stranger", "Hitem", "path", "secret"] {
            assert!(!text.contains(hidden), "{hidden}");
        }
        assert!(text.contains("Cap") && text.contains("Head"));
        assert!(character_json(&r, &p, true).to_string().contains("secret"));
    }
}
