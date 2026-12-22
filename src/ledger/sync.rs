//! Keeps records current with the game's files.
//!
//! The game writes SavedVariables when a character logs out or reloads. A worker
//! thread compares file times on request and imports what changed. The host asks
//! when the desktop comes back after a game, at intervals while it is visible,
//! and when the user refreshes, so nothing runs while a game is in front. Files
//! are opened for reading, briefly, and no handle stays open in the game folder.

use super::data::{Moment, Record, Table, validate};
use super::discovery::{self, Source};
use super::lua;
use super::store::{Outcome, Store};
use engine::log;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::SystemTime;

/// Real files are well under a megabyte.
const MAX_FILE: u64 = 32 << 20;

pub enum Request {
    /// Compare files with what is stored.
    Check,
    /// Look for installations again, then check. Empty: find automatically.
    Locate(String),
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub record: Arc<Record>,
    pub history: Arc<Vec<Moment>>,
}

#[derive(Debug, Default)]
pub struct Report {
    /// Characters that are new or changed since the last report.
    pub entries: Vec<Entry>,
    /// Client folders in use.
    pub clients: Vec<PathBuf>,
    /// Why a character's file could not be used, by character id.
    pub problems: HashMap<String, String>,
    /// Characters whose file is present and matches the record.
    pub current: Vec<String>,
    /// When this check finished (Unix time); 0 for the initial load.
    pub checked: i64,
}

/// The module's end of the worker.
pub struct Sync {
    requests: Option<Sender<Request>>,
    reports: Arc<Mutex<Vec<Report>>>,
    worker: Option<JoinHandle<()>>,
}

impl Sync {
    /// `wake` is called from the worker when a report is ready.
    pub fn start(data_dir: &Path, folder: String, wake: fn()) -> Self {
        let (requests, inbox) = channel();
        let reports = Arc::new(Mutex::new(Vec::new()));
        let mut w = Worker::new(data_dir, reports.clone(), wake);
        let _ = requests.send(Request::Locate(folder));
        let worker = std::thread::Builder::new().name("ledger-sync".into()).spawn(move || w.run(&inbox));
        Self { requests: Some(requests), reports, worker: worker.ok() }
    }

    pub fn request(&self, r: Request) {
        if let Some(tx) = &self.requests {
            let _ = tx.send(r);
        }
    }

    pub fn take(&self) -> Vec<Report> {
        std::mem::take(&mut *self.reports.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl Drop for Sync {
    /// Lets an import in progress finish writing.
    fn drop(&mut self) {
        self.requests.take();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

type Stamp = (SystemTime, u64);

struct Worker {
    store: Store,
    /// Chosen game folder, or empty to find it automatically.
    folder: String,
    clients: Vec<PathBuf>,
    known: HashMap<String, Entry>,
    /// File state at the last successful import.
    imported: HashMap<String, Stamp>,
    problems: HashMap<String, String>,
    reports: Arc<Mutex<Vec<Report>>>,
    wake: fn(),
}

impl Worker {
    fn new(data_dir: &Path, reports: Arc<Mutex<Vec<Report>>>, wake: fn()) -> Self {
        Self {
            store: Store::new(data_dir),
            folder: String::new(),
            clients: Vec::new(),
            known: HashMap::new(),
            imported: HashMap::new(),
            problems: HashMap::new(),
            reports,
            wake,
        }
    }

    fn run(&mut self, inbox: &Receiver<Request>) {
        // Stored characters first: they show even if the game is gone.
        let (stored, problems) = self.store.load();
        problems.iter().for_each(|p| log!("folio: stored record not readable: {p}"));
        for (record, history) in stored {
            let entry = Entry { record: Arc::new(record), history: Arc::new(history) };
            self.known.insert(entry.record.id(), entry);
        }
        self.send(Report { entries: self.known.values().cloned().collect(), ..Default::default() });

        while let Ok(first) = inbox.recv() {
            // Requests that piled up need answering only once.
            let mut folder = None;
            for r in std::iter::once(first).chain(inbox.try_iter()) {
                if let Request::Locate(f) = r {
                    folder = Some(f);
                }
            }
            // Without a client, every check looks again: the game may be on a
            // drive that comes and goes, or installed later.
            let moved = folder.is_some();
            self.folder = folder.unwrap_or(std::mem::take(&mut self.folder));
            if moved || self.clients.is_empty() {
                self.locate();
            }
            let report = self.check();
            self.send(report);
        }
    }

    fn send(&self, r: Report) {
        self.reports.lock().unwrap_or_else(|e| e.into_inner()).push(r);
        (self.wake)();
    }

    fn locate(&mut self) {
        let found = match self.folder.as_str() {
            "" => discovery::find_clients(),
            f => discovery::clients_at(Path::new(f)),
        };
        if found != self.clients {
            log!("folio: {} game client(s) found", found.len());
        }
        self.clients = found;
    }

    fn check(&mut self) -> Report {
        let mut report = Report { clients: self.clients.clone(), checked: now(), ..Default::default() };
        let sources: Vec<Source> = self.clients.iter().flat_map(|c| discovery::characters(c)).collect();
        for source in sources {
            let id = source.origin.id();
            match self.import(&id, &source) {
                Ok(entry) => {
                    if let Some(e) = entry {
                        self.known.insert(id.clone(), e.clone());
                        report.entries.push(e);
                    }
                    report.current.push(id);
                }
                Err(e) => {
                    if self.problems.get(&id) != Some(&e) {
                        log!("folio: {id}: {e}");
                    }
                    report.problems.insert(id, e);
                }
            }
        }
        self.problems = report.problems.clone();
        report
    }

    /// Imports one file if it changed. The stamp is remembered only after
    /// success, so a file caught mid-write is tried again at the next check.
    fn import(&mut self, id: &str, source: &Source) -> Result<Option<Entry>, String> {
        let seen = stamp(&source.file)?;
        if self.imported.get(id) == Some(&seen) && self.known.contains_key(id) {
            return Ok(None);
        }
        let known = self.known.get(id);
        let (stamp, captured, data) = match read(&source.client, &source.file) {
            // Nothing stored yet: the game's own previous copy beats nothing.
            Err(e) if known.is_none() => {
                let backup = source.file.with_extension("lua.bak");
                read(&source.client, &backup).map(|(_, c, d)| (seen, c, d)).map_err(|_| e)?
            }
            other => other?,
        };
        let quests = data.list("quests");
        let titled = quests.iter().filter_map(|q| Some((q.int("id")?.to_string(), q.text("title")?.to_owned())));
        let quest_titles = titled.collect();
        let new = Record { origin: source.origin.clone(), captured, imported: now(), quest_titles, data };
        let mut history = known.map(|k| k.history.to_vec()).unwrap_or_default();
        let applied = self.store.apply(known.map(|k| &*k.record), &mut history, new);
        let (outcome, record) = applied.map_err(|e| format!("could not save the import: {e}"))?;
        if outcome == Outcome::Outdated {
            return Err("the game file is older than the stored record, which was kept".into());
        }
        if outcome != Outcome::Unchanged {
            log!("folio: {id}: {outcome:?}");
        }
        self.imported.insert(id.to_owned(), stamp);
        Ok(record.map(|r| Entry { record: Arc::new(r), history: Arc::new(history) }))
    }
}

fn stamp(file: &Path) -> Result<Stamp, String> {
    let m = fs::metadata(file).map_err(|e| format!("file not available: {e}"))?;
    Ok((m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
}

/// Reads a character file through a single handle that was checked to lead to
/// a regular file inside the client. Size is capped while reading, and the
/// handle's state is compared before and after, so a file the game is still
/// writing is tried again at the next check. The file is only ever data.
fn read(client: &Path, file: &Path) -> Result<(Stamp, i64, Value), String> {
    let mut f = discovery::open_contained(client, file)?;
    let before = stamp_of(&f)?;
    if before.1 > MAX_FILE {
        return Err(TOO_LARGE.into());
    }
    let bytes = read_capped(&mut f, MAX_FILE)?;
    if stamp_of(&f)? != before {
        return Err("the game is still writing the file".into());
    }
    let (captured, data) = validate(lua::parse(&bytes).map_err(|e| format!("incomplete or damaged file ({e})"))?)?;
    Ok((before, captured, data))
}

const TOO_LARGE: &str = "file is too large to be character data";

/// Reads at most `cap` bytes; anything longer is refused, even if it grew
/// after its size was looked at.
fn read_capped(r: &mut impl Read, cap: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    r.take(cap + 1).read_to_end(&mut bytes).map_err(|e| format!("file not readable: {e}"))?;
    if bytes.len() as u64 > cap {
        return Err(TOO_LARGE.into());
    }
    Ok(bytes)
}

fn stamp_of(f: &fs::File) -> Result<Stamp, String> {
    let m = f.metadata().map_err(|e| format!("file not available: {e}"))?;
    Ok((m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Game {
        root: PathBuf,
        worker: Worker,
    }

    fn snapshot(name: &str, updated: i64, level: i64) -> String {
        format!(
            "WoWToolsForever_Char = {{\n[\"updated\"] = {updated},\n[\"character\"] = {{\n[\"name\"] = \"{name}\",\n\
             [\"level\"] = {level},\n[\"statsUpdated\"] = {updated},\n}},\n[\"equipment\"] = {{\n}},\n}}\n"
        )
    }

    impl Game {
        fn new(test: &str) -> Self {
            let root = std::env::temp_dir().join(format!("bvan-ledger-{}-{test}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let mut worker = Worker::new(&root.join("data"), Arc::default(), || {});
            worker.clients = vec![root.join("client")];
            Self { root, worker }
        }
        /// Tests write within one clock tick, so forget the stamp to make sure
        /// the file is read again.
        fn write(&mut self, place: &str, text: &str) {
            let dir = self.root.join("client/WTF/Account/A").join(place).join("SavedVariables");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("WoWToolsForever.lua"), text).unwrap();
            self.worker.imported.clear();
        }
        fn level(&self, group: &str) -> Option<i64> {
            let mut all = self.worker.known.values().filter(|e| e.record.origin.group == group);
            all.find_map(|e| e.record.character().int("level"))
        }
        fn moments(&self) -> usize {
            self.worker.known.values().map(|e| e.history.len()).sum()
        }
    }

    impl Drop for Game {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn updates_are_told_from_rewrites_and_old_files() {
        let mut g = Game::new("updates");
        g.write("1/Ann", &snapshot("Ann", 100, 5));
        assert_eq!(g.worker.check().entries.len(), 1);
        assert_eq!(g.worker.check().entries.len(), 0, "untouched file");
        g.write("1/Ann", &snapshot("Ann", 100, 5));
        assert_eq!(g.worker.check().entries.len(), 0, "identical rewrite");
        g.write("1/Ann", &snapshot("Ann", 150, 5));
        assert_eq!(g.worker.check().entries.len(), 1, "later, same state");
        assert_eq!(g.moments(), 1, "no duplicate history");
        g.write("1/Ann", &snapshot("Ann", 200, 6));
        g.worker.check();
        assert_eq!((g.level("1"), g.moments()), (Some(6), 2));
        g.write("1/Ann", &snapshot("Ann", 120, 5));
        assert_eq!(g.worker.check().problems.len(), 1);
        assert_eq!((g.level("1"), g.moments()), (Some(6), 2), "older file does not win");
    }

    #[test]
    fn damaged_and_missing_files_keep_the_last_record() {
        let mut g = Game::new("damaged");
        let good = snapshot("Ann", 100, 5);
        g.write("1/Ann", &good);
        g.write("2/Bob", &snapshot("Bob", 100, 9));
        g.worker.check();
        g.write("1/Ann", &good[..good.len() / 2]);
        let r = g.worker.check();
        assert_eq!((r.problems.len(), r.current.len()), (1, 1));
        g.write("1/Ann", "WoWToolsForever_Char = os.exit()");
        assert_eq!(g.worker.check().problems.len(), 1);
        fs::remove_dir_all(g.root.join("client")).unwrap();
        assert!(g.worker.check().current.is_empty());
        assert_eq!((g.level("1"), g.level("2")), (Some(5), Some(9)));
        // A restart finds them too.
        let (stored, problems) = g.worker.store.load();
        assert_eq!((stored.len(), problems.len()), (2, 0));
    }

    fn history_lines(g: &Game) -> Vec<String> {
        let dirs = fs::read_dir(g.root.join("data/characters")).unwrap().flatten();
        let text: String = dirs.map(|d| fs::read_to_string(d.path().join("history.jsonl")).unwrap()).collect();
        text.lines().map(Into::into).collect()
    }

    /// Every file under the client with its bytes and modification time.
    fn game_files(root: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
        let mut out = Vec::new();
        for e in fs::read_dir(root).unwrap().flatten() {
            let t = e.file_type().unwrap();
            if t.is_dir() {
                out.extend(game_files(&e.path()));
            } else if t.is_file() {
                out.push((e.path(), fs::read(e.path()).unwrap(), e.metadata().unwrap().modified().unwrap()));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    #[test]
    fn an_interrupted_save_retried_adds_no_duplicate_history() {
        let mut g = Game::new("interrupted");
        g.write("1/Ann", &snapshot("Ann", 100, 5));
        g.worker.check();
        let id = g.worker.known.keys().next().unwrap().clone();
        let record_dir = g.root.join("data/characters").join(&id);
        // The record cannot be replaced: a folder sits where its temporary file goes.
        fs::create_dir(record_dir.join("record.tmp")).unwrap();
        g.write("1/Ann", &snapshot("Ann", 200, 6));
        for _ in 0..3 {
            let r = g.worker.check();
            assert!(r.problems.values().all(|p| p.contains("could not save")), "{:?}", r.problems);
            g.worker.imported.clear(); // a refresh
        }
        assert_eq!(history_lines(&g).len(), 2, "the new state is on disk once");
        assert_eq!(g.level("1"), Some(5), "the stored record is still the old one");

        fs::remove_dir(record_dir.join("record.tmp")).unwrap();
        for _ in 0..2 {
            assert!(g.worker.check().problems.is_empty());
            g.worker.imported.clear();
        }
        assert_eq!((g.level("1"), g.moments(), history_lines(&g).len()), (Some(6), 2, 2));
        let (stored, _) = g.worker.store.load();
        assert_eq!(stored[0].1.len(), 2, "a restart reads the same history");
    }

    #[test]
    fn distinct_states_are_kept_even_when_one_returns() {
        let mut g = Game::new("returns");
        for (t, level) in [(100, 5), (200, 6), (300, 5)] {
            g.write("1/Ann", &snapshot("Ann", t, level));
            g.worker.check();
        }
        assert_eq!((g.moments(), history_lines(&g).len()), (3, 3));
    }

    #[test]
    fn a_line_cut_short_stays_apart_from_the_next() {
        let mut g = Game::new("cut");
        g.write("1/Ann", &snapshot("Ann", 100, 5));
        g.worker.check();
        let id = g.worker.known.keys().next().unwrap().clone();
        let file = g.root.join("data/characters").join(&id).join("history.jsonl");
        let mut f = fs::OpenOptions::new().append(true).open(&file).unwrap();
        std::io::Write::write_all(&mut f, b"{\"captured\":15").unwrap();
        drop(f);
        g.write("1/Ann", &snapshot("Ann", 200, 6));
        g.worker.check();
        let (stored, _) = g.worker.store.load();
        assert_eq!(stored[0].1.len(), 2, "both whole lines are read; the cut one is skipped");
    }

    #[test]
    fn reads_are_bounded() {
        let long = [b'x'; 100];
        assert_eq!(read_capped(&mut &long[..], 100).unwrap().len(), 100);
        assert_eq!(read_capped(&mut &long[..], 99).unwrap_err(), TOO_LARGE);

        let mut g = Game::new("bounded");
        g.write("1/Ann", &snapshot("Ann", 100, 5));
        g.worker.check();
        let file = g.root.join("client/WTF/Account/A/1/Ann/SavedVariables/WoWToolsForever.lua");
        fs::OpenOptions::new().write(true).open(&file).unwrap().set_len(MAX_FILE + 1).unwrap();
        g.worker.imported.clear();
        let r = g.worker.check();
        assert_eq!(r.problems.values().next().map(String::as_str), Some(TOO_LARGE));
        assert_eq!(g.level("1"), Some(5), "the stored record is kept");
    }

    #[test]
    fn files_leading_outside_the_game_folder_are_not_read() {
        let mut g = Game::new("outside");
        g.write("1/Ann", &snapshot("Ann", 100, 5));
        // Bob's SavedVariables is a junction to a folder outside the client.
        let outside = g.root.join("elsewhere");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("WoWToolsForever.lua"), snapshot("Bob", 100, 9)).unwrap();
        let bob = g.root.join("client/WTF/Account/A/1/Bob");
        fs::create_dir_all(&bob).unwrap();
        let link = bob.join("SavedVariables");
        let native = |p: &Path| p.to_string_lossy().replace('/', "\\");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J", &native(&link), &native(&outside)])
            .output()
            .unwrap();
        assert!(made.status.success(), "junction not created: {}", String::from_utf8_lossy(&made.stderr));

        let r = g.worker.check();
        assert_eq!(r.current.len(), 1, "Ann imports");
        let problem = r.problems.values().next().unwrap();
        assert!(problem.contains("outside the game folder"), "{problem}");
        assert_eq!(g.level("1"), Some(5));
        assert_eq!(g.worker.known.len(), 1, "Bob is not imported");
        fs::remove_dir(&link).unwrap(); // the junction only, not what it points to
    }

    #[test]
    fn game_files_are_left_as_they_were() {
        let mut g = Game::new("untouched");
        g.write("1/Ann", &snapshot("Ann", 100, 5));
        g.write("2/Bob", "WoWToolsForever_Char = { broken");
        let bak = g.root.join("client/WTF/Account/A/2/Bob/SavedVariables/WoWToolsForever.lua.bak");
        fs::write(&bak, snapshot("Bob", 90, 8)).unwrap();
        let before = game_files(&g.root.join("client"));
        for _ in 0..3 {
            g.worker.check();
            g.worker.imported.clear();
        }
        assert_eq!((g.level("1"), g.level("2")), (Some(5), Some(8)), "Bob comes from the game's backup");
        assert!(game_files(&g.root.join("client")) == before, "no game file was changed");
    }

    #[test]
    fn equal_names_stay_separate() {
        let mut g = Game::new("names");
        g.write("1/Ann", &snapshot("Ann", 100, 5));
        g.write("2/Ann", &snapshot("Ann", 100, 50));
        g.worker.check();
        g.write("1/Ann", &snapshot("Ann", 200, 6));
        g.worker.check();
        assert_eq!((g.level("1"), g.level("2")), (Some(6), Some(50)));
    }
}
