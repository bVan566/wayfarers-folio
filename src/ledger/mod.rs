//! The Wayfarer's Folio: World of Warcraft characters, from the files the game
//! leaves behind, with the player's own plans and notes.
//!
//! The engine's host knows this module through [`Folio`], its `Module`. Inside, [`sync`] owns
//! everything derived from the game on its own thread, and [`personal`] owns
//! what the player writes, on the interface thread. Neither can write the
//! other's files.
//!
//! State is thread-local because views call back without context. Callbacks must
//! not hold a borrow of it while setting view properties; the methods here copy
//! what they need first.

pub mod compact;
mod data;
mod discovery;
mod export;
mod icons;
mod layouts;
mod lua;
mod personal;
mod store;
mod sync;
mod text;
mod view;

use crate::ui;
use engine::app::{Module, Services};
use engine::config::ConfigStore;
use engine::log;
use engine::native::app_window::{AppWindow, Options};
use engine::native::{dialog, renderer};
use engine::theme::Theme;
use personal::{DESIGNATIONS, GOAL_KINDS, Goal, Notebook, RULESETS, STATUSES, TOPICS};
use slint::{ComponentHandle, Model, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};
use sync::{Entry, Request, Sync};
use view::{Freshness, ItemQuery, model, strings};
use windows::Win32::Foundation::HWND;

/// How often files are compared while someone can see the result.
const CHECK_EVERY: Duration = Duration::from_secs(20);
/// Pause in typing after which notes are saved.
const SAVE_AFTER: Duration = Duration::from_millis(800);
/// Section and key of the game folder in the configuration.
const FOLDER: (&str, &str) = ("folio", "game_folder");

/// Work for the host to pass to [`handle`] from its message loop, where no view
/// or window procedure is on the stack.
#[derive(Clone, Copy)]
pub enum Event {
    Reports = 0,
    Open = 1,
    Close = 2,
    ChooseFolder = 3,
    About = 4,
}

/// The host's queue, kept for the worker thread, which cannot carry it.
static POST: std::sync::OnceLock<fn(usize)> = std::sync::OnceLock::new();

/// Queues an event for [`handle`]. Callable from any thread.
fn post(event: Event) {
    if let Some(post) = POST.get() {
        post(event as usize);
    }
}

thread_local! {
    static LEDGER: RefCell<Option<Rc<Ledger>>> = const { RefCell::new(None) };
    static COMPACT: RefCell<Option<slint::Weak<ui::LedgerWidget>>> = const { RefCell::new(None) };
}

fn ledger() -> Option<Rc<Ledger>> {
    LEDGER.with_borrow(Clone::clone)
}

/// Starts the module if it is not running.
pub fn start(services: impl FnOnce() -> Services) {
    if ledger().is_none() {
        LEDGER.set(Some(Rc::new(Ledger::new(services()))));
    }
    if let Some(l) = ledger() {
        l.show_identity();
    }
}

/// Saves and closes. The worker finishes what it is writing. The application
/// is quitting and cannot stay, so notes that cannot be saved are given up only
/// when the player says so.
pub fn stop() {
    if let Some(l) = LEDGER.take() {
        while let Err(e) = l.notebook.save() {
            if unsaved_notes(None, &e, false) != Unsaved::Retry {
                l.notebook.discard();
                break;
            }
        }
        l.window.take();
    }
}

#[derive(PartialEq)]
enum Unsaved {
    Retry,
    Discard,
    KeepOpen,
}

/// Asks what to do with notes that could not be saved.
fn unsaved_notes(owner: Option<HWND>, error: &str, can_keep_open: bool) -> Unsaved {
    use windows::Win32::UI::WindowsAndMessaging::{
        IDNO, IDRETRY, IDYES, MB_ICONWARNING, MB_RETRYCANCEL, MB_SETFOREGROUND, MB_YESNOCANCEL, MessageBoxW,
    };
    use windows::core::HSTRING;
    let (text, style) = if can_keep_open {
        let text = format!(
            "Your notes could not be saved:\n{error}\n\nYes: try saving again.\nNo: close and discard the unsaved \
             changes.\nCancel: keep the window open with your changes."
        );
        (text, MB_YESNOCANCEL)
    } else {
        let text = format!(
            "Your notes could not be saved:\n{error}\n\nRetry: try saving again.\nCancel: quit and discard the \
             unsaved changes."
        );
        (text, MB_RETRYCANCEL)
    };
    let title = HSTRING::from("The Wayfarer's Folio: notes not saved");
    let answer = unsafe { MessageBoxW(owner, &HSTRING::from(text), &title, style | MB_ICONWARNING | MB_SETFOREGROUND) };
    match answer {
        IDYES | IDRETRY => Unsaved::Retry,
        IDNO => Unsaved::Discard,
        _ if can_keep_open => Unsaved::KeepOpen,
        _ => Unsaved::Discard,
    }
}

/// Checks the game's files soon: something may have changed them.
pub fn check_now() {
    if let Some(l) = ledger() {
        l.request(Request::Check);
    }
}

/// Called while the desktop is visible.
pub fn tick() {
    if let Some(l) = ledger()
        && l.requested.get().elapsed() >= CHECK_EVERY
    {
        l.request(Request::Check);
    }
}

/// Draws the expanded window. Returns whether it wants another frame.
pub fn draw() -> bool {
    let window = ledger().and_then(|l| l.window.borrow().as_ref().map(|w| w.native.clone()));
    window.is_some_and(|w| w.draw())
}

/// Appearance or configuration changed.
pub fn refresh(theme: &Theme, reloaded: bool) {
    let Some(l) = ledger() else { return };
    l.theme.replace(theme.clone());
    if let Some(w) = &*l.window.borrow() {
        apply_theme(&w.view, theme);
        w.native.set_interface_scale(theme.interface_scale);
    }
    if reloaded {
        l.request(Request::Locate(l.folder()));
    }
}

pub fn handle(event: usize) {
    let Some(l) = ledger() else { return };
    const REPORTS: usize = Event::Reports as usize;
    const OPEN: usize = Event::Open as usize;
    const CLOSE: usize = Event::Close as usize;
    const ABOUT: usize = Event::About as usize;
    const CHOOSE: usize = Event::ChooseFolder as usize;
    match event {
        REPORTS => l.receive(),
        OPEN | ABOUT => {
            if let Err(e) = l.open() {
                log!("folio: window could not be opened: {e}");
            }
            if let (ABOUT, Some(w)) = (event, l.window.borrow().as_ref()) {
                w.view.set_about(true);
            }
        }
        CLOSE => {
            while let Err(e) = l.notebook.save() {
                match unsaved_notes(l.hwnd(), &e, true) {
                    Unsaved::Retry => continue,
                    Unsaved::Discard => l.notebook.discard(),
                    Unsaved::KeepOpen => {
                        l.saved_note(false);
                        return;
                    }
                }
            }
            drop(l.window.take());
        }
        CHOOSE => l.choose_folder(),
        _ => {}
    }
}

/// The expanded view, while open.
struct Window {
    view: ui::LedgerWindow,
    native: Rc<AppWindow>,
    /// Keeps checking while widgets are covered, possibly by this very window.
    _check: Timer,
}

struct Ledger {
    data_dir: PathBuf,
    config: Rc<RefCell<ConfigStore>>,
    theme: RefCell<Theme>,
    sync: Sync,
    notebook: Notebook,
    requested: Cell<Instant>,

    entries: RefCell<HashMap<String, Entry>>,
    /// When each character was last found to match its file.
    confirmed: RefCell<HashMap<String, i64>>,
    problems: RefCell<HashMap<String, String>>,
    clients: RefCell<Vec<PathBuf>>,
    checked: Cell<i64>,

    selected: RefCell<String>,
    quest: Cell<i64>,
    topic: Cell<usize>,
    realms: RefCell<Vec<String>>,
    shown_roster: RefCell<Vec<ui::RosterEntry>>,
    exported: RefCell<PathBuf>,
    window: RefCell<Option<Window>>,
    save: Timer,
}

impl Ledger {
    fn new(s: Services) -> Self {
        let folder = s.config.borrow().text(FOLDER.0, FOLDER.1).unwrap_or_default();
        let _ = POST.set(s.post);
        let wake = || post(Event::Reports);
        let selected = std::fs::read_to_string(s.data_dir.join("selected.txt")).unwrap_or_default();
        Self {
            sync: Sync::start(&s.data_dir, folder, wake),
            notebook: Notebook::new(&s.data_dir),
            data_dir: s.data_dir,
            config: s.config,
            theme: RefCell::new(s.theme),
            requested: Cell::new(Instant::now()),
            entries: RefCell::default(),
            confirmed: RefCell::default(),
            problems: RefCell::default(),
            clients: RefCell::default(),
            checked: Cell::new(0),
            selected: RefCell::new(selected.trim().to_owned()),
            quest: Cell::new(0),
            topic: Cell::new(0),
            realms: RefCell::default(),
            shown_roster: RefCell::default(),
            exported: RefCell::default(),
            window: RefCell::default(),
            save: Timer::default(),
        }
    }

    fn folder(&self) -> String {
        self.config.borrow().text(FOLDER.0, FOLDER.1).unwrap_or_default()
    }

    fn request(&self, r: Request) {
        self.requested.set(Instant::now());
        self.sync.request(r);
    }

    // --- Data arriving ----------------------------------------------------

    fn receive(&self) {
        let before = self.record();
        for report in self.sync.take() {
            let mut entries = self.entries.borrow_mut();
            entries.extend(report.entries.into_iter().map(|e| (e.record.id(), e)));
            if report.checked > 0 {
                self.checked.set(report.checked);
                let matching = report.current.into_iter().map(|id| (id, report.checked));
                self.confirmed.borrow_mut().extend(matching);
                self.problems.replace(report.problems);
                self.clients.replace(report.clients);
            }
        }
        if self.record().is_none() {
            // First run, or the remembered character is gone: the latest one.
            let entries = self.entries.borrow();
            if let Some((id, _)) = entries.iter().max_by_key(|(_, e)| e.record.captured) {
                self.selected.replace(id.clone());
            }
        }
        self.show_identity();
        let after = self.record();
        let same = matches!((&before, &after), (Some(a), Some(b)) if std::sync::Arc::ptr_eq(&a.record, &b.record));
        if !same {
            self.show_record();
        }
    }

    fn record(&self) -> Option<Entry> {
        self.entries.borrow().get(&*self.selected.borrow()).cloned()
    }

    /// Characters in roster order.
    fn sorted(&self) -> Vec<Entry> {
        let mut all: Vec<Entry> = self.entries.borrow().values().cloned().collect();
        all.sort_by_cached_key(|e| view::sort_key(e, &self.notebook.get(&e.record.id())));
        all
    }

    // --- Views ------------------------------------------------------------

    fn window_view(&self) -> Option<ui::LedgerWindow> {
        self.window.borrow().as_ref().map(|w| w.view.clone_strong())
    }

    /// Runs for each view that is open: the compact widget and the window.
    fn each_view(&self, f: impl Fn(&ui::Ledger)) {
        if let Some(v) = COMPACT.with_borrow(|c| c.as_ref().and_then(slint::Weak::upgrade)) {
            f(&v.global::<ui::Ledger>());
        }
        if let Some(v) = self.window_view() {
            f(&v.global::<ui::Ledger>());
        }
    }

    /// Banner, compact widget and roster: cheap, and repeated at every check so
    /// that "2 min ago" stays true.
    fn show_identity(&self) {
        let now = sync::now();
        let (confirmed, problems) = (self.confirmed.borrow().clone(), self.problems.borrow().clone());
        let fresh = |id: &String| Freshness {
            current: confirmed.get(id) == Some(&self.checked.get()),
            confirmed: confirmed.get(id).copied(),
            problem: problems.get(id),
            checked: self.checked.get(),
            now,
        };
        let who = self.record().map(|e| view::identity(&e.record, &fresh(&e.record.id()))).unwrap_or_default();
        let sorted = self.sorted();
        self.each_view(|g| {
            g.set_has_characters(!sorted.is_empty());
            g.set_character_count(sorted.len() as i32);
            g.set_status(self.status().into());
            g.set_who(who.clone());
        });

        let mut realms: Vec<String> = sorted.iter().map(|e| view::realm(&self.notebook.get(&e.record.id()))).collect();
        realms.sort();
        realms.dedup();
        realms.insert(0, "All servers".into());
        let (mut faction, mut realm) = (0, String::new());
        if let Some(v) = self.window_view() {
            let g = v.global::<ui::Ledger>();
            let old = self.realms.borrow().get(g.get_realm_filter() as usize).cloned().unwrap_or_default();
            if *self.realms.borrow() != realms || g.get_realm_filters().row_count() != realms.len() {
                // Keep filtering by the same server even if its position moved.
                g.set_realm_filter(realms.iter().position(|r| *r == old).unwrap_or(0) as i32);
                g.set_realm_filters(strings(&realms));
            }
            faction = g.get_faction_filter();
            realm =
                if g.get_realm_filter() > 0 { realms[g.get_realm_filter() as usize].clone() } else { String::new() };
            g.set_roster_note(self.roster_note().into());
            g.set_game_folder(self.folder().into());
        }
        self.realms.replace(realms);

        let wanted = |e: &&Entry| {
            let p = self.notebook.get(&e.record.id());
            let side = data::Table::text(e.record.character(), "faction").unwrap_or_default();
            let faction_fits = match faction {
                1 => side == "Horde",
                2 => side == "Alliance",
                _ => true,
            };
            faction_fits && (realm.is_empty() || view::realm(&p) == realm)
        };
        let rows: Vec<ui::RosterEntry> = sorted
            .iter()
            .filter(wanted)
            .map(|e| view::roster_entry(&e.record, &self.notebook.get(&e.record.id()), &fresh(&e.record.id())))
            .collect();
        // Replacing the model rebuilds the list, so only when it differs.
        if *self.shown_roster.borrow() != rows {
            self.each_view(|g| g.set_roster(model(rows.clone())));
            self.shown_roster.replace(rows);
        }
    }

    fn status(&self) -> &'static str {
        if self.checked.get() == 0 {
            "Looking for your World of Warcraft characters…"
        } else if self.clients.borrow().is_empty() {
            "World of Warcraft was not found. Choose the folder it is installed in."
        } else if self.problems.borrow().is_empty() {
            "World of Warcraft was found, but no character data yet. With the WoW Tools Forever addon enabled, \
             log in with a character and log out again. It will appear here by itself."
        } else {
            "Character files were found but could not be read. They may be incomplete. They are tried again \
             automatically; logging in and out with the character usually repairs them."
        }
    }

    fn roster_note(&self) -> String {
        let n = text::plural(self.entries.borrow().len(), "character", "characters");
        match self.clients.borrow().as_slice() {
            [] if self.checked.get() > 0 => format!("{n}. The game folder was not found; showing stored records."),
            _ => format!("{n}. Files are checked automatically."),
        }
    }

    /// Everything about the selected character in the expanded window.
    fn show_record(&self) {
        let (Some(v), Some(e)) = (self.window_view(), self.record()) else { return };
        let g = v.global::<ui::Ledger>();
        let (r, now) = (&*e.record, sync::now());
        g.set_overview(model(view::overview(r)));
        g.set_combat(model(view::combat(r)));
        g.set_stats_note(view::stats_note(r).into());
        g.set_progress(model(view::progress(&e.history, now)));

        g.set_worn_left(model(view::worn(r, &text::SLOTS_LEFT)));
        g.set_worn_right(model(view::worn(r, &text::SLOTS_RIGHT)));
        g.set_worn_weapons(model(view::worn(r, &text::SLOTS_WEAPON)));
        g.set_gear_totals(model(view::gear_totals(r)));
        g.set_gear_note(view::gear_note(r).into());
        g.set_gear_history(model(view::gear_history(&e.history, now)));

        let kinds = view::item_kinds(r);
        if g.get_item_kind() as usize >= kinds.len() {
            g.set_item_kind(0);
        }
        g.set_item_kinds(strings(kinds));
        g.set_item_summary(view::item_summary(r).into());
        self.show_items(&g.get_item_search());

        let (trees, legacy) = view::talents(r);
        g.set_talent_note(view::talent_note(r, &trees).into());
        g.set_talents(model(trees));
        g.set_legacy_talents(model(legacy));
        g.set_spells(model(view::spells(r)));
        g.set_spell_note(view::spell_note(r, now).into());
        g.set_skills(model(view::skills(r)));
        g.set_reputation(model(view::reputation(r)));

        let rows = view::quest_rows(r);
        if !rows.iter().any(|q| q.quest as i64 == self.quest.get()) {
            self.quest.set(rows.iter().find(|q| !q.heading).map_or(0, |q| q.quest.into()));
        }
        g.set_quests(model(rows));
        let titles = self.entries.borrow().values().flat_map(|e| e.record.quest_titles.clone()).collect();
        let (count, named, ids) = view::completed(r, &titles);
        g.set_completed_count(count.into());
        g.set_completed_named(named.into());
        g.set_completed_ids(ids.into());
        self.show_goals();
    }

    fn show_items(&self, search: &str) {
        let (Some(v), Some(e)) = (self.window_view(), self.record()) else { return };
        let g = v.global::<ui::Ledger>();
        let q = ItemQuery { view: g.get_item_view(), kind: g.get_item_kind(), search: search.into() };
        g.set_items(model(view::inventory(&e.record, &q)));
    }

    /// Goals, and whether the quest in view is one of them.
    fn show_goals(&self) {
        let (Some(v), Some(e)) = (self.window_view(), self.record()) else { return };
        let g = v.global::<ui::Ledger>();
        let p = self.notebook.get(&e.record.id());
        g.set_goals(model(view::goals(&e.record, &p)));
        g.set_quest(view::quest_detail(&e.record, self.quest.get(), &p));
    }

    /// The player's labels and texts. Only when the character or topic changes:
    /// in between, the text fields hold what is being typed.
    fn show_personal(&self) {
        let Some(v) = self.window_view() else { return };
        let g = v.global::<ui::Ledger>();
        let p = self.notebook.get(&self.selected.borrow());
        let index = |list: &[&str], value: &str| list.iter().position(|x| *x == value).map_or(-1, |i| i as i32);
        g.set_designation(index(&DESIGNATIONS, &p.designation));
        g.set_standing(index(&STATUSES, &p.status));
        g.set_ruleset(index(&RULESETS, &p.ruleset) + 1);
        g.set_server(p.server.as_str().into());
        g.set_session_notes(p.session_notes.as_str().into());
        let text = |i: usize| p.journal.get(TOPICS[i].0).map(String::as_str).unwrap_or_default();
        g.set_topic(self.topic.get() as i32);
        g.set_topic_text(text(self.topic.get()).into());
        g.set_topic_filled(model((0..TOPICS.len()).map(|i| !text(i).trim().is_empty()).collect()));
        g.set_saved("".into());
        // New text fields, so that undo cannot bring back another character's text.
        g.set_fresh_fields(model(vec![0]));
    }

    fn message(&self, text: &str, has_file: bool) {
        if let Some(v) = self.window_view() {
            let g = v.global::<ui::Ledger>();
            g.set_message(text.into());
            g.set_message_has_file(has_file);
        }
    }

    // --- Actions ----------------------------------------------------------

    fn open(&self) -> Result<(), Box<dyn std::error::Error>> {
        self.request(Request::Check);
        if let Some(w) = self.window.borrow().as_ref().map(|w| w.native.clone()) {
            w.bring_forward();
            return Ok(());
        }
        let theme = self.theme.borrow().clone();
        let (view, adapter) = renderer::with_adapter(ui::LedgerWindow::new)?;
        apply_theme(&view, &theme);
        connect(&view.global::<ui::Ledger>());
        fn closed() {
            if ledger().is_some() {
                post(Event::Close);
            }
        }
        let options = Options {
            title: "The Wayfarer's Folio",
            size: (1180.0, 780.0),
            min_size: (1080.0, 600.0),
            interface_scale: theme.interface_scale,
            caption: (0x12, 0x15, 0x1b),
            on_close: closed,
        };
        let native = AppWindow::new(adapter, &options)?;
        view.show()?;
        let check = Timer::default();
        check.start(TimerMode::Repeated, CHECK_EVERY, tick);
        self.window.replace(Some(Window { view, native: native.clone(), _check: check }));
        self.shown_roster.take(); // the new window has none yet
        self.show_identity();
        self.show_record();
        self.show_personal();
        native.draw();
        native.bring_forward();
        Ok(())
    }

    fn hwnd(&self) -> Option<HWND> {
        self.window.borrow().as_ref().map(|w| w.native.hwnd())
    }

    fn choose_folder(&self) {
        let Some(chosen) = dialog::pick_folder(self.hwnd(), "Choose the World of Warcraft folder") else { return };
        if discovery::clients_at(&chosen).is_empty() {
            self.message(
                "That folder has no World of Warcraft character data (WTF\\Account). Nothing was changed.",
                false,
            );
            return;
        }
        self.set_folder(&chosen.to_string_lossy());
    }

    fn set_folder(&self, folder: &str) {
        let saved = {
            let mut config = self.config.borrow_mut();
            config.set_text(FOLDER.0, FOLDER.1, folder);
            config.save()
        };
        if let Err(e) = saved {
            log!("folio: game folder not saved: {e}");
        }
        self.message(
            if folder.is_empty() { "Looking for the game automatically." } else { "Game folder changed." },
            false,
        );
        self.request(Request::Locate(folder.into()));
    }

    fn select(&self, id: &str) {
        if *self.selected.borrow() == id {
            return;
        }
        // Unsaved notes stay in memory, kept for their character and tried again
        // at the next save, close or quit.
        let saved = self.notebook.save().is_ok();
        self.selected.replace(id.to_owned());
        let kept = std::fs::create_dir_all(&self.data_dir)
            .and_then(|_| store::write_atomic(&self.data_dir.join("selected.txt"), id.as_bytes()));
        if let Err(e) = kept {
            log!("folio: selection not saved: {e}");
        }
        self.quest.set(0);
        if let Some(v) = self.window_view() {
            let g = v.global::<ui::Ledger>();
            g.set_item_kind(0);
            g.set_item_search("".into());
        }
        self.message("", false);
        self.show_identity();
        self.show_record();
        self.show_personal();
        if !saved {
            self.saved_note(false);
        }
    }

    fn saved_note(&self, saved: bool) {
        let note = if saved { "Saved" } else { "Notes could not be saved and are kept unsaved; see the log" };
        if let Some(v) = self.window_view() {
            v.global::<ui::Ledger>().set_saved(note.into());
        }
    }

    fn step(&self, by: i32) {
        let ids: Vec<String> = self.sorted().iter().map(|e| e.record.id()).collect();
        if let Some(at) = ids.iter().position(|id| *id == *self.selected.borrow()) {
            self.select(&ids[(at as i32 + by).rem_euclid(ids.len() as i32) as usize]);
        }
    }

    /// Changes the player's content for the selected character and saves it
    /// shortly, or at once when the character or window goes away.
    fn edit(&self, f: impl FnOnce(&mut personal::Personal)) {
        let id = self.selected.borrow().clone();
        if id.is_empty() {
            return;
        }
        self.notebook.edit(&id, f);
        self.save.start(TimerMode::SingleShot, SAVE_AFTER, || {
            let Some(l) = ledger() else { return };
            l.saved_note(l.notebook.save().is_ok());
        });
    }

    fn label(&self, f: impl FnOnce(&mut personal::Personal)) {
        self.edit(f);
        self.show_identity();
    }

    fn add_goal(&self, goal: Goal) {
        if !goal.text.trim().is_empty() {
            self.edit(|p| p.goals.push(Goal { created: sync::now(), ..goal }));
            self.show_goals();
        }
    }

    fn plan_quest(&self, id: i64) {
        let Some(e) = self.record() else { return };
        if self.notebook.get(&e.record.id()).goals.iter().any(|g| g.quest == Some(id)) {
            self.edit(|p| p.goals.retain(|g| g.quest != Some(id)));
            self.show_goals();
        } else if let Some(text) = view::quest_title(&e.record, id) {
            self.add_goal(Goal { kind: "Quest".into(), text, quest: Some(id), ..Default::default() });
        }
    }

    fn export(&self, result: std::io::Result<PathBuf>) {
        match result {
            Ok(path) => {
                self.message(&format!("Exported to {}", path.display()), true);
                self.exported.replace(path);
            }
            Err(e) => self.message(&format!("Export failed: {e}"), false),
        }
    }

    fn exports_dir(&self) -> PathBuf {
        self.data_dir.join("exports")
    }
}

fn apply_theme(view: &ui::LedgerWindow, t: &Theme) {
    engine::push_theme!(view.global::<ui::Theme>(), t);
}

/// Connects a view's callbacks to the module.
fn connect(g: &ui::Ledger) {
    fn on(f: impl FnOnce(&Ledger)) {
        if let Some(l) = ledger() {
            f(&l);
        }
    }
    fn pick(list: &[&str], i: i32) -> String {
        usize::try_from(i).ok().and_then(|i| list.get(i)).map_or(String::new(), |s| s.to_string())
    }
    g.set_version(env!("CARGO_PKG_VERSION").into());
    g.on_open(|| post(Event::Open));
    g.on_select(|id| on(|l| l.select(&id)));
    g.on_step(|by| on(|l| l.step(by)));
    g.on_refresh(|| on(|l| l.request(Request::Locate(l.folder()))));
    g.on_choose_folder(|| post(Event::ChooseFolder));
    g.on_find_automatically(|| on(|l| l.set_folder("")));
    g.on_filter_roster(|| on(|l| l.show_identity()));
    g.on_filter_items(|search| on(|l| l.show_items(&search)));
    g.on_show_quest(|id| {
        on(|l| {
            l.quest.set(id.into());
            l.show_goals();
        })
    });
    g.on_set_designation(|i| {
        on(|l| {
            l.label(|p| p.designation = pick(&DESIGNATIONS, i));
            l.window_view().iter().for_each(|v| v.global::<ui::Ledger>().set_designation(i));
        })
    });
    g.on_set_standing(|i| {
        on(|l| {
            l.label(|p| p.status = pick(&STATUSES, i));
            l.window_view().iter().for_each(|v| v.global::<ui::Ledger>().set_standing(i));
        })
    });
    g.on_set_ruleset(|i| {
        on(|l| {
            l.label(|p| p.ruleset = pick(&RULESETS, i - 1)); // 0 is "not set"
            l.window_view().iter().for_each(|v| v.global::<ui::Ledger>().set_ruleset(i));
        })
    });
    g.on_set_server(|t| on(|l| l.label(|p| p.server = t.trim().into())));
    g.on_add_goal(|kind, text| {
        on(|l| l.add_goal(Goal { kind: pick(&GOAL_KINDS, kind), text: text.trim().into(), ..Default::default() }))
    });
    g.on_plan_quest(|id| on(|l| l.plan_quest(id.into())));
    g.on_toggle_goal(|i| {
        on(|l| {
            l.edit(|p| p.goals.get_mut(i as usize).into_iter().for_each(|g| g.done = !g.done));
            l.show_goals();
        })
    });
    g.on_remove_goal(|i| {
        on(|l| {
            l.edit(|p| drop(((i as usize) < p.goals.len()).then(|| p.goals.remove(i as usize))));
            l.show_goals();
        })
    });
    g.on_set_session_notes(|t| on(|l| l.edit(|p| p.session_notes = t.into())));
    g.on_show_topic(|i| {
        on(|l| {
            l.topic.set((i as usize).min(TOPICS.len() - 1));
            l.show_personal();
        })
    });
    g.on_set_topic_text(|t| {
        on(|l| l.edit(|p| drop(p.journal.insert(TOPICS[l.topic.get()].0.into(), t.into()))));
    });
    g.on_export_character(|with_personal| {
        on(|l| {
            let Some(e) = l.record() else { return };
            let p = l.notebook.get(&e.record.id());
            l.export(export::character(&l.exports_dir(), &e.record, &p, with_personal));
        })
    });
    g.on_export_roster(|| {
        on(|l| {
            let all = l.sorted();
            let rows: Vec<_> = all.iter().map(|e| (&*e.record, l.notebook.get(&e.record.id()))).collect();
            l.export(export::roster(&l.exports_dir(), &rows));
        })
    });
    g.on_reveal_export(|| on(|l| dialog::reveal(&l.exported.borrow())));

    g.set_designations(strings(DESIGNATIONS));
    g.set_standings(strings(STATUSES));
    g.set_rulesets(strings(std::iter::once("Not set").chain(RULESETS)));
    g.set_goal_kinds(strings(GOAL_KINDS));
    g.set_topics(strings(TOPICS.map(|t| t.1)));
    g.set_topic_prompts(strings(TOPICS.map(|t| t.2)));
}

/// The Folio as the engine's host sees it.
pub struct Folio;

impl Module for Folio {
    fn data_folder(&self) -> &'static str {
        "folio"
    }
    fn prepare(&self, config: &Path) {
        migrate(config);
    }
    fn start(&self, services: Services) {
        start(|| services);
    }
    fn stop(&self) {
        stop();
    }
    fn tick(&self) {
        tick();
    }
    fn draw(&self) -> bool {
        draw()
    }
    fn resumed(&self) {
        check_now(); // a game may just have ended
    }
    fn refresh(&self, theme: &Theme, reloaded: bool) {
        refresh(theme, reloaded);
    }
    fn message(&self, value: usize) {
        handle(value);
    }
    fn open(&self) {
        handle(Event::Open as usize);
    }
    fn about(&self) {
        handle(Event::About as usize);
    }
}

/// Moves what Adventurer's Ledger, this application's earlier name, left beside
/// the configuration: its `ledger` folder becomes `folio`, and its sections in
/// the configuration are renamed. The old configuration is kept beside it.
fn migrate(config: &Path) {
    let (old, new) = (config.with_file_name("ledger"), config.with_file_name("folio"));
    if old.is_dir() && !new.exists() {
        match std::fs::rename(&old, &new) {
            Ok(()) => log!("folio: moved the Adventurer's Ledger data folder to {}", new.display()),
            Err(e) => log!("folio: could not move the Adventurer's Ledger data folder: {e}"),
        }
    }
    let Ok(text) = std::fs::read_to_string(config) else { return };
    let Some(renamed) = renamed_config(&text) else { return };
    let kept = config.with_extension("ledger.toml");
    // The first backup is the original; a later run must not replace it.
    let backup = if kept.exists() { Ok(0) } else { std::fs::copy(config, &kept) };
    let moved = backup.and_then(|_| std::fs::write(config, renamed));
    match moved {
        Ok(()) => log!("folio: configuration renamed from Adventurer's Ledger; the old one is {}", kept.display()),
        Err(e) => log!("folio: configuration not renamed: {e}"),
    }
}

/// The configuration with Adventurer's Ledger's names replaced, if it has any.
fn renamed_config(text: &str) -> Option<String> {
    let mut doc: toml_edit::DocumentMut = text.parse().ok()?;
    let mut changed = false;
    if !doc.contains_key("folio")
        && let Some(item) = doc.remove("ledger")
    {
        doc.insert("folio", item);
        changed = true;
    }
    if let Some(widgets) = doc.get_mut("widgets").and_then(|w| w.as_table_like_mut())
        && !widgets.contains_key("folio")
        && let Some(item) = widgets.remove("ledger")
    {
        widgets.insert("folio", item);
        changed = true;
    }
    // The old name in comments, such as the template's header.
    let rename = |line: &str| {
        line.replace("Adventurer's Ledger", "The Wayfarer's Folio")
            .replace("adventurers-ledger.log", "wayfarers-folio.log")
    };
    let text = doc.to_string();
    let renamed: Vec<String> =
        text.lines().map(|l| if l.trim_start().starts_with('#') { rename(l) } else { l.to_owned() }).collect();
    let renamed = renamed.join("\n") + if text.ends_with('\n') { "\n" } else { "" };
    (changed || renamed != text).then_some(renamed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ledger_configuration_is_renamed_and_keeps_its_values() {
        let old = "# Adventurer's Ledger configuration.\n# noted in adventurers-ledger.log.\n\n[appearance]\naccent = \"#ff0000\"\n\n[ledger]\ngame_folder = \"D:\\\\Games\" # mine\n\n[widgets.cpu]\nx = 1\n\n[widgets.ledger]\nenabled = true\nx = 40\ny = 80\n";
        let new = renamed_config(old).unwrap();
        assert!(new.starts_with("# The Wayfarer's Folio configuration.\n# noted in wayfarers-folio.log."), "{new}");
        let named = renamed_config(
            "[appearance]\n\n# Adventurer's Ledger\n[folio]\ngame_folder = \"C:\\\\Adventurer's Ledger\"\n",
        )
        .unwrap();
        assert!(
            named.contains("# The Wayfarer's Folio\n[folio]") && named.contains("Adventurer's Ledger\""),
            "values are untouched: {named}"
        );
        assert!(new.contains("[folio]\ngame_folder = \"D:\\\\Games\" # mine") && !new.contains("[ledger]"), "{new}");
        assert!(
            new.contains("[widgets.folio]\nenabled = true\nx = 40\ny = 80") && new.contains("[widgets.cpu]"),
            "{new}"
        );
        assert!(new.find("[folio]") < new.find("[widgets.cpu]"), "sections keep their order: {new}");
        assert_eq!(renamed_config(&new), None, "a renamed configuration is left alone");
    }

    #[test]
    fn data_folder_is_moved_once() {
        let dir = std::env::temp_dir().join(format!("folio-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ledger/characters")).unwrap();
        std::fs::write(dir.join("ledger/characters/a.json"), "{}").unwrap();
        std::fs::write(dir.join("config.toml"), "[ledger]\ngame_folder = \"\"\n").unwrap();
        migrate(&dir.join("config.toml"));
        assert!(dir.join("folio/characters/a.json").is_file() && !dir.join("ledger").exists());
        assert!(std::fs::read_to_string(dir.join("config.toml")).unwrap().contains("[folio]"));
        assert!(std::fs::read_to_string(dir.join("config.ledger.toml")).unwrap().contains("[ledger]"));
        // A later run finds nothing to move and leaves both alone.
        std::fs::create_dir_all(dir.join("ledger")).unwrap();
        migrate(&dir.join("config.toml"));
        assert!(dir.join("ledger").is_dir() && dir.join("folio/characters/a.json").is_file());
        // The original configuration stays the backup even if renaming runs again.
        std::fs::write(dir.join("config.toml"), "# Adventurer's Ledger configuration.\n[folio]\n").unwrap();
        migrate(&dir.join("config.toml"));
        assert!(std::fs::read_to_string(dir.join("config.ledger.toml")).unwrap().contains("[ledger]"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
