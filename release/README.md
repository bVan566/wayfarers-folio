# The Wayfarer's Folio

*Every adventure has a story.* Developed by bVan!

A free, open-source companion app for World of Warcraft Forever players on Windows 11. Play, log out, and your characters are up to date: equipment, talents, spells, bags, professions, quests and reputation, with a planner and an RP journal of your own. A small desktop widget shows your current character.

This is an unofficial, independent companion application for World of Warcraft players. It is not affiliated with, endorsed by, or sponsored by Blizzard Entertainment.

## Requirements

- Windows 11, 64-bit
- World of Warcraft Forever with the **[WoW Tools Forever](https://github.com/kejith/WoWToolsForever)** add-on by Kejith, installed and enabled by you. The add-on is a separate project and is not included here. The Folio was built against version 2.6.0.

## Install

1. Run `wayfarers-folio-<version>-setup.exe`. The app is not signed, so Windows may show a warning first (**More info**, then **Run anyway**). It installs for you only, in `%LOCALAPPDATA%\Programs\Wayfarers Folio`, with no administrator rights, and adds The Wayfarer's Folio to the Start menu.
2. Log in to a character and log out once, so the add-on saves its data.

Type *Wayfarer* in Start to open the Folio; right-click it there to pin it. You can also click its widget, or its tray icon, a gold shield (possibly in the overflow area). The tray menu also shows or hides the widget, edits its position, turns **Start with Windows** on or off (it then starts with only the widget), and has About and **Exit The Wayfarer's Folio**. Closing the window leaves the widget and tray icon running; Exit closes everything. Only one copy runs at a time: starting it again opens the window. If your game folder is not found, choose it in the Folio window.

- **Update:** run the newer setup. It exits the Folio, saving first, replaces the program and keeps your characters, notes and settings.
- **Uninstall:** Settings > Apps > Installed apps > The Wayfarer's Folio > Uninstall. Your data stays in `%APPDATA%\Wayfarers Folio`; delete that folder too to remove it.
- **Without installing:** extract the zip anywhere you can write to and run `wayfarers-folio.exe`. Put an empty `config.toml` beside it first to keep everything in that folder (portable); otherwise data goes to `%APPDATA%\Wayfarers Folio` like an installed copy's.

**Coming from Adventurer's Ledger, or from an earlier Folio zip?** Exit it first. To keep using that folder, put the new `wayfarers-folio.exe` in it and start it: a folder with a `config.toml` is used as it is. To install instead, copy `config.toml` and the `folio` (or `ledger`) folder into `%APPDATA%\Wayfarers Folio` before starting the installed Folio. A Ledger's `ledger` folder is renamed to `folio` on first start and `config.toml` updated, keeping the old one as `config.ledger.toml`. Your characters, notes, plans and widget position carry over. Exports made from now on are marked `wayfarers-folio-character` and `wayfarers-folio-roster`.

## What the app reads and writes

**Reads:**

- Only the add-on's per-character file, `WTF\Account\<account>\<server>\<character>\SavedVariables\WoWToolsForever.lua`, in each World of Warcraft client folder. If a character has no stored copy yet and that file cannot be read, it reads the game's own previous copy, `WoWToolsForever.lua.bak`, beside it.
- The file is read as data. Its Lua code is never run.
- To find the game, it reads the install path Blizzard's installer records in the Windows registry and checks the usual install folders. You can also choose the folder yourself.

**Never does:**

- It never writes, moves or deletes anything in the game's folder, including the add-on and its files.
- It does not read or change game memory, watch network traffic, send keyboard or mouse input to the game, or automate play.
- It never asks for or reads your Blizzard account login.
- It makes no network connections. There is no sign-in, telemetry, update check or upload.

**Stores:**

- Everything in `%APPDATA%\Wayfarers Folio` (or beside a portable copy): `config.toml`, and the `folio` folder with copies of your characters' data, your notes, and exports. Back that folder up to keep your notes. Installing, updating and uninstalling never change it.
- **Export** writes a JSON file to `folio\exports`, without account identifiers, folder paths, item links or crafters' signatures. Your notes are included only if you choose so.
- The log file `wayfarers-folio.log` beside `config.toml` names characters by an internal id, not by your account.
- **Start with Windows**, when you turn it on, is one entry in your Windows startup list. Uninstalling removes it.

## Good to know

- The add-on does not record your server, your bank or your recipes. You can set the server yourself.
- Completed quests are mostly listed by number.
- Talent trees for Priest and Warrior are included with the app. Other classes show learned talents without their place in the tree.

## Licence and credits

The Wayfarer's Folio is free and open source under the MIT License (see `LICENSE`). Source code: https://github.com/bVan566/wayfarers-folio. The licences below cover the third-party parts, which the MIT License does not.

[![Made with Slint](made-with-slint.svg)](https://slint.dev)

- Character data comes from [WoW Tools Forever](https://github.com/kejith/WoWToolsForever) by Kejith, a separate add-on licensed under GPL-3.0. Its code is not part of this app.
- Icons from [game-icons.net](https://game-icons.net) by Lorc, Delapouite and others, used under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) and recoloured. They are not Blizzard artwork. No game art, sounds, fonts or game data files are included.
- Priest and Warrior talent tree data (names, places, ranks and prerequisites) adapted from [Talents Forever](https://talentsforever.com/), used under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Talent descriptions and the site's artwork are not included.
- Every icon author and the other components, with their licences, are listed in `THIRD-PARTY-NOTICES.txt`.

World of Warcraft and Blizzard Entertainment are trademarks or registered trademarks of Blizzard Entertainment, Inc. in the U.S. and/or other countries. Other names are the property of their owners.
