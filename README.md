# The Wayfarer's Folio

*Every adventure has a story.* Developed by bVan!

The Wayfarer's Folio is a free, open-source companion app for World of Warcraft Forever players on Windows 11. Play, log out, and your characters are up to date: equipment, talents, spells, bags, professions, quests and reputation, with a planner and an RP journal of your own. A small desktop widget shows your current character.

This is an unofficial, independent companion application for World of Warcraft players. It is not affiliated with, endorsed by, or sponsored by Blizzard Entertainment.

![The Folio window: a character's overview with experience, attributes, active effects and the player's own records](docs/screenshots/overview.png)

| Armory | Talents | Desktop widget |
|---|---|---|
| ![Equipped items with their icons and item levels](docs/screenshots/armory.png) | ![The Priest talent trees with learned and available talents](docs/screenshots/talents.png) | ![The desktop widget showing the current character](docs/screenshots/widget.png) |

*Screenshots show a demo character, Seren Ashvale.*

The Folio was first released as **Adventurer's Ledger**. That version stays available at [bVan566/adventurers-ledger](https://github.com/bVan566/adventurers-ledger/releases), and the Folio takes over its data (see [Coming from Adventurer's Ledger](#coming-from-adventurers-ledger)).

## Requirements

- Windows 11, 64-bit. No administrator rights.
- World of Warcraft Forever with the **[WoW Tools Forever](https://github.com/kejith/WoWToolsForever)** add-on by Kejith, installed and enabled by you. The add-on is a separate project and is not included here. The Folio was built against version 2.6.0.

## Install

1. Download `wayfarers-folio-<version>-setup.exe` from [Releases](https://github.com/bVan566/wayfarers-folio/releases), when one is published.
2. Run it. The app is not signed, so Windows may show a warning first. It installs for you only, in `%LOCALAPPDATA%\Programs\Wayfarers Folio`, and adds The Wayfarer's Folio to the Start menu.
3. Log in to a character and log out once, so the add-on saves its data.

Type *Wayfarer* in Start to open the Folio, and right-click it there to pin it. You can also click its widget, or its tray icon, a gold shield (possibly in the overflow area). The tray menu also shows or hides the widget, edits its position, turns **Start with Windows** on or off, and has About and **Exit The Wayfarer's Folio**. Closing the window leaves the widget and tray icon running; Exit closes everything. If your game folder is not found, choose it in the Folio window. Starting the program again opens the window; `wayfarers-folio.exe --background` starts it with only the widget, as Start with Windows does.

Your data lives in `%APPDATA%\Wayfarers Folio`, apart from the program, so updating (run the newer setup; it exits the Folio first) and uninstalling (Settings > Apps > Installed apps) never touch it.

The zip in each release is the portable version: extract it and run `wayfarers-folio.exe`. With a `config.toml` beside the program (an empty one will do), it keeps everything in that folder; without one, in `%APPDATA%\Wayfarers Folio`.

### Coming from Adventurer's Ledger or an earlier zip

Exit the old copy. To keep using its folder, put the new `wayfarers-folio.exe` in it and start it: a folder with a `config.toml` is used as it is. To install instead, copy its `config.toml` and its `ledger` or `folio` folder into `%APPDATA%\Wayfarers Folio` before the installed Folio first starts. On its first start the Folio renames a `ledger` folder to `folio` and updates `config.toml`, keeping the old one as `config.ledger.toml`. Your characters, notes, plans and widget position carry over.

## What the app reads and writes

**Reads** only the add-on's per-character file, `WTF\Account\<account>\<server>\<character>\SavedVariables\WoWToolsForever.lua`, in each World of Warcraft client folder, or the game's previous copy `WoWToolsForever.lua.bak` when needed. The file is read as data; its Lua code is never run. To find the game it reads the install path Blizzard's installer records in the Windows registry and checks the usual folders.

**Never** writes, moves or deletes anything in the game's folder. It does not read or change game memory, watch network traffic, send input to the game or automate play. It never asks for your Blizzard account login. It makes no network connections at all: no sign-in, telemetry, update check or upload.

**Stores** everything in the `folio` folder in `%APPDATA%\Wayfarers Folio` (or beside a portable copy): copies of your characters' data, your own notes, and exports. Game data and your own writing are kept in separate files, and the import never touches your writing. Exports leave out account identifiers and folder paths.

Details are in [docs/FOLIO.md](docs/FOLIO.md). What was checked, and how, is in [docs/COMPLIANCE.md](docs/COMPLIANCE.md).

## Build from source

Requires the Rust stable toolchain for MSVC (`x86_64-pc-windows-msvc`) and the Windows SDK that comes with the Visual Studio Build Tools (the build uses its `rc.exe` for the program icon). Cargo fetches the shared engine from the [TinkerCanvas](https://github.com/bVan566/tinkercanvas) repository at the tag named in `Cargo.toml`.

```powershell
git clone https://github.com/bVan566/wayfarers-folio
cd wayfarers-folio
cargo build --release
cargo test
```

The program is `target\release\wayfarers-folio.exe`. Run from there, it uses the same data as an installed copy, in `%APPDATA%\Wayfarers Folio`; give it `--config <file>`, or copy it to a folder with a `config.toml`, to keep separate data. Exit an installed copy first: one runs at a time.

To work on the engine at the same time, clone TinkerCanvas beside this repository and add to `Cargo.toml`, without committing it:

```toml
[patch."https://github.com/bVan566/tinkercanvas"]
tinkercanvas-engine = { path = "../tinkercanvas/engine" }
```

`tools\package.ps1` (PowerShell 7) builds the downloads into `dist\public`: `wayfarers-folio-<version>-setup.exe` from `installer\wayfarers-folio.iss` if [Inno Setup 6](https://jrsoftware.org/isinfo.php) is installed, and the portable zip, with `THIRD-PARTY-NOTICES.txt` for every linked component, the icon credits and the talent data credits. It stops if the program contains your Windows username. It uploads nothing. Never share the rest of `dist`: it holds your characters and notes.

`tools\icons.js` regenerates the icon shapes from a clone of [game-icons](https://github.com/game-icons/icons); see [docs/FOLIO.md](docs/FOLIO.md#icons).

## Issues

Report problems and ideas in [Issues](https://github.com/bVan566/wayfarers-folio/issues). Say what you did, what you expected and what happened. If you attach `wayfarers-folio.log` or an export, check it first: the log names characters, and exports contain character data.

## Licence and credits

The Wayfarer's Folio's own code is under the [MIT License](LICENSE). The parts below keep their own licences, which the MIT License does not cover. `THIRD-PARTY-NOTICES.txt` in the download lists each one.

[![Made with Slint](release/made-with-slint.svg)](https://slint.dev)

- Built with [Slint](https://slint.dev), used under the Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0. That licence requires the badge above on every page that offers the download.
- Character data comes from [WoW Tools Forever](https://github.com/kejith/WoWToolsForever) by Kejith, a separate add-on licensed under GPL-3.0. Its code is not part of this app.
- Icons from [game-icons.net](https://game-icons.net) by Lorc, Delapouite and others, used under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) and recoloured ([assets/icons/CREDITS.txt](assets/icons/CREDITS.txt)). They are not Blizzard artwork. No game art, sounds, fonts or game data files are included.
- Priest and Warrior talent tree data (names, places, ranks and prerequisites) adapted from [Talents Forever](https://talentsforever.com/), used under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) ([assets/talents/CREDITS.txt](assets/talents/CREDITS.txt)).
- The desktop engine is [TinkerCanvas](https://github.com/bVan566/tinkercanvas)'s, under the MIT License.

World of Warcraft and Blizzard Entertainment are trademarks or registered trademarks of Blizzard Entertainment, Inc. in the U.S. and/or other countries. Other names are the property of their owners.
