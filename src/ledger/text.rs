//! Turning recorded values into the words and colours the views show.

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

pub type Rgb = (u8, u8, u8);

pub const TEXT: Rgb = (0xf2, 0xf2, 0xf2);
pub const MUTED: Rgb = (0xa8, 0xab, 0xb0);
pub const GOLD: Rgb = (0xd9, 0xb7, 0x6c);
const UNIX_IN_FILETIME: i64 = 11_644_473_600;

pub fn unknown() -> String {
    "—".into()
}

/// Copper as "2g 63s 71c", leaving out leading zero coins.
pub fn money(copper: i64) -> String {
    let (g, s, c) = (copper / 10_000, copper / 100 % 100, copper % 100);
    match (g, s) {
        (0, 0) => format!("{c}c"),
        (0, _) => format!("{s}s {c}c"),
        _ => format!("{}g {s}s {c}c", grouped(g)),
    }
}

/// 14400 as "14,400".
pub fn grouped(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// At most one decimal, and none when it would be zero.
pub fn decimal(n: f64) -> String {
    let r = (n * 10.0).round() / 10.0;
    if r.fract() == 0.0 { grouped(r as i64) } else { format!("{r:.1}") }
}

pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", grouped(n as i64), if n == 1 { one } else { many })
}

fn local(unix: i64) -> SYSTEMTIME {
    let t = ((unix + UNIX_IN_FILETIME) * 10_000_000) as u64;
    let file = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&file, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut local);
    }
    local
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// "today 14:29", "14 Dec 14:29" or "14 Dec 2025".
pub fn moment(unix: i64, now: i64) -> String {
    let (t, n) = (local(unix), local(now));
    let month = MONTHS[(t.wMonth.clamp(1, 12) - 1) as usize];
    if (t.wYear, t.wMonth, t.wDay) == (n.wYear, n.wMonth, n.wDay) {
        format!("today {:02}:{:02}", t.wHour, t.wMinute)
    } else if t.wYear == n.wYear {
        format!("{} {month} {:02}:{:02}", t.wDay, t.wHour, t.wMinute)
    } else {
        format!("{} {month} {}", t.wDay, t.wYear)
    }
}

pub fn ago(unix: i64, now: i64) -> String {
    match now - unix {
        s if s < 60 => "just now".into(),
        s if s < 3600 => format!("{} min ago", s / 60),
        _ => moment(unix, now),
    }
}

/// "20261214-142900", for file names.
pub fn file_stamp(unix: i64) -> String {
    let t = local(unix);
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// Removes the game's text markup. Also returns the first colour it names.
pub fn plain(s: &str) -> (String, Option<Rgb>) {
    let (mut out, mut colour, mut rest) = (String::new(), None, s);
    while let Some(i) = rest.find('|') {
        out.push_str(&rest[..i]);
        let code = &rest[i + 1..];
        let after = |end: Option<usize>, n: usize| end.map_or("", |e| &code[e + n..]);
        rest = match code.chars().next() {
            Some('c') if code.starts_with("cn") => after(code.find(':'), 1),
            Some('c') if code.len() >= 9 && code.is_char_boundary(9) => {
                colour = colour.or(hex(&code[3..9]));
                &code[9..]
            }
            Some('T') => after(code.find("|t"), 2),
            Some('A') => after(code.find("|a"), 2),
            Some('H') => after(code.find("|h"), 2),
            Some('n') => {
                out.push('\n');
                &code[1..]
            }
            Some('|') => {
                out.push('|');
                &code[1..]
            }
            Some('r' | 'h' | 't' | 'a') => &code[1..],
            _ => {
                out.push('|'); // not markup, as in "Feet | Mail"
                code
            }
        };
    }
    out.push_str(rest);
    (out.replace("\r\n", "\n").trim().to_owned(), colour)
}

pub fn hex(s: &str) -> Option<Rgb> {
    let n = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6)?;
    Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// The game's quality colours; blue and purple are lightened to stay legible
/// on a dark surface.
pub fn quality(q: i64) -> Rgb {
    match q {
        0 => (0x9d, 0x9d, 0x9d),
        2 => (0x3f, 0xe0, 0x3a),
        3 => (0x4a, 0x9c, 0xf5),
        4 => (0xb8, 0x62, 0xf2),
        5 => (0xff, 0x8c, 0x1a),
        6 | 7 => (0xe6, 0xcc, 0x80),
        _ => TEXT,
    }
}

pub fn class(file: &str) -> Rgb {
    match file {
        "WARRIOR" => (0xc7, 0x9c, 0x6e),
        "PALADIN" => (0xf5, 0x8c, 0xba),
        "HUNTER" => (0xab, 0xd4, 0x73),
        "ROGUE" => (0xff, 0xf0, 0x68),
        "PRIEST" => (0xe9, 0xe7, 0xe0),
        "SHAMAN" => (0x3d, 0x8b, 0xf0),
        "MAGE" => (0x69, 0xcc, 0xf0),
        "WARLOCK" => (0x9d, 0x8a, 0xd6),
        "DRUID" => (0xff, 0x8a, 0x2b),
        _ => GOLD,
    }
}

pub fn faction(name: &str) -> Rgb {
    match name {
        "Horde" => (0xd0, 0x4f, 0x45),
        "Alliance" => (0x5b, 0x92, 0xdd),
        _ => MUTED,
    }
}

/// From hated (1) to exalted (8).
pub fn reaction(r: i64) -> Rgb {
    match r {
        1 | 2 => (0xd0, 0x4f, 0x45),
        3 => (0xe0, 0x8a, 0x45),
        4 => (0xdc, 0xc3, 0x5a),
        5 => (0x6f, 0xbf, 0x73),
        6 => (0x4f, 0xc2, 0xa0),
        7 => (0x55, 0xb4, 0xe0),
        _ => (0xb0, 0x8c, 0xf0),
    }
}

/// The character sheet's slots, by the game's slot number.
pub const SLOTS_LEFT: [(i64, &str); 8] = [
    (1, "Head"),
    (2, "Neck"),
    (3, "Shoulders"),
    (15, "Back"),
    (5, "Chest"),
    (4, "Shirt"),
    (19, "Tabard"),
    (9, "Wrists"),
];
pub const SLOTS_RIGHT: [(i64, &str); 8] = [
    (10, "Hands"),
    (6, "Waist"),
    (7, "Legs"),
    (8, "Feet"),
    (11, "Finger"),
    (12, "Finger"),
    (13, "Trinket"),
    (14, "Trinket"),
];
pub const SLOTS_WEAPON: [(i64, &str); 3] = [(16, "Main hand"), (17, "Off hand"), (18, "Ranged")];

pub fn slot(n: i64) -> &'static str {
    let mut all = SLOTS_LEFT.iter().chain(&SLOTS_RIGHT).chain(&SLOTS_WEAPON);
    all.find(|(s, _)| *s == n).map_or(if n == 0 { "Ammo" } else { "Other" }, |(_, name)| name)
}

/// "ITEM_MOD_SPELL_POWER_SHORT" as "Spell power".
pub fn item_stat(key: &str) -> String {
    const RESISTANCES: [&str; 7] = ["Armor", "Holy", "Fire", "Nature", "Frost", "Shadow", "Arcane"];
    if let Some(i) = key.strip_prefix("RESISTANCE").and_then(|k| k.strip_suffix("_NAME")?.parse::<usize>().ok()) {
        return match RESISTANCES.get(i) {
            Some(r) if i == 0 => (*r).into(),
            Some(r) => format!("{r} resistance"),
            None => key.into(),
        };
    }
    let words = key.trim_start_matches("ITEM_MOD_").trim_end_matches("_SHORT").replace('_', " ").to_lowercase();
    capital(&words)
}

pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// First letter of a name, for crests and item plates.
pub fn initial(name: &str) -> String {
    name.chars().find(|c| c.is_alphanumeric()).map_or(String::new(), |c| c.to_uppercase().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_read_like_the_game() {
        assert_eq!(money(26371), "2g 63s 71c");
        assert_eq!(money(6432), "64s 32c");
        assert_eq!(money(5), "5c");
        assert_eq!(money(12_340_000), "1,234g 0s 0c");
        assert_eq!(
            (grouped(-1234567), decimal(9.449), decimal(52.0)),
            ("-1,234,567".into(), "9.4".into(), "52".into())
        );
    }

    #[test]
    fn markup_is_removed_and_its_colour_kept() {
        assert_eq!(plain("|cff00ff00<Made by A B>|r"), ("<Made by A B>".into(), Some((0, 255, 0))));
        assert_eq!(plain("|cnIQ2:|Hitem:1:2|h[X]|h|r").0, "[X]");
        assert_eq!(plain("Feet | Mail").0, "Feet | Mail");
        assert_eq!(plain("a|TInterface\\x:0|tb||c|n").0, "ab|c");
        for odd in ["|", "|c", "|cff", "|T", "|H", "é|é", "|cffé00000é"] {
            plain(odd); // must not panic
        }
    }

    #[test]
    fn item_stats_have_names() {
        assert_eq!(item_stat("ITEM_MOD_SPELL_POWER_SHORT"), "Spell power");
        assert_eq!(
            (item_stat("RESISTANCE0_NAME"), item_stat("RESISTANCE2_NAME")),
            ("Armor".into(), "Fire resistance".into())
        );
    }
}
