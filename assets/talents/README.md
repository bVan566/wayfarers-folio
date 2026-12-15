# Talent tree layouts

The game's saved data lists only the talents a character has learned, not where
each talent sits or what it requires. The Folio takes that from one file per
class here, transcribed from the in-game talent window. WoW Forever's trees are
its own, so they come from WoW Forever data, never from other versions of WoW.
The bundled ones are adapted from Talents Forever under CC BY 4.0; see
`CREDITS.txt`, which must ship with the program (`tools/package.ps1` adds it).

Bundled: `priest.toml` and `warrior.toml`. A class without a file still shows
its learned talents, just not in place.

```toml
class = "Priest"            # as the game names the class

[[tree]]
name = "Shadow Magic"       # as the talent window names the tab
talents = [
    # tier counts rows from the top (1 = first row); column is 1 to 4.
    { name = "Spirit Tap", tier = 1, column = 3, ranks = 5 },
    # needs: [tier, column] of a talent that must be fully learned first
    # (the arrow in game).
    { name = "Improved Mind Flay", tier = 3, column = 4, ranks = 2, needs = [3, 3] },
    # points: points needed in the tree; defaults to 5 per tier above the first.
    { name = "Shadow Reach", tier = 2, column = 4, ranks = 2, points = 5 },
    # icon: optional, a name from assets/icons/selection.txt. Unlearned talents
    # have no description to choose one from, so the bundled files set one.
    { name = "Shadowform", tier = 7, column = 2, ranks = 1, icon = "spectre" },
    # A slot whose name is not known yet may give only its place; it shows as
    # an unidentified talent without a rank.
    { tier = 6, column = 1 },
]
```

Names must match the game's spelling. A learned talent the file does not name
still shows, in rows below the tree. To add a class, add its file and list it
in `FILES` in `src/ledger/layouts.rs`; `cargo test` checks every file.
