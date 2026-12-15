//! Which icon stands for an item, spell or talent. The game's own icons are
//! not in the saved data, so the Ledger uses its own set (game-icons.net),
//! chosen by name, slot, type and magic school. Anything unmatched gets the
//! same fallback, so a missing match is recognisable as such.

use super::data::Table;
use super::text::Rgb;
use serde_json::Value;
use slint::SharedString;
use std::cell::RefCell;
use std::collections::HashMap;

mod paths {
    include!("icon_paths.rs");
}

pub const ITEM_FALLBACK: &str = "swap-bag";
pub const SPELL_FALLBACK: &str = "spell-book";

pub fn exists(name: &str) -> bool {
    paths::PATHS.binary_search_by_key(&name, |(n, _)| n).is_ok()
}

/// SVG path data for an icon name; unknown names get the item fallback.
pub fn path(name: &str) -> SharedString {
    thread_local! {
        static CACHE: RefCell<HashMap<&'static str, SharedString>> = RefCell::default();
    }
    let i = paths::PATHS.binary_search_by_key(&name, |(n, _)| n);
    let (key, data) = paths::PATHS[i.unwrap_or_else(|_| {
        paths::PATHS.binary_search_by_key(&ITEM_FALLBACK, |(n, _)| n).expect("fallback icon exists")
    })];
    CACHE.with_borrow_mut(|c| c.entry(key).or_insert_with(|| data.into()).clone())
}

/// Whether `phrase` occurs in `name` as whole words, ignoring case.
fn has(name: &str, phrase: &str) -> bool {
    let name = name.to_lowercase();
    let mut from = 0;
    while let Some(at) = name[from..].find(phrase).map(|i| i + from) {
        let end = at + phrase.len();
        let before = name[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after = name[end..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        if before && after {
            return true;
        }
        from = end;
    }
    false
}

fn first_match(name: &str, rules: &[(&str, &'static str)]) -> Option<&'static str> {
    rules.iter().find(|(phrase, _)| has(name, phrase)).map(|(_, icon)| *icon)
}

/// For things carried rather than worn, the name says most. In order: the
/// first phrase found wins.
const CARRIED: &[(&str, &str)] = &[
    ("hearthstone", "rune-stone"),
    ("mark of honor", "medal"),
    ("campfire", "campfire"),
    ("sharpening stone", "stone-block"),
    ("grinding stone", "stone-block"),
    ("weightstone", "stone-block"),
    ("lodestone", "ore"),
    ("bauble", "gems"),
    ("skull", "death-skull"),
    ("flint", "flint-spark"),
    ("flux", "powder"),
    ("spices", "hot-spices"),
    ("vial", "vial"),
    ("ichor", "vial"),
    ("wood", "wood-pile"),
    ("feather", "feather"),
    ("egg", "egg-clutch"),
    ("seeds", "plant-seed"),
    ("stinger", "scorpion-tail"),
    ("juice", "water-flask"),
    ("water", "water-flask"),
    ("milk", "milk-carton"),
    ("melon", "watermelon"),
    ("watermelon", "watermelon"),
    ("bread", "bread"),
    ("cheese", "cheese-wedge"),
    ("fish", "fried-fish"),
    ("snapper", "fried-fish"),
    ("catfish", "fried-fish"),
    ("albacore", "fried-fish"),
    ("steak", "steak"),
    ("meat", "meat"),
    ("bites", "meat"),
    ("tongue", "meat"),
    ("mana potion", "magic-potion"),
    ("rage potion", "potion-ball"),
    ("potion", "health-potion"),
    ("elixir", "bubbling-flask"),
    ("flask", "round-bottom-flask"),
    ("bandage", "bandage-roll"),
    ("scroll", "scroll-unfurled"),
    ("plans", "scroll-quill"),
    ("recipe", "scroll-quill"),
    ("pattern", "scroll-quill"),
    ("formula", "scroll-quill"),
    ("schematic", "scroll-quill"),
    ("manual", "tied-scroll"),
    ("incantations", "evil-book"),
    ("soul", "spectre"),
    ("mining pick", "war-pick"),
    ("hammer", "claw-hammer"),
    ("bar", "metal-bar"),
    ("cloth", "rolled-cloth"),
    ("leather", "animal-hide"),
    ("hide", "animal-hide"),
    ("ore", "ore"),
    ("stone", "stone-pile"),
    ("tigerseye", "gems"),
    ("slime", "slime"),
];

/// Weapons by the game's subtype.
const WEAPONS: &[(&str, &str)] = &[
    ("axes", "battle-axe"),
    ("maces", "flanged-mace"),
    ("swords", "broadsword"),
    ("daggers", "plain-dagger"),
    ("staves", "wizard-staff"),
    ("polearms", "halberd"),
    ("bows", "bow-arrow"),
    ("crossbows", "crossbow"),
    ("guns", "musket"),
    ("wands", "crystal-wand"),
    ("fishing pole", "fishing-pole"),
    ("thrown", "thrown-daggers"),
    ("fist weapons", "fist"),
];

/// Everything else by the game's subtype.
const KINDS: &[(&str, &str)] = &[
    ("potions", "health-potion"),
    ("elixirs", "bubbling-flask"),
    ("flasks", "round-bottom-flask"),
    ("scrolls", "scroll-unfurled"),
    ("food & drink", "knife-fork"),
    ("bandages", "bandage-roll"),
    ("cloth", "rolled-cloth"),
    ("leather", "animal-hide"),
    ("herb", "herbs-bundle"),
    ("metal & stone", "ore"),
    ("cooking", "meat"),
    ("elemental", "powder"),
    ("pet", "paw"),
    ("mount", "paw"),
    ("junk", ITEM_FALLBACK),
];

/// An empty slot shows what belongs there, faded.
pub fn slot(label: &str) -> &'static str {
    match label {
        "Head" => "brutal-helm",
        "Neck" => "gem-pendant",
        "Shoulders" => "pauldrons",
        "Back" => "cape",
        "Chest" => "breastplate",
        "Shirt" | "Tabard" => "shirt",
        "Wrists" => "bracers",
        "Hands" => "gloves",
        "Waist" => "belt",
        "Legs" => "trousers",
        "Feet" => "boots",
        "Finger" => "ring",
        "Trinket" => "mineral-heart",
        "Main hand" => "broadsword",
        "Off hand" => "templar-shield",
        "Ranged" => "bow-arrow",
        _ => ITEM_FALLBACK,
    }
}

pub fn item(i: &Value) -> &'static str {
    let name = i.text("name").unwrap_or_default();
    let kind = i.text("subType").unwrap_or_default();
    let slot = i.text("equipLoc").unwrap_or_default().trim_start_matches("INVTYPE_");
    let heavy = matches!(kind, "Mail" | "Plate");
    let class = i.int("classID");
    let worn = match slot {
        "HEAD" => Some("brutal-helm"),
        "NECK" => Some("gem-pendant"),
        "SHOULDER" => Some("pauldrons"),
        "CLOAK" => Some("cape"),
        "CHEST" | "ROBE" => Some(match kind {
            "Cloth" => "robe",
            "Leather" => "leather-vest",
            "Mail" => "mail-shirt",
            _ => "breastplate",
        }),
        "BODY" | "TABARD" => Some("shirt"),
        "WRIST" => Some("bracers"),
        "HAND" => Some(if heavy { "gauntlet" } else { "gloves" }),
        "WAIST" => Some("belt"),
        "LEGS" => Some(if heavy { "leg-armor" } else { "trousers" }),
        "FEET" => Some(if heavy { "metal-boot" } else { "boots" }),
        "FINGER" => Some("ring"),
        "TRINKET" => Some("mineral-heart"),
        "SHIELD" => Some("templar-shield"),
        "HOLDABLE" => Some("crystal-ball"),
        _ => None,
    };
    let weapon = (class == Some(2)).then(|| first_match(kind, WEAPONS)).flatten();
    // Tools are weapons by type but are known by their name.
    let tool = (class == Some(2) && kind == "Miscellaneous").then(|| first_match(name, CARRIED)).flatten();
    tool.or(weapon)
        .or(worn)
        .or_else(|| first_match(name, CARRIED))
        .or_else(|| first_match(kind, KINDS))
        .or(match class {
            Some(1) => Some("knapsack"),
            Some(9) => Some("scroll-quill"),
            Some(12) => Some("tied-scroll"),
            _ => None,
        })
        .unwrap_or(ITEM_FALLBACK)
}

/// Spells and talents by name. Exact names first, then telling words.
const SPELLS: &[(&str, &str)] = &[
    ("power word: shield", "magic-shield"),
    ("power word: fortitude", "heart-tower"),
    ("renew", "regeneration"),
    ("resurrection", "angel-wings"),
    ("dispel magic", "magic-swirl"),
    ("cure disease", "remedy"),
    ("abolish disease", "remedy"),
    ("smite", "sunbeams"),
    ("holy fire", "sun"),
    ("fade", "ghost"),
    ("inner fire", "fire-shield"),
    ("shadow word: pain", "shadow-grasp"),
    ("mind vision", "all-seeing-eye"),
    ("touch of weakness", "glowing-hands"),
    ("devouring plague", "virus"),
    ("mind blast", "psychic-waves"),
    ("psychic scream", "screaming"),
    ("shackle undead", "manacles"),
    ("mind flay", "brain-tentacle"),
    ("spirit tap", "ghost-ally"),
    ("blackout", "knockout"),
    ("will of the forsaken", "skull-crossed-bones"),
    ("cannibalize", "meat-hook"),
    ("touch of the grave", "tombstone"),
    ("dark sacrifice", "sacrificial-dagger"),
    ("underwater breathing", "bubbles"),
    ("languages", "conversation"),
    ("armor proficiency", "chest-armor"),
    ("dodge", "dodge"),
    ("parry", "sword-clash"),
    ("block", "templar-shield"),
    ("attack", "crossed-swords"),
    ("shoot", "crystal-wand"),
    ("defensive stance", "shield-reflect"),
    ("battle stance", "swords-emblem"),
    ("berserker stance", "enrage"),
    ("shield bash", "shield-bash"),
    ("charge", "charging-bull"),
    ("heroic strike", "sword-brandish"),
    ("taunt", "angry-eyes"),
    ("demoralizing shout", "sonic-shout"),
    ("hamstring", "achilles-heel"),
    ("bloodrage", "enrage"),
    ("battle shout", "lightning-shout"),
    ("thunder clap", "thunder-struck"),
    ("rend", "bleeding-wound"),
    ("revenge", "sword-spin"),
    ("overpower", "sword-wound"),
    ("sunder armor", "armor-downgrade"),
    ("blood fury", "bleeding-heart"),
    ("hardiness", "heart-armor"),
    ("command", "rally-the-troops"),
    ("shatter curse", "broken-shield"),
    ("tactical mastery", "crown"),
    ("unbridled wrath", "angry-eyes"),
    ("cruelty", "bloody-sword"),
    // Telling words in other names.
    ("heal", "healing"),
    ("shield", "magic-shield"),
    ("shout", "sonic-shout"),
    ("stance", "swords-emblem"),
    ("strike", "sword-brandish"),
    ("curse", "cursed-star"),
    ("prayer", "prayer"),
    ("fire", "flame"),
    ("flame", "flame"),
    ("frost", "ice-bolt"),
    ("ice", "ice-bolt"),
    ("shadow", "shadow-grasp"),
    ("mind", "psychic-waves"),
    ("holy", "sun"),
    ("light", "sun"),
    ("nature", "oak-leaf"),
    ("thorns", "oak-leaf"),
    ("lightning", "lightning-helix"),
    ("arcane", "magic-swirl"),
    ("blood", "bleeding-heart"),
    ("sprint", "sprint"),
    ("spirit", "ghost-ally"),
];

/// What a spell does, from its description, when its name says nothing.
const EFFECTS: &[(&str, &str)] = &[
    ("shadow damage", "shadow-grasp"),
    ("holy damage", "sun"),
    ("fire damage", "flame"),
    ("frost damage", "ice-bolt"),
    ("nature damage", "oak-leaf"),
    ("arcane damage", "magic-swirl"),
    ("heals", "healing"),
    ("damage", "sword-brandish"),
];

pub fn spell(name: &str, text: &str) -> &'static str {
    first_match(name, SPELLS).or_else(|| first_match(text, EFFECTS)).unwrap_or(SPELL_FALLBACK)
}

const SHADOW: Rgb = (0xb9, 0x8c, 0xff);
const HOLY: Rgb = (0xff, 0xdf, 0x8a);
const FIRE: Rgb = (0xff, 0x8f, 0x45);
const FROST: Rgb = (0x86, 0xcc, 0xff);
const NATURE: Rgb = (0x93, 0xdc, 0x6d);
const ARCANE: Rgb = (0xf0, 0x9c, 0xff);
const FURY: Rgb = (0xff, 0x6f, 0x5e);
const STEEL: Rgb = (0xd8, 0xd2, 0xc6);

/// The colour of a spell's school, guessed from its name and description;
/// physical abilities are steel.
pub fn school(name: &str, text: &str) -> Rgb {
    let says = |words: &[&str]| words.iter().any(|w| has(name, w) || has(text, w));
    if says(&["shadow", "mind", "psychic", "plague", "shadow damage"]) {
        SHADOW
    } else if says(&["fire", "flame", "fire damage"]) && !has(name, "inner fire") && !has(name, "holy fire") {
        FIRE
    } else if says(&["holy", "heal", "heals", "light", "resurrection", "brings a dead player back to life"]) {
        HOLY
    } else if says(&["frost", "ice", "frost damage"]) {
        FROST
    } else if says(&["nature", "nature damage", "poison"]) {
        NATURE
    } else if says(&["arcane", "magic", "arcane damage"]) {
        ARCANE
    } else if says(&["rage", "enrage", "blood", "bleed", "wrath", "cruelty", "fury"]) {
        FURY
    } else if has(name, "inner fire") || has(name, "power word: fortitude") || has(name, "power word: shield") {
        HOLY
    } else {
        STEEL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_named_icon_exists() {
        let named = CARRIED.iter().chain(WEAPONS).chain(KINDS).chain(SPELLS).chain(EFFECTS).map(|(_, i)| *i);
        for icon in named.chain([ITEM_FALLBACK, SPELL_FALLBACK, "knapsack", "scroll-quill", "tied-scroll"]) {
            assert!(paths::PATHS.binary_search_by_key(&icon, |(n, _)| n).is_ok(), "{icon}");
        }
        assert!(paths::PATHS.windows(2).all(|w| w[0].0 < w[1].0), "sorted for lookup");
    }

    #[test]
    fn items_by_slot_type_and_name() {
        let boots = json!({"name": "Gemmed Copper Boots", "equipLoc": "INVTYPE_FEET", "subType": "Mail", "classID": 4});
        let cloak = json!({"name": "Barkeeper's Cloak", "equipLoc": "INVTYPE_CLOAK", "subType": "Cloth", "classID": 4});
        let wand = json!({"name": "Dire Wand", "equipLoc": "INVTYPE_RANGEDRIGHT", "subType": "Wands", "classID": 2});
        let pick = json!({"name": "Mining Pick", "equipLoc": "INVTYPE_WEAPONMAINHAND", "subType": "Miscellaneous", "classID": 2});
        let bar = json!({"name": "Copper Bar", "subType": "Metal & Stone", "classID": 7});
        let herb = json!({"name": "Peacebloom", "subType": "Herb", "classID": 7});
        let odd = json!({"name": "Strange Thing", "classID": 15, "subType": "Other"});
        let got: Vec<_> = [boots, cloak, wand, pick, bar, herb, odd].iter().map(item).collect();
        assert_eq!(got, ["metal-boot", "cape", "crystal-wand", "war-pick", "metal-bar", "herbs-bundle", ITEM_FALLBACK]);
    }

    #[test]
    fn whole_words_only() {
        assert!(!has("Barkeeper's Cloak", "bar"));
        assert!(has("Copper Bar", "bar"));
        assert!(has("Power Word: Shield", "power word: shield"));
    }

    #[test]
    fn spells_by_name_then_effect() {
        assert_eq!(spell("Mind Flay", ""), "brain-tentacle");
        assert_eq!(spell("Greater Heal", ""), "healing");
        assert_eq!(spell("Unknown Bolt", "Hurls a bolt that deals 20 Frost damage."), "ice-bolt");
        assert_eq!(spell("Odd Gift", "Does something."), SPELL_FALLBACK);
        assert_eq!(school("Mind Blast", ""), SHADOW);
        assert_eq!(school("Flash Heal", "Heals a friendly target"), HOLY);
        assert_eq!(school("Heroic Strike", "A strong attack"), STEEL);
    }
}
