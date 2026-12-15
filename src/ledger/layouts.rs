//! Talent tree layouts bundled with the Ledger. The saved data lists only the
//! talents a character has learned; where each talent sits, how many ranks it
//! has and what it requires comes from these files, transcribed from the game's
//! talent window. See `assets/talents/README.md`.

use std::cell::OnceCell;
use toml_edit::{DocumentMut, Item, TableLike, Value};

/// One file per class. Add a class by adding its file here.
const FILES: &[(&str, &str)] = &[
    ("priest.toml", include_str!("../../assets/talents/priest.toml")),
    ("warrior.toml", include_str!("../../assets/talents/warrior.toml")),
];

pub struct Talent {
    /// The game's name. The saved data names only learned talents, so a slot
    /// copied from the talent window has none until it is identified.
    pub name: Option<String>,
    /// From the top, counting from 0.
    pub row: i64,
    /// From the left, 0 to 3.
    pub col: i64,
    /// Unknown for a slot not yet identified; a learned talent's own record
    /// gives it too.
    pub ranks: Option<i64>,
    /// Row and column of a talent that must be fully learned first.
    pub needs: Option<(i64, i64)>,
    /// Points that must be spent in the tree first.
    pub points: i64,
    /// An icon name from assets/icons/selection.txt, when the name alone
    /// does not pick a fitting one.
    pub icon: Option<String>,
}

pub struct Tree {
    pub class: String,
    pub name: String,
    pub talents: Vec<Talent>,
}

impl Tree {
    pub fn at(&self, (row, col): (i64, i64)) -> Option<&Talent> {
        self.talents.iter().find(|t| (t.row, t.col) == (row, col))
    }
}

/// The layout of a class's tree, if one is bundled. Names compare without case.
pub fn find(class: &str, tree: &str) -> Option<&'static Tree> {
    thread_local! {
        static ALL: OnceCell<&'static [Tree]> = const { OnceCell::new() };
    }
    let all = ALL.with(|a| *a.get_or_init(|| Box::leak(load(FILES).into_boxed_slice())));
    all.iter().find(|t| t.class.eq_ignore_ascii_case(class) && t.name.eq_ignore_ascii_case(tree))
}

/// A broken file is a mistake in the Ledger itself, so it is reported loudly in
/// tests and skipped in use.
fn load(files: &[(&str, &str)]) -> Vec<Tree> {
    let mut trees = Vec::new();
    for (file, text) in files {
        match parse(text) {
            Ok(mut t) => trees.append(&mut t),
            Err(e) => engine::log!("folio: talent layout {file} skipped: {e}"),
        }
    }
    trees
}

pub fn parse(text: &str) -> Result<Vec<Tree>, String> {
    let doc: DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
    let class = doc.get("class").and_then(Item::as_str).ok_or("no class")?.to_owned();
    let trees = doc.get("tree").and_then(Item::as_array_of_tables).ok_or("no [[tree]]")?;
    let mut out = Vec::new();
    for t in trees {
        let name = t.get("name").and_then(Item::as_str).ok_or("a tree has no name")?.to_owned();
        let list = t.get("talents").and_then(Item::as_array).ok_or_else(|| format!("{name}: no talents"))?;
        let mut talents = Vec::new();
        for v in list {
            let entry = v.as_inline_table().ok_or_else(|| format!("{name}: talents must be {{ ... }}"))?;
            talents.push(talent(entry).map_err(|e| format!("{name}: {e}"))?);
        }
        for (i, t) in talents.iter().enumerate() {
            let at = format!("{name}: tier {} column {}", t.row + 1, t.col + 1);
            if talents[..i].iter().any(|o| (o.row, o.col) == (t.row, t.col)) {
                return Err(format!("{at} appears twice"));
            }
            if let Some(n) = t.needs
                && (n.0 > t.row || n == (t.row, t.col) || !talents.iter().any(|o| (o.row, o.col) == n))
            {
                return Err(format!("{at} needs tier {} column {}, which is not a talent above it", n.0 + 1, n.1 + 1));
            }
        }
        out.push(Tree { class: class.clone(), name, talents });
    }
    Ok(out)
}

fn talent(e: &dyn TableLike) -> Result<Talent, String> {
    let value = |k: &str| e.get(k).and_then(Item::as_value);
    let int = |k: &str| value(k).and_then(Value::as_integer);
    let (Some(tier), Some(column)) = (int("tier"), int("column")) else {
        return Err("a talent needs a tier and a column".into());
    };
    let at = format!("tier {tier} column {column}");
    if !(1..=4).contains(&column) || tier < 1 {
        return Err(format!("{at}: tier from 1, column 1 to 4"));
    }
    let needs = match value("needs") {
        None => None,
        Some(v) => match v.as_array().map(|a| a.iter().filter_map(Value::as_integer).collect::<Vec<_>>()).as_deref() {
            Some(&[t, c]) => Some((t - 1, c - 1)),
            _ => return Err(format!("{at}: needs is [tier, column]")),
        },
    };
    Ok(Talent {
        name: value("name").and_then(Value::as_str).map(str::to_owned),
        row: tier - 1,
        col: column - 1,
        ranks: int("ranks"),
        needs,
        points: int("points").unwrap_or((tier - 1) * 5),
        icon: value("icon").and_then(Value::as_str).map(str::to_owned),
    })
}

#[cfg(test)]
pub const SAMPLE: &str = r#"
class = "Priest"
[[tree]]
name = "Shadow Magic"
talents = [
    { name = "Spirit Tap", tier = 1, column = 2, ranks = 5 },
    { name = "Blackout", tier = 1, column = 3, ranks = 5 },
    { name = "Mind Flay", tier = 2, column = 2, ranks = 1 },
    { name = "Improved Mind Flay", tier = 3, column = 2, ranks = 2, needs = [2, 2] },
    { name = "Shadow Reach", tier = 3, column = 3, ranks = 2, points = 12, icon = "shadow-grasp" },
    { tier = 4, column = 2, needs = [3, 2] },
]
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_layout() {
        let trees = parse(SAMPLE).unwrap();
        let t = &trees[0];
        assert_eq!((t.class.as_str(), t.name.as_str(), t.talents.len()), ("Priest", "Shadow Magic", 6));
        let flay = &t.talents[3];
        assert_eq!((flay.row, flay.col, flay.ranks, flay.points), (2, 1, Some(2), 10));
        assert_eq!(flay.needs, Some((1, 1)));
        assert_eq!(t.talents[4].points, 12);
        let unknown = &t.talents[5];
        assert_eq!((unknown.name.as_deref(), unknown.ranks, unknown.needs), (None, None, Some((2, 1))));
        assert_eq!(t.at((1, 1)).and_then(|t| t.name.as_deref()), Some("Mind Flay"));
    }

    #[test]
    fn rejects_mistakes() {
        let missing = SAMPLE.replace("needs = [2, 2]", "needs = [2, 3]");
        assert!(parse(&missing).err().unwrap().contains("needs tier 2 column 3"));
        assert!(parse(&SAMPLE.replace("needs = [2, 2]", "needs = [4, 2]")).is_err());
        assert!(parse(&SAMPLE.replace("needs = [2, 2]", "needs = \"Mind Flay\"")).is_err());
        assert!(
            parse(&SAMPLE.replace("tier = 4, column = 2", "tier = 3, column = 3")).err().unwrap().contains("twice")
        );
        assert!(parse(&SAMPLE.replace("column = 3", "column = 5")).is_err());
        assert!(parse("class = 1").is_err());
    }

    #[test]
    fn bundled_layouts_are_valid() {
        for (file, text) in FILES {
            for tree in parse(text).unwrap_or_else(|e| panic!("{file}: {e}")) {
                for t in tree.talents.iter().filter_map(|t| t.icon.as_deref()) {
                    assert!(super::super::icons::exists(t), "{file}: no icon {t}");
                }
            }
        }
    }
}
