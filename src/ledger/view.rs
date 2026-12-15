//! Builds what the Ledger's views display from a record. Pure: a record goes
//! in, view values come out. Anything the game did not record shows as unknown.

use super::data::{Moment, Record, Table};
use super::personal::{Goal, Personal};
use super::sync::Entry;
use super::text::{self, Rgb, money, plain, unknown};
use super::{icons, layouts};
use crate::ui;
use serde_json::Value;
use slint::{Color, Model, ModelRc, SharedString, VecModel};
use std::collections::{BTreeMap, HashSet};

/// Addon data format these views were written for.
const KNOWN_SCHEMA: i64 = 1;
const HISTORY_ROWS: usize = 40;

pub fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

pub fn strings<S: AsRef<str>>(items: impl IntoIterator<Item = S>) -> ModelRc<SharedString> {
    model(items.into_iter().map(|s| s.as_ref().into()).collect())
}

fn colour((r, g, b): Rgb) -> Color {
    Color::from_rgb_u8(r, g, b)
}

fn or_unknown(v: Option<String>) -> SharedString {
    v.unwrap_or_else(unknown).into()
}

fn join(parts: &[Option<String>], with: &str) -> String {
    parts.iter().flatten().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(with)
}

/// How a character's record relates to the game's file right now.
pub struct Freshness<'a> {
    pub current: bool,
    /// When the record was last known to match the file, if this session.
    pub confirmed: Option<i64>,
    pub problem: Option<&'a String>,
    /// Last check of the game's files, 0 if there was none yet.
    pub checked: i64,
    pub now: i64,
}

impl Freshness<'_> {
    fn sync(&self, r: &Record) -> String {
        let at = self.confirmed.unwrap_or(r.imported);
        format!("{} {}", if self.current { "Synced" } else { "Last synced" }, text::ago(at, self.now))
    }

    fn notice(&self, r: &Record) -> String {
        if let Some(p) = self.problem {
            return format!("Could not update from the game: {p}. Showing the last good record.");
        }
        if self.checked > 0 && !self.current {
            return "The game's file for this character was not found. Showing the last good record.".into();
        }
        match r.data.int("schema") {
            Some(KNOWN_SCHEMA) => String::new(),
            _ => "The addon saved this in a format this version has not been checked against. Details may be missing."
                .into(),
        }
    }
}

// --- Identity and roster --------------------------------------------------

pub fn title(r: &Record) -> String {
    let c = r.character();
    let level = c.int("level").map(|l| format!("Level {l}"));
    join(&[level, c.text("race").map(Into::into), c.text("class").map(Into::into)], " ")
}

fn place(c: &Value) -> String {
    join(&[c.text("subzone").map(Into::into), c.text("zone").map(Into::into)], ", ")
}

pub fn identity(r: &Record, fresh: &Freshness) -> ui::Identity {
    let c = r.character();
    let (xp, max) = (c.num("xp"), c.num("xpMax").filter(|m| *m > 0.0));
    let fraction = |v: Option<f64>| v.zip(max).map_or(0.0, |(v, m)| (v / m) as f32);
    let rested = c.num("rested").filter(|r| *r > 0.0);
    let quests = r.data.at("quests").map(Table::entries);
    let ready = quests.iter().flatten().filter(|q| q.flag("complete") == Some(true)).count();
    let faction = c.text("faction").unwrap_or("Unknown faction");
    ui::Identity {
        id: r.id().into(),
        name: r.full_name().into(),
        detail: title(r).into(),
        mark: text::initial(c.text("class").unwrap_or("?")).into(),
        class_color: colour(text::class(c.text("classFile").unwrap_or_default())),
        faction: faction.into(),
        faction_color: colour(text::faction(faction)),
        place: or_unknown(Some(place(c)).filter(|p| !p.is_empty())),
        gold: or_unknown(c.int("money").map(money)),
        xp: fraction(xp),
        rested: fraction(xp.zip(rested).map(|(x, r)| x + r)),
        xp_text: or_unknown(
            xp.zip(max).map(|(x, m)| format!("{} / {} XP", text::grouped(x as i64), text::grouped(m as i64))),
        ),
        rested_text: match (c.num("rested"), max) {
            (Some(r), Some(m)) if r > 0.0 => {
                format!("{} rested XP, {:.0}% of a level", text::grouped(r as i64), r / m * 100.0)
            }
            (Some(_), _) => "No rested XP".into(),
            (None, _) => "Rested XP was not recorded".into(),
        }
        .into(),
        quests: match quests {
            None => "Quest log not recorded".into(),
            Some(q) if ready > 0 => format!("{}, {ready} ready to turn in", text::plural(q.len(), "quest", "quests")),
            Some(q) => text::plural(q.len(), "active quest", "active quests"),
        }
        .into(),
        sync: fresh.sync(r).into(),
        captured: format!("Game data from {}", text::moment(r.captured, fresh.now)).into(),
        notice: fresh.notice(r).into(),
    }
}

pub fn roster_entry(r: &Record, p: &Personal, fresh: &Freshness) -> ui::RosterEntry {
    let who = identity(r, fresh);
    let set = |s: &String| (!s.is_empty()).then(|| s.clone());
    ui::RosterEntry {
        tags: join(&[set(&p.designation), set(&p.status), set(&p.server)], " · ").into(),
        dim: p.status == "Parked" || p.status == "Retired",
        alert: !who.notice.is_empty(),
        id: who.id,
        name: who.name,
        detail: who.detail,
        place: who.place,
        sync: who.sync,
        mark: who.mark,
        class_color: who.class_color,
        faction_color: who.faction_color,
    }
}

/// Server and ruleset as one label. Characters are only ever grouped by this,
/// never by the game's folders.
pub fn realm(p: &Personal) -> String {
    let set = |s: &String| (!s.trim().is_empty()).then(|| s.trim().to_owned());
    Some(join(&[set(&p.server), set(&p.ruleset)], " · ")).filter(|s| !s.is_empty()).unwrap_or("Unassigned".into())
}

// --- Overview -------------------------------------------------------------

fn fact(label: &str, value: Option<String>) -> ui::Fact {
    ui::Fact { label: label.into(), value: or_unknown(value), note: "".into() }
}

fn facts(title: &str, note: &str, facts: Vec<ui::Fact>) -> ui::FactGroup {
    ui::FactGroup { title: title.into(), note: note.into(), facts: model(facts) }
}

fn percent(v: Option<f64>) -> Option<String> {
    v.map(|v| format!("{}%", text::decimal(v)))
}

fn range(v: Option<&Value>) -> Option<String> {
    let v = v?;
    Some(format!("{} – {}", text::decimal(v.num("min")?.floor()), text::decimal(v.num("max")?.ceil())))
}

/// One figure if every school agrees, otherwise the highest ones by name.
fn by_school(v: Option<&Value>, show: impl Fn(f64) -> String) -> Option<String> {
    let schools: Vec<(&String, f64)> = v?.as_object()?.iter().filter_map(|(k, v)| Some((k, v.as_f64()?))).collect();
    let top = schools.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
    if schools.is_empty() {
        None
    } else if schools.iter().all(|s| s.1 == top) {
        Some(show(top))
    } else {
        let names: Vec<_> = schools.iter().filter(|s| s.1 == top).map(|s| text::capital(s.0)).collect();
        Some(format!("{} ({})", show(top), names.join(", ")))
    }
}

pub fn overview(r: &Record) -> Vec<ui::FactGroup> {
    let c = r.character();
    let stats = c.at("stats").unwrap_or(&Value::Null);
    let gear = gear_stats(&r.data);
    let text_of = |key| c.text(key).map(Into::into);
    let spot = c.at("map").and_then(|m| {
        Some(format!("{} {:.1}, {:.1}", m.text("name").unwrap_or_default(), m.num("x")?, m.num("y")?).trim().to_owned())
    });
    let rank = c.at("pvpRank").and_then(|p| {
        let n = p.int("rank")?;
        Some(p.text("title").map_or(format!("Rank {n}"), |t| format!("{t} (rank {n})")))
    });
    let mut person = vec![
        fact("Race", text_of("race")),
        fact("Class", text_of("class")),
        fact("Sex", c.text("sex").map(text::capital)),
        fact("Zone", text_of("zone")),
        fact("Coordinates", spot),
        fact("PvP rank", rank),
    ];
    for cur in currencies(&r.data) {
        person.push(fact(cur.text("name").unwrap_or("Currency"), cur.int("quantity").map(text::grouped)));
    }
    let whole = |key| stats.num(key).map(text::decimal);
    let attributes = ["strength", "agility", "stamina", "intellect", "spirit"].map(|key| {
        let from_gear = gear.get(&text::capital(key));
        ui::Fact {
            note: from_gear.map_or(String::new(), |g| format!("{} from gear", text::decimal(*g))).into(),
            ..fact(&text::capital(key), whole(key))
        }
    });
    let power = stats.text("powerType").map_or("Power".into(), |p| text::capital(&p.to_lowercase()));
    let mut vital = vec![fact("Health", whole("healthMax")), fact(&power, whole("powerMax"))];
    vital.extend(attributes);
    vec![facts("Attributes", "", vital), facts("Adventurer", "", person)]
}

/// Keyed by currency id rather than a plain list.
fn currencies(data: &Value) -> Vec<&Value> {
    data.at("currencies").map(Table::entries).unwrap_or_default()
}

pub fn combat(r: &Record) -> Vec<ui::FactGroup> {
    let s = r.character().at("stats").unwrap_or(&Value::Null);
    let whole = |key| s.num(key).map(text::decimal);
    let pc = |key| percent(s.num(key));
    let seconds = |key| s.num(key).filter(|v| *v > 0.0).map(|v| format!("{v:.2} s"));
    let regen = |key| s.at("manaRegen").and_then(|m| m.num(key)).map(|v| format!("{} / s", text::decimal(v)));
    let mut melee = vec![
        fact("Attack power", whole("attackPower")),
        fact("Damage", range(s.at("meleeDamage"))),
        fact("Speed", seconds("meleeSpeed")),
        fact("Critical chance", pc("meleeCrit")),
        fact("Hit", pc("meleeHit")),
        fact("Haste", pc("meleeHaste")),
        fact("Expertise", whole("expertise")),
    ];
    if s.at("rangedDamage").is_some() || s.num("rangedAttackPower").is_some_and(|v| v > 0.0) {
        melee.extend([
            fact("Ranged attack power", whole("rangedAttackPower")),
            fact("Ranged damage", range(s.at("rangedDamage"))),
            fact("Ranged speed", seconds("rangedSpeed")),
            fact("Ranged critical chance", pc("rangedCrit")),
        ]);
    }
    let mut defence = vec![
        fact("Armor", whole("armor")),
        fact("Dodge", pc("dodge")),
        fact("Parry", pc("parry")),
        fact("Block", pc("block")),
    ];
    let schools = s.at("resistances").and_then(Value::as_object);
    for (school, v) in schools.into_iter().flatten().filter(|(_, v)| v.as_f64().is_some_and(|v| v != 0.0)) {
        defence.push(fact(&format!("{} resistance", text::capital(school)), v.as_f64().map(text::decimal)));
    }
    let spells = vec![
        fact("Spell damage", by_school(s.at("spellDamage"), text::decimal)),
        fact("Healing", whole("healing")),
        fact("Critical chance", by_school(s.at("spellCrit"), |v| format!("{}%", text::decimal(v)))),
        fact("Hit", pc("spellHit")),
        fact("Haste", pc("spellHaste")),
        fact("Mana regeneration", regen("base")),
        fact("Regeneration while casting", regen("casting")),
    ];
    let (melee, spells) = (facts("Weapons", "", melee), facts("Spells", "", spells));
    let defence = facts("Defense", "", defence);
    if s.text("powerType") == Some("MANA") { vec![spells, defence, melee] } else { vec![melee, defence, spells] }
}

/// Recorded statistics are whatever applied at that moment.
pub fn stats_note(r: &Record) -> String {
    let c = r.character();
    let mut active: Vec<&str> = c.list("buffs").iter().filter_map(|b| b.text("name")).collect();
    active.extend(c.at("stats").and_then(|s| s.at("form")).and_then(|f| f.text("name")));
    if active.is_empty() {
        return String::new();
    }
    format!("{}.\nThe statistics on this page include these temporary effects.", active.join(", "))
}

pub fn progress(history: &[Moment], now: i64) -> Vec<ui::HistoryRow> {
    let mut rows = Vec::new();
    let mut add = |at: i64, what: String, c: Rgb| {
        rows.push(ui::HistoryRow { when: text::moment(at, now).into(), text: what.into(), color: colour(c) });
    };
    for (a, b) in history.iter().zip(history.iter().skip(1)).rev() {
        if let (Some(x), Some(y)) = (a.level, b.level)
            && y != x
        {
            add(b.captured, format!("Reached level {y}"), text::GOLD);
        }
        for (name, rank) in &b.professions {
            match a.professions.get(name) {
                Some(old) if old != rank => add(b.captured, format!("{name} {old} → {rank}"), text::TEXT),
                None => add(b.captured, format!("Learned {name}"), text::TEXT),
                _ => {}
            }
        }
        if let (Some(x), Some(y)) = (a.quests_completed, b.quests_completed)
            && y > x
        {
            add(b.captured, format!("Completed {}", text::plural((y - x) as usize, "quest", "quests")), text::TEXT);
        }
        if let (Some(x), Some(y)) = (a.money, b.money)
            && y != x
        {
            let (verb, by) = if y > x { ("Gained", y - x) } else { ("Spent", x - y) };
            add(b.captured, format!("{verb} {}", money(by)), text::MUTED);
        }
    }
    if let Some(first) = history.first() {
        let level = first.level.map_or(String::new(), |l| format!(" at level {l}"));
        add(first.captured, format!("First recorded{level}"), text::MUTED);
    }
    rows.truncate(HISTORY_ROWS);
    rows
}

// --- Items ----------------------------------------------------------------

/// Sums of the items' own attributes, by name.
fn gear_stats(data: &Value) -> BTreeMap<String, f64> {
    let mut sums = BTreeMap::new();
    for stats in data.list("equipment").iter().filter_map(|i| i.at("stats")?.as_object()) {
        // An item may state one attribute under two keys, as with resistances.
        let own: BTreeMap<_, _> = stats.iter().filter_map(|(k, v)| Some((text::item_stat(k), v.as_f64()?))).collect();
        own.into_iter().for_each(|(name, v)| *sums.entry(name).or_insert(0.0) += v);
    }
    sums
}

pub fn gear_totals(r: &Record) -> Vec<ui::Fact> {
    // Damage per second belongs to one weapon; a sum would mean nothing.
    let sums = gear_stats(&r.data).into_iter().filter(|(k, _)| k != "Damage per second");
    let mut rows: Vec<_> = sums.map(|(k, v)| fact(&k, Some(text::decimal(v)))).collect();
    rows.sort_by_key(|f| (f.label.ends_with("resistance"), f.label.clone()));
    rows
}

fn tip(text: impl Into<SharedString>, c: Rgb) -> ui::TipLine {
    ui::TipLine { text: text.into(), color: colour(c) }
}

fn item_tip(i: &Value) -> Vec<ui::TipLine> {
    let colours = i.list("tipColors");
    let mut lines: Vec<ui::TipLine> = i
        .list("tooltip")
        .iter()
        .enumerate()
        .filter_map(|(n, l)| {
            let (line, own) = plain(l.as_str()?);
            let given = colours.get(n).and_then(|c| text::hex(c.as_str()?)).filter(|c| *c != (255, 255, 255));
            (!line.is_empty()).then(|| tip(line, own.or(given).unwrap_or(text::TEXT)))
        })
        .collect();
    if lines.is_empty() {
        // Ordinary goods are stored without a tooltip.
        let kind = join(&[i.text("type").map(Into::into), i.text("subType").map(Into::into)], " · ");
        lines.push(tip(kind, text::TEXT));
        if i.flag("bound") == Some(true) {
            lines.push(tip("Soulbound", text::TEXT));
        }
        if let Some(l) = i.int("reqLevel") {
            lines.push(tip(format!("Requires Level {l}"), text::TEXT));
        }
    }
    if let Some(l) = i.int("ilvl") {
        lines.push(tip(format!("Item level {l}"), text::MUTED));
    }
    if i.int("enchantId").is_some() {
        lines.push(tip("Enchanted", (0x3f, 0xe0, 0x3a)));
    }
    lines
}

fn item(i: &Value, meta: String, count: i64) -> ui::ItemView {
    let name = i.text("name").unwrap_or("Unknown item");
    ui::ItemView {
        name: name.into(),
        icon: icons::path(icons::item(i)),
        mark: text::initial(name).into(),
        color: colour(text::quality(i.int("quality").unwrap_or(1))),
        count: if count > 1 { text::grouped(count) } else { String::new() }.into(),
        meta: meta.into(),
        wear: 1.0,
        tip: model(item_tip(i)),
        ..Default::default()
    }
}

/// The character sheet's slots, filled or empty.
pub fn worn(r: &Record, slots: &[(i64, &str)]) -> Vec<ui::ItemView> {
    let equipment = r.data.list("equipment");
    let view = |(slot, label): &(i64, &str)| {
        let Some(i) = equipment.iter().find(|i| i.int("slot") == Some(*slot)) else {
            return ui::ItemView {
                slot: (*label).into(),
                icon: icons::path(icons::slot(label)),
                empty: true,
                ..Default::default()
            };
        };
        let enchanted = i.int("enchantId").map(|_| "Enchanted".into());
        let level = i.int("ilvl").map(|l| format!("ilvl {l}"));
        let mut v = item(i, join(&[Some((*label).into()), level, enchanted], " · "), 1);
        v.slot = (*label).into();
        if let [now, max] = i.list("durability").iter().filter_map(|d| d.as_f64()).collect::<Vec<_>>()[..]
            && max > 0.0
        {
            v.wear = (now / max) as f32;
            v.wear_text = format!("{now}/{max}").into();
        }
        v
    };
    slots.iter().map(view).collect()
}

pub fn gear_note(r: &Record) -> String {
    let Some(equipment) = r.data.at("equipment").map(Table::entries) else { return "Not recorded".into() };
    // Shirts and tabards have no effect, so their item level would mislead.
    let levels: Vec<f64> =
        equipment.iter().filter(|i| !matches!(i.int("slot"), Some(4 | 19))).filter_map(|i| i.num("ilvl")).collect();
    let mean = levels.iter().sum::<f64>() / levels.len().max(1) as f64;
    format!("{}, average item level {}", text::plural(equipment.len(), "item", "items"), text::decimal(mean))
}

pub fn gear_history(history: &[Moment], now: i64) -> Vec<ui::HistoryRow> {
    let mut rows = Vec::new();
    for (a, b) in history.iter().zip(history.iter().skip(1)).rev() {
        let (Some(old), Some(new)) = (&a.equipment, &b.equipment) else { continue };
        let slots: std::collections::BTreeSet<i64> = old.iter().chain(new).map(|w| w.slot).collect();
        for slot in slots {
            let at = |set: &[super::data::Worn]| set.iter().find(|w| w.slot == slot).cloned();
            let (was, is) = (at(old), at(new));
            let change = match (&was, &is) {
                (Some(x), Some(y)) if x.id == y.id && x.name == y.name => continue,
                (Some(x), Some(y)) => format!("{}: {} replaced {}", text::slot(slot), y.name, x.name),
                (None, Some(y)) => format!("{}: {}", text::slot(slot), y.name),
                (Some(x), None) => format!("{}: {} removed", text::slot(slot), x.name),
                (None, None) => continue,
            };
            let c = is.map_or(text::MUTED, |w| text::quality(w.quality));
            let when = text::moment(b.captured, now).into();
            rows.push(ui::HistoryRow { when, text: change.into(), color: colour(c) });
        }
    }
    rows.truncate(HISTORY_ROWS);
    rows
}

pub struct ItemQuery {
    /// 0 bags, 1 all items combined, 2 crafting materials.
    pub view: i32,
    /// Index into [`item_kinds`]; 0 is everything.
    pub kind: i32,
    pub search: String,
}

pub fn item_kinds(r: &Record) -> Vec<String> {
    let bags = r.data.list("bags");
    let kinds: std::collections::BTreeSet<String> =
        bags.iter().flat_map(|b| b.list("items")).filter_map(|i| i.text("type").map(Into::into)).collect();
    std::iter::once("All categories".to_owned()).chain(kinds).collect()
}

fn group(title: &str, note: String, items: Vec<ui::ItemView>) -> ui::ItemGroup {
    ui::ItemGroup { title: title.into(), note: note.into(), items: model(items) }
}

pub fn inventory(r: &Record, q: &ItemQuery) -> Vec<ui::ItemGroup> {
    let kinds = item_kinds(r);
    let kind = kinds.get(q.kind as usize).filter(|_| q.kind > 0);
    let needle = q.search.trim().to_lowercase();
    let matches = |i: &&Value| {
        let found =
            ["name", "type", "subType"].iter().filter_map(|k| i.text(k)).any(|t| t.to_lowercase().contains(&needle));
        found && kind.is_none_or(|k| i.text("type") == Some(k))
    };
    let filtering = kind.is_some() || !needle.is_empty();
    let bags = r.data.list("bags");
    if q.view == 0 {
        let show = |b: &&Value| {
            let items: Vec<_> = b.list("items").into_iter().filter(matches).collect();
            let used = b.int("size").zip(b.int("free")).map(|(s, f)| format!("{} of {s} slots used", s - f));
            let views = items.iter().map(|i| item(i, kind_of(i), i.int("count").unwrap_or(1))).collect();
            (!(filtering && items.is_empty()))
                .then(|| group(b.text("name").unwrap_or("Bag"), used.unwrap_or_default(), views))
        };
        return bags.iter().filter_map(show).collect();
    }
    // The same item in several stacks or bags becomes one line.
    type Stacks<'a> = BTreeMap<(i64, String), (&'a Value, i64)>;
    let mut totals: BTreeMap<String, Stacks> = BTreeMap::new();
    for i in bags.iter().flat_map(|b| b.list("items")).filter(matches) {
        let materials = q.view == 2;
        if materials && i.text("type") != Some("Trade Goods") {
            continue;
        }
        let section = i.text(if materials { "subType" } else { "type" }).unwrap_or("Other");
        let key = (i.int("id").unwrap_or(0), i.text("name").unwrap_or_default().to_owned());
        totals.entry(section.into()).or_default().entry(key).or_insert((i, 0)).1 += i.int("count").unwrap_or(1);
    }
    let sections = totals.into_iter().map(|(title, items)| {
        let mut items: Vec<_> = items.into_iter().map(|((_, name), (i, n))| (name, i, n)).collect();
        items.sort_by(|a, b| b.1.int("quality").cmp(&a.1.int("quality")).then(a.0.cmp(&b.0)));
        let total: i64 = items.iter().map(|i| i.2).sum();
        let views = items.iter().map(|(_, i, n)| item(i, kind_of(i), *n)).collect();
        group(&title, format!("{} in total", text::grouped(total)), views)
    });
    sections.collect()
}

fn kind_of(i: &Value) -> String {
    let wearable = matches!(i.text("type"), Some("Armor" | "Weapon"));
    let level = i.int("ilvl").filter(|_| wearable).map(|l| format!("ilvl {l}"));
    let kind = i.text("subType").filter(|s| *s != "Other").or(i.text("type")).map(Into::into);
    join(&[kind, level], " · ")
}

pub fn item_summary(r: &Record) -> String {
    let Some(bags) = r.data.at("bags").map(Table::entries) else { return "Bags were not recorded.".into() };
    let sum = |key| bags.iter().filter_map(|b| b.int(key)).sum::<i64>();
    let (size, free) = (sum("size"), sum("free"));
    format!("{} bags, {} of {size} slots free. The bank is not recorded.", bags.len(), free)
}

// --- Talents and spells ---------------------------------------------------

/// The class's talent trees, then the legacy ones. A tree whose layout is
/// bundled shows every talent in place; otherwise only the learned ones.
pub fn talents(r: &Record) -> (Vec<ui::TalentTree>, Vec<ui::TalentTree>) {
    let Some(t) = r.data.at("talents") else { return Default::default() };
    let class = r.character().text("class").unwrap_or_default();
    let points = |n: Option<i64>, unspent: Option<i64>| {
        let spare = unspent.filter(|u| *u > 0).map(|u| format!("{u} unspent"));
        join(&[n.map(|n| n.to_string()), spare], " · ")
    };
    let mut main = Vec::new();
    for tree in t.list("class") {
        let chosen = tree.list("talents");
        for g in tree.list("groups") {
            let name = g.text("name").unwrap_or("Talents");
            let mine: Vec<&Value> = chosen.iter().filter(|x| x.text("group") == Some(name)).copied().collect();
            let spent = g.int("spent").unwrap_or(0);
            let mut view = match layouts::find(class, name) {
                Some(layout) => laid_out(layout, &mine, spent),
                None => learned_only(&mine),
            };
            view.title = name.into();
            view.spent = points(g.int("spent"), tree.int("unspent")).into();
            main.push(view);
        }
    }
    let mut legacy = Vec::new();
    for tree in t.list("legacy") {
        let mut view = learned_only(&tree.list("talents"));
        view.title = tree.text("label").unwrap_or("Tree").into();
        view.spent = points(tree.int("spent"), tree.int("unspent")).into();
        legacy.push(view);
    }
    (main, legacy)
}

/// Whether every class tree shown has its layout; if not, say so once.
pub fn talent_note(r: &Record, trees: &[ui::TalentTree]) -> String {
    let class = r.character().text("class").unwrap_or("this class");
    let missing = trees.iter().any(|t| layouts::find(class, &t.title).is_none());
    if trees.is_empty() {
        "Talents were not recorded.".into()
    } else if missing {
        format!("Showing learned talents. The full {class} trees are not in the Folio yet.")
    } else {
        String::new()
    }
}

fn talent_rank(t: &Value) -> (i64, Option<i64>) {
    (t.int("rank").unwrap_or(0), t.int("maxRank"))
}

/// The tooltip describes the current rank; the generic text may disagree with
/// it. The tooltip leads, and a differing generic text follows.
fn talent_tip(t: &Value) -> Vec<ui::TipLine> {
    let said: Vec<String> = t.list("tip").iter().filter_map(|l| Some(plain(l.as_str()?).0)).collect();
    let current = said.iter().filter(|l| *l != "Passive").cloned().collect::<Vec<_>>().join("\n");
    let base = t.text("text").map(|s| plain(s).0).unwrap_or_default();
    let differs = !current.is_empty() && !base.is_empty() && !current.contains(&base);
    let mut lines = Vec::new();
    match talent_rank(t) {
        (r, Some(m)) => lines.push(tip(format!("Rank {r}/{m}"), text::TEXT)),
        (r, None) if r > 0 => lines.push(tip(format!("Rank {r}"), text::TEXT)),
        _ => {}
    }
    lines.push(tip(if current.is_empty() { base.clone() } else { current }, text::GOLD));
    if differs {
        lines.push(tip(format!("General description: {base}"), text::MUTED));
    }
    lines
}

fn node(name: &str, text: &str, rank: i64, ranks: Option<i64>, state: i32, at: (i64, i64)) -> ui::TalentNode {
    ui::TalentNode {
        name: name.into(),
        icon: icons::path(icons::spell(name, text)),
        tint: colour(icons::school(name, text)),
        rank: match ranks {
            Some(m) => format!("{rank}/{m}"),
            None => rank.to_string(),
        }
        .into(),
        state,
        row: at.0 as i32,
        col: at.1 as i32,
        tip: Default::default(),
    }
}

/// Learned talents in reading order, four to a row.
fn learned_only(mine: &[&Value]) -> ui::TalentTree {
    let nodes: Vec<_> = mine
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let name = t.text("name").unwrap_or("Unknown talent");
            let (rank, ranks) = talent_rank(t);
            let full = ranks.is_none_or(|m| rank >= m);
            let mut n = node(
                name,
                t.text("text").unwrap_or_default(),
                rank,
                ranks,
                if full { 3 } else { 2 },
                (i as i64 / 4, i as i64 % 4),
            );
            n.tip = model(talent_tip(t));
            n
        })
        .collect();
    ui::TalentTree { rows: nodes.len().div_ceil(4) as i32, nodes: model(nodes), ..Default::default() }
}

fn learned<'a>(mine: &[&'a Value], l: &layouts::Talent) -> Option<&'a Value> {
    let name = l.name.as_deref()?;
    mine.iter().copied().find(|t| t.text("name").is_some_and(|n| n.eq_ignore_ascii_case(name)))
}

/// Every talent of the layout in place. A learned talent the layout does not
/// name (a slot not identified yet, or a tree the game has changed) is kept,
/// in rows below.
fn laid_out(layout: &layouts::Tree, mine: &[&Value], spent: i64) -> ui::TalentTree {
    let ranks = |l: &layouts::Talent| l.ranks.or_else(|| learned(mine, l).and_then(|t| talent_rank(t).1));
    let full = |l: &layouts::Talent| learned(mine, l).is_some_and(|t| ranks(l).is_none_or(|m| talent_rank(t).0 >= m));
    let red = (0xff, 0x5f, 0x5f);
    let mut nodes = Vec::new();
    let mut links = Vec::new();
    for l in &layout.talents {
        let got = learned(mine, l);
        let max = ranks(l);
        let rank = got.map_or(0, |t| talent_rank(t).0);
        let before = l.needs.and_then(|at| layout.at(at));
        let open = spent >= l.points && before.is_none_or(full);
        let state = if full(l) {
            3
        } else if rank > 0 {
            2
        } else if open {
            1
        } else {
            0
        };
        let name = l.name.as_deref().unwrap_or("Unidentified talent");
        let text = got.and_then(|t| t.text("text")).unwrap_or_default();
        let mut n = node(name, text, rank, max, state, (l.row, l.col));
        if max.is_none() {
            n.rank = Default::default();
        }
        if let Some(icon) = l.icon.as_deref().filter(|i| icons::exists(i)) {
            n.icon = icons::path(icon);
        }
        let mut lines = match (got, max) {
            (Some(t), _) => talent_tip(t),
            (None, Some(m)) => vec![tip(format!("Rank 0/{m}"), text::TEXT)],
            (None, None) => vec![tip("Not identified yet. The game names only learned talents.", text::MUTED)],
        };
        if state == 0 {
            if spent < l.points {
                lines.push(tip(format!("Requires {} points in {}", l.points, layout.name), red));
            }
            if let Some(b) = before.filter(|b| !full(b)) {
                let what = b.name.as_deref().unwrap_or("the talent linked to it");
                lines.push(tip(
                    match ranks(b) {
                        Some(r) => format!("Requires {r} points in {what}"),
                        None => format!("Requires full rank in {what}"),
                    },
                    red,
                ));
            }
        } else if got.is_none() && max.is_some() {
            lines.push(tip("Not learned", text::MUTED));
        }
        n.tip = model(lines);
        nodes.push(n);
        if let Some(b) = before {
            links.push(ui::TalentLink {
                from_row: b.row as i32,
                from_col: b.col as i32,
                to_row: l.row as i32,
                to_col: l.col as i32,
                lit: full(b),
            });
        }
    }
    let mut rows = layout.talents.iter().map(|t| t.row + 1).max().unwrap_or(1) as i32;
    let placed = |t: &Value| layout.talents.iter().any(|l| learned(mine, l).is_some_and(|x| std::ptr::eq(x, t)));
    let extra: Vec<&Value> = mine.iter().copied().filter(|t| !placed(t)).collect();
    if !extra.is_empty() {
        let more = learned_only(&extra);
        nodes.extend(more.nodes.iter().map(|mut n| {
            n.row += rows;
            n
        }));
        rows += more.rows;
    }
    ui::TalentTree { rows, nodes: model(nodes), links: model(links), ..Default::default() }
}

/// What a spell is for, judged from its description; the game records no
/// spellbook tabs.
fn spell_category(name: &str, text: &str) -> usize {
    let text = text.to_lowercase();
    let says = |w: &[&str]| w.iter().any(|w| text.contains(w));
    let buff =
        name.ends_with("Stance") || name.contains("Shout") || name.contains("Power Word") || name == "Inner Fire";
    let harms =
        deals_damage(&text) || says(&["weapon damage", "an attack", "attacks"]) || matches!(name, "Attack" | "Shoot");
    let mends = text.starts_with("heals") || text.starts_with("restores") || name.contains("Heal");
    if mends || (!harms && says(&["heals", "restores", "back to life", "regenerat"])) {
        1
    } else if buff {
        2
    } else if harms {
        0
    } else if says(&["increas", "absorb", "armor", "reduc", "stamina", "spirit", "decreas"]) {
        2
    } else {
        3
    }
}

/// "causes 20 Shadow damage", "for 6 damage": an amount just before the word,
/// unlike "damage taken" or "any damage will break the effect".
fn deals_damage(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.iter().enumerate().any(|(i, w)| {
        let amount = |j: usize| words[j].starts_with(|c: char| c.is_ascii_digit());
        // "20 damage" or "20 Shadow damage".
        w.starts_with("damage") && ((i >= 1 && amount(i - 1)) || (i >= 2 && amount(i - 2)))
    })
}

pub fn spells(r: &Record) -> Vec<ui::SpellGroup> {
    let Some(all) = r.data.at("spellbook").and_then(|s| s.at("spells")?.as_object()) else { return Vec::new() };
    let number = |s: &Value| {
        let digits: String = s.text("rank").unwrap_or_default().chars().filter(char::is_ascii_digit).collect();
        digits.parse::<i64>().unwrap_or(0)
    };
    let mut by_name: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
    for s in all.values() {
        by_name.entry(s.text("name").unwrap_or("Unknown spell")).or_default().push(s);
    }
    let mut sections = [
        ("Damage", Vec::new()),
        ("Healing", Vec::new()),
        ("Buffs and debuffs", Vec::new()),
        ("Utility", Vec::new()),
        ("Racial", Vec::new()),
        ("Passive", Vec::new()),
    ];
    for (name, mut ranks) in by_name {
        ranks.sort_by_key(|s| std::cmp::Reverse(number(s)));
        let (best, older) = (ranks[0], &ranks[1..]);
        let label = best.text("rank").unwrap_or_default();
        let description = plain(best.text("text").unwrap_or_default()).0;
        let section = if label.starts_with("Racial") {
            4
        } else if best.flag("passive") == Some(true) {
            5
        } else {
            spell_category(name, &description)
        };
        let meta = spell_meta(best);
        let mut tip_lines = Vec::new();
        if number(best) > 0 {
            tip_lines.push(tip(label, text::TEXT));
        }
        if !meta.is_empty() {
            tip_lines.push(tip(meta.clone(), text::MUTED));
        }
        tip_lines.push(tip(description.clone(), text::GOLD));
        for s in older {
            tip_lines.push(tip(s.text("rank").unwrap_or("Other version"), text::TEXT));
            tip_lines.push(tip(plain(s.text("text").unwrap_or_default()).0, text::MUTED));
        }
        sections[section].1.push(ui::SpellView {
            name: name.into(),
            icon: icons::path(icons::spell(name, &description)),
            tint: colour(icons::school(name, &description)),
            rank: if number(best) > 0 { label } else { "" }.into(),
            meta: meta.into(),
            tip: model(tip_lines),
        });
    }
    let filled = sections.into_iter().filter(|s| !s.1.is_empty());
    filled.map(|(title, spells)| ui::SpellGroup { title: title.into(), spells: model(spells) }).collect()
}

fn spell_meta(s: &Value) -> String {
    if s.flag("passive") == Some(true) {
        return String::new();
    }
    let cost = s.int("cost").filter(|c| *c > 0).map(|c| {
        let kind = match s.int("costType") {
            None | Some(0) => "mana",
            Some(1) => "rage",
            Some(2) => "focus",
            Some(3) => "energy",
            _ => "power",
        };
        format!("{} {kind}", text::grouped(c))
    });
    let time = |ms: f64| match ms / 1000.0 {
        s if s >= 60.0 => format!("{} min", text::decimal(s / 60.0)),
        s => format!("{} sec", text::decimal(s)),
    };
    let cast = s.num("castTime").map(|t| if t > 0.0 { format!("{} cast", time(t)) } else { "Instant".into() });
    let cooldown = s.num("cooldown").filter(|c| *c > 0.0).map(|c| format!("{} cooldown", time(c)));
    join(&[cost, cast, cooldown], " · ")
}

/// The spellbook is recorded on its own schedule.
pub fn spell_note(r: &Record, now: i64) -> String {
    match r.data.at("spellbook").map(|s| s.int("updated")) {
        None => "The spellbook was not recorded.".into(),
        Some(Some(t)) if (t - r.captured).abs() > 60 => {
            format!("The spellbook was last recorded {}.", text::moment(t, now))
        }
        _ => String::new(),
    }
}

// --- Professions, reputation ----------------------------------------------

pub fn skills(r: &Record) -> Vec<ui::MeterGroup> {
    let Some(s) = r.data.at("skills") else { return Vec::new() };
    let rows: Vec<&Value> = s.list("skills").into_iter().filter(|x| x.flag("isHeader") != Some(true)).collect();
    let mut groups: Vec<(&str, Vec<ui::Meter>)> = Vec::new();
    let mut add = |category, m| match groups.iter_mut().find(|g| g.0 == category) {
        Some(g) => g.1.push(m),
        None => groups.push((category, vec![m])),
    };
    let meter = |name: &str, note: String, rank: Option<i64>, max: Option<i64>| {
        // Proficiencies are simply known; a rank of 1 out of 1 says nothing.
        let simple = max == Some(1);
        let (rank, max) = (rank.unwrap_or(0), max.unwrap_or(0).max(1));
        ui::Meter {
            name: name.trim_start_matches("Language: ").into(),
            value: if simple { "Known".into() } else { format!("{rank} / {max}") }.into(),
            note: note.into(),
            fraction: if simple { -1.0 } else { rank as f32 / max as f32 },
            color: colour(text::GOLD),
        }
    };
    for x in &rows {
        let name = x.text("name").unwrap_or("Unknown skill");
        // The same profession is listed under itself a second time.
        let parent = x.int("parentSkillLineID").filter(|p| *p != 0);
        let parent = parent.and_then(|p| rows.iter().find(|y| y.int("skillID") == Some(p)));
        if parent.is_some_and(|p| p.text("name") == Some(name)) {
            continue;
        }
        let note = parent.and_then(|p| p.text("name")).unwrap_or_default().to_owned();
        add(x.text("category").unwrap_or("Other"), meter(name, note, x.int("rank"), x.int("maxRank")));
    }
    // The separate summary should agree. If it knows more, do not lose it.
    for p in s.list("professions") {
        let line = p.int("skillLine");
        if !rows.iter().any(|x| x.int("skillID") == line || x.text("name") == p.text("name")) {
            add(
                "Professions",
                meter(p.text("name").unwrap_or("Profession"), String::new(), p.int("rank"), p.int("max")),
            );
        }
    }
    const ORDER: [&str; 6] =
        ["Professions", "Secondary Skills", "Weapon Skills", "Languages", "Armor Proficiencies", "Class Skills"];
    groups.sort_by_key(|g| ORDER.iter().position(|o| *o == g.0).unwrap_or(ORDER.len()));
    let finish = |(title, meters): (&str, Vec<ui::Meter>)| ui::MeterGroup {
        title: title.into(),
        note: if title == "Professions" { "Recipes are not recorded" } else { "" }.into(),
        meters: model(meters),
    };
    groups.into_iter().map(finish).collect()
}

pub fn reputation(r: &Record) -> Vec<ui::MeterGroup> {
    let mut groups: Vec<(&str, Vec<ui::Meter>)> = Vec::new();
    for x in r.data.list("reputation") {
        let (value, min, max) = (x.num("value"), x.num("min"), x.num("max"));
        let span = match (value, min, max) {
            (Some(v), Some(lo), Some(hi)) if hi > lo => Some((v - lo, hi - lo)),
            _ => None,
        };
        let m = ui::Meter {
            name: x.text("name").unwrap_or("Unknown faction").into(),
            note: x.text("standing").unwrap_or_default().into(),
            value: or_unknown(
                span.map(|(v, of)| format!("{} / {}", text::grouped(v as i64), text::grouped(of as i64)))
                    .or(value.map(|v| text::grouped(v as i64))),
            ),
            fraction: span.map_or(0.0, |(v, of)| (v / of) as f32),
            color: colour(text::reaction(x.int("reaction").unwrap_or(4))),
        };
        let category = x.text("category").unwrap_or("Other");
        match groups.iter_mut().find(|g| g.0 == category) {
            Some(g) => g.1.push(m),
            None => groups.push((category, vec![m])),
        }
    }
    let finish =
        |(title, meters): (&str, _)| ui::MeterGroup { title: title.into(), note: "".into(), meters: model(meters) };
    groups.into_iter().map(finish).collect()
}

// --- Quests ---------------------------------------------------------------

fn quest_state(q: &Value) -> String {
    if q.flag("complete") == Some(true) {
        return "Ready to turn in".into();
    }
    let objectives = q.list("objectives");
    match objectives.as_slice() {
        [] => "In progress".into(),
        [one] => plain(one.text("text").unwrap_or("In progress")).0,
        many => {
            let done = many.iter().filter(|o| o.flag("finished") == Some(true)).count();
            format!("{done} of {} objectives done", many.len())
        }
    }
}

pub fn quest_rows(r: &Record) -> Vec<ui::QuestRow> {
    let mut regions: Vec<(&str, Vec<ui::QuestRow>)> = Vec::new();
    for q in r.data.list("quests") {
        let row = ui::QuestRow {
            heading: false,
            title: q.text("title").unwrap_or("Unknown quest").into(),
            level: q.int("level").map_or(unknown(), |l| l.to_string()).into(),
            state: quest_state(q).into(),
            ready: q.flag("complete") == Some(true),
            quest: q.int("id").unwrap_or(0) as i32,
        };
        let region = q.text("category").unwrap_or("Elsewhere");
        match regions.iter_mut().find(|g| g.0 == region) {
            Some(g) => g.1.push(row),
            None => regions.push((region, vec![row])),
        }
    }
    let heading = |title: &str| ui::QuestRow { heading: true, title: title.into(), ..Default::default() };
    regions.into_iter().flat_map(|(title, rows)| std::iter::once(heading(title)).chain(rows)).collect()
}

fn find_quest(r: &Record, id: i64) -> Option<&Value> {
    r.data.list("quests").into_iter().find(|q| q.int("id") == Some(id))
}

pub fn quest_detail(r: &Record, id: i64, p: &Personal) -> ui::QuestDetail {
    let Some(q) = find_quest(r, id) else { return ui::QuestDetail::default() };
    let complete = q.flag("complete") == Some(true);
    let objectives: Vec<_> = q
        .list("objectives")
        .iter()
        .map(|o| {
            let done = o.flag("finished");
            // Shown as recorded. Where the count says otherwise, say so.
            let counted = o.num("have").zip(o.num("need")).map(|(have, need)| have >= need);
            let odd = done.is_some() && counted.is_some() && done != counted;
            ui::Objective {
                text: plain(o.text("text").unwrap_or("Objective without a description")).0.into(),
                done: done == Some(true),
                note: match (odd, done) {
                    (true, Some(true)) => "marked done by the game",
                    (true, _) => "not yet marked done by the game",
                    _ => "",
                }
                .into(),
            }
        })
        .collect();
    let note = match (objectives.is_empty(), complete) {
        (true, true) => "The game stops listing objectives once they are all done.",
        (true, false) => "No separate objectives were recorded.",
        _ => "",
    };
    let xp = q.int("rewardXP").filter(|x| *x > 0).map(|x| format!("{} XP", text::grouped(x)));
    let coins = q.int("rewardMoney").filter(|m| *m > 0).map(money);
    ui::QuestDetail {
        quest: id as i32,
        title: q.text("title").unwrap_or("Unknown quest").into(),
        meta: join(&[q.int("level").map(|l| format!("Level {l}")), q.text("category").map(Into::into)], " · ").into(),
        state: if complete { "Ready to turn in" } else { "In progress" }.into(),
        summary: plain(q.text("objectiveText").unwrap_or_default()).0.into(),
        description: plain(q.text("description").unwrap_or_default()).0.into(),
        rewards: join(&[xp, coins], " · ").into(),
        objectives: model(objectives),
        objectives_note: note.into(),
        planned: p.goals.iter().any(|g| g.quest == Some(id)),
    }
}

/// Count, names where known, and the remaining numbers. `titles` may come from
/// any character: quest numbers mean the same for all.
pub fn completed(r: &Record, titles: &BTreeMap<String, String>) -> (String, String, String) {
    let Some(done) = r.data.at("completedQuests").map(Table::entries) else {
        return ("Not recorded".into(), String::new(), String::new());
    };
    let ids: Vec<i64> = done.iter().filter_map(|q| q.as_i64()).collect();
    let (mut named, mut numbers) = (Vec::new(), Vec::new());
    for id in &ids {
        match titles.get(&id.to_string()) {
            Some(t) => named.push(t.clone()),
            None => numbers.push(id.to_string()),
        }
    }
    (text::grouped(ids.len() as i64), named.join(", "), numbers.join("  "))
}

pub fn quest_title(r: &Record, id: i64) -> Option<String> {
    let seen = || r.quest_titles.get(&id.to_string()).cloned();
    find_quest(r, id).and_then(|q| q.text("title").map(Into::into)).or_else(seen)
}

// --- The player's own content ---------------------------------------------

/// Open goals first. Quest goals report what the game last recorded, without
/// ticking themselves off: that is the player's call.
pub fn goals(r: &Record, p: &Personal) -> Vec<ui::GoalRow> {
    let completed: HashSet<i64> = r.data.list("completedQuests").iter().filter_map(|q| q.as_i64()).collect();
    let status = |g: &Goal| match g.quest {
        None => String::new(),
        Some(id) => match find_quest(r, id) {
            Some(q) => quest_state(q),
            None if completed.contains(&id) => "Completed in game".into(),
            None => "No longer in the quest log".into(),
        },
    };
    let row = |(i, g): (usize, &Goal)| ui::GoalRow {
        kind: g.kind.as_str().into(),
        text: g.text.as_str().into(),
        done: g.done,
        status: status(g).into(),
        index: i as i32,
    };
    let mut rows: Vec<_> = p.goals.iter().enumerate().map(row).collect();
    rows.sort_by_key(|g| g.done);
    rows
}

/// Roster order: what the player cares about first, then level, then name.
pub fn sort_key(e: &Entry, p: &Personal) -> (usize, usize, i64, String) {
    let rank = |list: &[&str], v: &str, unset: usize| list.iter().position(|x| *x == v).unwrap_or(unset);
    let level = e.record.character().int("level").unwrap_or(0);
    // An unset status counts as active; an unset role comes last.
    (
        rank(&super::personal::STATUSES, &p.status, 0),
        rank(&super::personal::DESIGNATIONS, &p.designation, 9),
        -level,
        e.record.full_name(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::discovery::Origin;
    use super::*;
    use serde_json::json;
    use slint::Model;

    fn record(data: Value) -> Record {
        let o = || "x".to_owned();
        let origin = Origin { client: o(), account: o(), group: o(), folder: o() };
        Record { origin, captured: 1, imported: 1, quest_titles: BTreeMap::new(), data }
    }

    #[test]
    fn missing_values_are_unknown_not_zero() {
        let r = record(json!({"character": {"name": "Ann"}}));
        let who = identity(&r, &Freshness { current: true, confirmed: Some(1), problem: None, checked: 1, now: 1 });
        assert_eq!((who.gold.as_str(), who.xp_text.as_str(), who.place.as_str()), ("—", "—", "—"));
        assert!(overview(&r).iter().all(|g| g.facts.iter().all(|f| f.value == "—")));
        assert!(combat(&r).iter().all(|g| g.facts.iter().all(|f| f.value == "—")));
        assert_eq!(completed(&r, &BTreeMap::new()).0, "Not recorded");
        assert!(quest_rows(&r).is_empty() && skills(&r).is_empty() && spells(&r).is_empty());
    }

    #[test]
    fn current_rank_leads_and_general_text_is_kept() {
        let text = |v: Vec<ui::TipLine>| v.iter().map(|l| l.text.to_string()).collect::<Vec<_>>();
        let t = talent_tip(
            &json!({"name": "W", "rank": 1, "maxRank": 5, "text": "a 0% chance", "tip": ["Passive", "a 12% chance"]}),
        );
        assert_eq!(text(t), ["Rank 1/5", "a 12% chance", "General description: a 0% chance"]);
        let t = talent_tip(&json!({"name": "C", "text": "by 5%.", "tip": ["Passive", "by 5%."]}));
        assert_eq!(text(t), ["by 5%."]);
    }

    #[test]
    fn a_laid_out_tree_shows_every_talent_and_its_state() {
        let layout = &layouts::parse(layouts::SAMPLE).unwrap()[0];
        let mine = [
            json!({"name": "Spirit Tap", "rank": 5, "maxRank": 5}),
            json!({"name": "Mind Flay", "rank": 1, "maxRank": 1}),
            json!({"name": "Blackout", "rank": 2, "maxRank": 5}),
        ];
        let tree = laid_out(layout, &mine.iter().collect::<Vec<_>>(), 8);
        let node = |name: &str| tree.nodes.iter().find(|n| n.name == name).unwrap();
        // Improved Mind Flay waits for 10 points even though Mind Flay is done.
        assert_eq!((node("Spirit Tap").state, node("Blackout").state, node("Mind Flay").state), (3, 2, 3));
        assert_eq!((node("Improved Mind Flay").state, node("Shadow Reach").state), (0, 0));
        let open = laid_out(layout, &mine.iter().collect::<Vec<_>>(), 10);
        assert_eq!(open.nodes.iter().find(|n| n.name == "Improved Mind Flay").unwrap().state, 1);
        let link = tree.links.row_data(0).unwrap();
        assert_eq!((link.from_row, link.to_row, link.lit, tree.rows), (1, 2, true, 4));
        // A slot not identified yet: no rank, and its prerequisite is named.
        let unknown = node("Unidentified talent");
        assert_eq!((unknown.rank.as_str(), unknown.state), ("", 0));
        assert!(unknown.tip.iter().any(|l| l.text == "Requires 2 points in Improved Mind Flay"));
    }

    #[test]
    fn learned_talents_the_layout_lacks_are_kept_below() {
        let layout = &layouts::parse(layouts::SAMPLE).unwrap()[0];
        let mine = [json!({"name": "Spirit Tap", "rank": 5, "maxRank": 5}), json!({"name": "Mind Sear", "rank": 1})];
        let tree = laid_out(layout, &mine.iter().collect::<Vec<_>>(), 6);
        let sear = tree.nodes.iter().find(|n| n.name == "Mind Sear").unwrap();
        assert_eq!((sear.row, sear.col, tree.rows, tree.nodes.row_count()), (4, 0, 5, 7));
    }

    #[test]
    fn learned_talents_without_a_layout_fill_rows() {
        let r = record(json!({"character": {"class": "Druid"}, "talents": {"class": [{
        "groups": [{"name": "Feral", "spent": 7}, {"name": "Balance", "spent": 0}],
        "talents": [
            {"name": "Ferocity", "rank": 5, "maxRank": 5, "group": "Feral"},
            {"name": "Thick Hide", "rank": 2, "maxRank": 5, "group": "Feral"}
        ]}]}}));
        let (trees, legacy) = talents(&r);
        assert_eq!((trees.len(), legacy.len(), trees[0].rows), (2, 0, 1));
        let states: Vec<i32> = trees[0].nodes.iter().map(|n| n.state).collect();
        assert_eq!(states, [3, 2]);
        assert_eq!(trees[0].nodes.row_data(1).unwrap().rank, "2/5");
        assert!(talent_note(&r, &trees).contains("Druid"));
    }

    #[test]
    fn professions_appear_once_and_ranks_group() {
        let r = record(json!({"skills": {
        "professions": [{"name": "Mining", "skillLine": 186, "rank": 66, "max": 150}],
        "skills": [
            {"name": "Mining", "skillID": 2946, "parentSkillLineID": 186, "rank": 66, "maxRank": 150, "category": "Professions"},
            {"name": "Mining", "skillID": 186, "parentSkillLineID": 0, "rank": 66, "maxRank": 150, "category": "Professions"}
        ]},
        "spellbook": {"spells": {
            "1": {"name": "Smite", "rank": "Rank 2"}, "2": {"name": "Smite", "rank": "Rank 10"}, "3": {"name": "Smite", "rank": "Rank 1"}
        }}}));
        assert_eq!(skills(&r).iter().map(|g| g.meters.row_count()).sum::<usize>(), 1);
        let s = spells(&r)[0].spells.row_data(0).unwrap();
        let lines: Vec<_> = s.tip.iter().map(|l| l.text.to_string()).filter(|t| t.starts_with("Rank")).collect();
        assert_eq!(
            (s.rank.as_str(), lines),
            ("Rank 10", vec!["Rank 10".to_string(), "Rank 2".into(), "Rank 1".into()])
        );
    }

    #[test]
    fn objective_flags_are_shown_as_recorded() {
        let r = record(json!({"quests": [{"id": 7, "objectives": [
            {"text": "8/8 Trogg", "have": 8, "need": 8, "finished": false}, {"text": "Offer blood", "finished": false}]}]}));
        let o = quest_detail(&r, 7, &Personal::default()).objectives;
        let (a, b) = (o.row_data(0).unwrap(), o.row_data(1).unwrap());
        assert!(!a.done && !a.note.is_empty());
        assert!(!b.done && b.note.is_empty());
    }

    #[test]
    fn spells_are_sorted_by_what_they_do() {
        let plague = "Afflicts the target with a disease that causes 152 Shadow damage over 24 sec. Damage caused heals the caster.";
        assert_eq!(spell_category("Devouring Plague", plague), 0);
        assert_eq!(
            spell_category(
                "Shackle Undead",
                "Shackles the target undead enemy for up to 30 sec. Any damage caused will release the target."
            ),
            3
        );
        assert_eq!(spell_category("Defensive Stance", "A defensive combat stance. Decreases damage taken by 10%."), 2);
        assert_eq!(spell_category("Overpower", "Instantly overpower the enemy, causing weapon damage plus 5."), 0);
        assert_eq!(spell_category("Renew", "Heals the target of 45 damage over 15 sec."), 1);
    }

    #[test]
    fn an_attribute_stated_twice_counts_once_per_item() {
        let belt = json!({"stats": {"ITEM_MOD_FIRE_RESISTANCE_SHORT": 3, "RESISTANCE2_NAME": 3}});
        let r = record(json!({"equipment": [belt, {"stats": {"RESISTANCE2_NAME": 4}}]}));
        let t = gear_totals(&r);
        assert_eq!((t.len(), t[0].label.as_str(), t[0].value.as_str()), (1, "Fire resistance", "7"));
    }

    #[test]
    fn stacks_add_up_across_bags() {
        let cloth =
            |n| json!({"name": "Linen Cloth", "id": 2589, "type": "Trade Goods", "subType": "Cloth", "count": n});
        let r = record(
            json!({"bags": [{"name": "A", "items": [cloth(20)]}, {"name": "B", "items": [cloth(18), cloth(20)]}]}),
        );
        let q = |view, search: &str| ItemQuery { view, kind: 0, search: search.into() };
        let all = inventory(&r, &q(2, ""));
        assert_eq!((all[0].title.as_str(), all[0].items.row_data(0).unwrap().count.as_str()), ("Cloth", "58"));
        assert_eq!(inventory(&r, &q(0, "")).len(), 2);
        assert!(inventory(&r, &q(1, "wool")).is_empty());
    }
}
