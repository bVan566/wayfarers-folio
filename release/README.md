# The Wayfarer's Folio

*Every adventure has a story.* Developed by bVan!

A free, open-source companion app for World of Warcraft Forever players on Windows 11. Play, log out, and your characters are up to date: equipment, talents, spells, bags, professions, quests and reputation, with a planner and an RP journal of your own. A small desktop widget shows your current character.

This is an unofficial, independent companion application for World of Warcraft players. It is not affiliated with, endorsed by, or sponsored by Blizzard Entertainment.

## Requirements

- Windows 11, 64-bit
- World of Warcraft Forever with the **[WoW Tools Forever](https://github.com/kejith/WoWToolsForever)** add-on by Kejith, installed and enabled by you. The add-on is a separate project and is not included here. The Folio was built against version 2.6.0.

## Install

1. Extract the zip to a folder you can write to, such as `Documents\Wayfarers Folio`. Not `Program Files`.
2. Run `wayfarers-folio.exe`. The app is not signed, so Windows may show a warning first.
3. Log in to a character and log out once, so the add-on saves its data.

Open the Folio by clicking its widget, or from its tray icon, a gold shield (possibly in the overflow area). The tray menu also shows or hides the widget, edits its position, and has About and Exit. If your game folder is not found, choose it in the Folio window. Starting the program again opens the window; `wayfarers-folio.exe --background` starts with only the widget.

To update, exit the app and replace the program file.

**Coming from Adventurer's Ledger?** The Wayfarer's Folio is its new name. Exit the Ledger, put `wayfarers-folio.exe` in the Ledger's folder and start it. On its first start it renames the `ledger` folder to `folio` and updates `config.toml`, keeping the old one as `config.ledger.toml`. Your characters, notes, plans and widget position carry over. You can then delete `adventurers-ledger.exe` and `adventurers-ledger.log`. Exports made from now on are marked `wayfarers-folio-character` and `wayfarers-folio-roster`. To uninstall, exit and delete the folder. The app does not start with Windows.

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

- Everything in the `folio` folder beside the program: copies of your characters' data, your notes, and exports. Back that folder up to keep your notes.
- **Export** writes a JSON file to `folio\exports`, without account identifiers, folder paths, item links or crafters' signatures. Your notes are included only if you choose so.
- The log file `wayfarers-folio.log` beside the program names characters by an internal id, not by your account.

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
