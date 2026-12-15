//! Game-derived records on disk: `characters/<id>/record.json`, the last valid
//! import, and `history.jsonl`, one line per distinct state.
//!
//! Personal content lives in `personal/` and belongs to [`super::personal`].
//! Nothing here knows that path, so synchronizing cannot overwrite it.

use super::data::{Moment, Record, same_content};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub struct Store {
    dir: PathBuf,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    New,
    Updated,
    /// Rewritten by the game without any change.
    Unchanged,
    /// Older than what is already stored; the stored record stays.
    Outdated,
}

impl Store {
    pub fn new(data_dir: &Path) -> Self {
        Self { dir: data_dir.join("characters") }
    }

    /// Every stored character with its history, and what could not be read.
    pub fn load(&self) -> (Vec<(Record, Vec<Moment>)>, Vec<String>) {
        let (mut out, mut problems) = (Vec::new(), Vec::new());
        for entry in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let path = entry.path().join("record.json");
            let record = fs::read(&path).and_then(|b| Ok(serde_json::from_slice::<Record>(&b)?));
            match record {
                Ok(r) => out.push((r, history(&entry.path()))),
                Err(e) => problems.push(format!("{}: {e}", path.display())),
            }
        }
        (out, problems)
    }

    /// Merges an import into what is stored, writing only what changed. Returns
    /// the record to use from now on, if it is a different one.
    pub fn apply(
        &self,
        stored: Option<&Record>,
        history: &mut Vec<Moment>,
        mut new: Record,
    ) -> io::Result<(Outcome, Option<Record>)> {
        let outcome = match stored {
            None => Outcome::New,
            Some(old) if new.captured < old.captured => return Ok((Outcome::Outdated, None)),
            Some(old) if same_content(&old.data, &new.data) => {
                if new.captured == old.captured {
                    return Ok((Outcome::Unchanged, None));
                }
                Outcome::Unchanged // still true at a later time, which is worth recording
            }
            Some(_) => Outcome::Updated,
        };
        if let Some(old) = stored {
            let mut titles = old.quest_titles.clone();
            titles.append(&mut new.quest_titles);
            new.quest_titles = titles;
        }
        let dir = self.dir.join(new.id());
        fs::create_dir_all(&dir)?;
        let moment = Moment::of(new.captured, &new.data);
        // History first: if we stop in between, the next import repeats the
        // record and finds the line already there.
        if !history.last().is_some_and(|last| last.same_state(&moment)) {
            let mut line = serde_json::to_vec(&moment)?;
            line.push(b'\n');
            OpenOptions::new().create(true).append(true).open(dir.join("history.jsonl"))?.write_all(&line)?;
            history.push(moment);
        }
        write_atomic(&dir.join("record.json"), &serde_json::to_vec(&new)?)?;
        Ok((outcome, Some(new)))
    }
}

/// A line cut short by a crash is skipped, not fatal.
fn history(dir: &Path) -> Vec<Moment> {
    let text = fs::read_to_string(dir.join("history.jsonl")).unwrap_or_default();
    text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Replaces a file in one step, so an interrupted save leaves the old one.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::super::lua;
    use super::*;
    use serde_json::Value;

    #[test]
    fn stored_numbers_equal_the_ones_read_from_the_game() {
        let mut text = String::from("V = {");
        for i in 1..5000 {
            text += &format!("{:?},", (i as f32 * 0.137) as f64);
        }
        let read = Value::Object(lua::parse((text + "}").as_bytes()).unwrap());
        let stored: Value = serde_json::from_slice(&serde_json::to_vec(&read).unwrap()).unwrap();
        assert!(same_content(&read, &stored));
    }
}
