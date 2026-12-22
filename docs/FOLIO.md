# How The Wayfarer's Folio works

A World of Warcraft Forever companion: a desktop widget, and a window opened from it or from the tray. It reads what the WoW Tools Forever add-on saves at logout. It never writes to the game's folder.

## How data arrives

1. The game writes `WTF\Account\<account>\<group>\<character>\SavedVariables\WoWToolsForever.lua` when you log out or reload the interface.
2. The Folio checks those files at start, when a full-screen game ends, every 20 seconds while the desktop or the Folio window is visible, and when you choose Refresh.
3. A file is imported only if its content differs from the stored record and is not older. Rewrites without changes are ignored. A damaged, truncated or missing file leaves the last good record in place, and the window says so.

Lua files are parsed as data by `src/ledger/lua.rs`. Anything that is not a literal table is rejected; nothing is executed. The parser was written against version 2.6.0 of the add-on.

The game is found automatically. If it is not, use **Game folder...** in the window, or set `game_folder` under `[folio]` in `config.toml`.

## Where data is kept

Everything is in `folio\` beside `config.toml`. (Adventurer's Ledger, this app's earlier name, used `ledger\`; the Folio renames that folder on its first start.)

| Path | Content | Written by |
|---|---|---|
| `characters\<id>\record.json` | Latest good snapshot | Sync only |
| `characters\<id>\history.jsonl` | One line per real update | Sync only |
| `personal\<id>.json` | Role, status, server, ruleset, plans, notes, RP journal | You only |
| `exports\` | Files you export | Export |

Sync has no access to `personal\`, so it cannot overwrite your writing. Back up the `folio` folder to keep everything.

A character's id comes from client, account, group and character folder, so equal names stay separate. Renaming or transferring a character in the game therefore starts a new record.

## Export

**Export...** writes a JSON file for one character or the roster. Account identifiers, file paths and other players' names are left out. Your own notes are included only if you tick the box. Nothing is uploaded.

## Limits of the source data

- The server and ruleset are not recorded; set them under **Your records**.
- The bank and profession recipes are not recorded.
- Completed quests are recorded by number. Names appear only for quests the Folio has seen in a quest log.
- Statistics include active buffs. **From equipment** adds up the items alone.
- Icons are not in the files. The Folio draws its own (below).
- Only learned talents are recorded, without their place in the tree. Full trees need a bundled layout (below).
- The spellbook has no tabs. Spells are grouped by what their description says they do: Damage, Healing, Buffs and debuffs, Utility, then Racial and Passive.

## Icons

Items, spells and talents use icons from [game-icons.net](https://game-icons.net) (CC BY 3.0), drawn as vector paths in the item's quality colour or the spell's school colour. `src/ledger/icons.rs` picks one: items by slot, weapon type, name and kind; spells by name, then by what the description says. Anything unmatched gets the same fallback (a bag for items, a book for spells), and an empty equipment slot shows its slot's icon faded.

To add an icon: add `author/name` to `assets/icons/selection.txt`, run `node tools/icons.js <clone of github.com/game-icons/icons>`, and use the name in `icons.rs`. The script also rewrites `assets/icons/CREDITS.txt`, which packaging adds to the notices. CC BY requires that credit to ship with the program.

## Talent trees

The game's saved data says which talents a character has learned, not where they sit or what they require. Each class's layout is a file in `assets/talents/`, transcribed from the in-game talent window (format in its README). With a layout, the page shows every talent: learned (gold frame), learnable now (green), locked (faded), with prerequisite lines. Without one, it shows the learned talents only, and says so. Priest and Warrior are bundled, adapted from Talents Forever data (CC BY 4.0, credits in `assets/talents/CREDITS.txt`) and checked against the talent window.

## Code

| Path | Responsibility |
|---|---|
| `src/ledger/lua.rs`, `discovery.rs` | Reading saved variables; finding clients and characters |
| `src/ledger/sync.rs`, `store.rs` | Worker thread; snapshots and history |
| `src/ledger/personal.rs` | Your own content |
| `src/ledger/data.rs`, `text.rs`, `view.rs` | Access to records, formatting, what each page shows |
| `src/ledger/icons.rs`, `icon_paths.rs`, `layouts.rs` | Icon choice, icon shapes (generated), talent tree layouts |
| `src/ledger/export.rs` | Sanitized export |
| `src/ledger/compact.rs`, `mod.rs` | Desktop widget; window and module control |
| `ui/ledger/` | Presentation |

| `src/main.rs`, `src/emblem.rs` | The application's identity for the engine, its emblem |

The module's code lives in `src/ledger/` and `ui/ledger/`, names kept from the app's first release. The engine in `engine/` (the Folio's own copy of the [TinkerCanvas](https://github.com/bVan566/tinkercanvas) engine 0.2.0) provides the host, desktop windows, tray, configuration and logging. It knows the Folio only through the `Module` implementation `ledger::Folio` and the one widget listed in `src/main.rs`.
